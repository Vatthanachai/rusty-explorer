# Progress: ย้ายตัวอ่าน PDF, รูป และฟอนต์ของ Windows ไป helper process

แผนย่อยของข้อ 3 ใน [แผน hardening](hardening-plan.th.md) เริ่ม 16 ธันวาคม 2026 เอกสารนี้เป็นสถานะจริงของงาน: ติ๊กเมื่อ merge เข้า `develop` แล้ว และใส่ผลวัดไว้ใต้ task นั้น

## เป้าหมาย

ไฟล์ที่ทำให้ตัวอ่านของ Windows (Windows.Data.Pdf, WIC, DirectWrite) พัง หรือใช้หน่วยความจำจนหมด ต้องทำให้ปิดแค่ helper ไม่ใช่ทั้งแอป `catch_unwind` ช่วยไม่ได้ เพราะ access violation ในโค้ดของ Windows, stack overflow และการจองหน่วยความจำไม่สำเร็จ จะปิดทั้งโปรเซสเสมอ

## จุดที่โค้ดของ Windows ยังทำงานในโปรเซสของแอป (สำรวจ 16 ธันวาคม 2026)

| ตัวอ่าน | จุดที่เรียก | ผู้ใช้ทำอะไรก็ไปถึง |
|---|---|---|
| Windows.Data.Pdf | `rf_win::look::pdf` ← viewer `rf-app/src/look/viewers/pdf.rs` (DirectLook, document viewer) | เปิด PDF |
| | `rf_win::thumbs::design_thumbnail` (thumbnail ของ `.ai` ที่เป็น PDF) | แค่เปิดโฟลเดอร์ที่มีไฟล์ `.ai` |
| | `rf_win::convert_documents::pdf_pages` ← `rf-app/src/convert_documents.rs` (`convert_pdf_pages`) | สั่งแปลง PDF เป็นรูป (รันในโปรเซสของแอป ไม่ได้ผ่าน `--document-helper`) |
| WIC | `rf_win::pane_picture::decode` (preview pane ของ JPEG, PNG ฯลฯ) | แค่คลิกเลือกรูป |
| | `rf_win::look::decode::wic` ← `decode_full` / `decode_picture` / `decode_raw_detail` (DirectLook `image.rs`, `image_cache.rs`) | เปิดรูปที่ crate `image` อ่านไม่ได้ (HEIC, JXR ฯลฯ) และ RAW |
| | `rf_win::convert` (`decode_whole`, `decode_raw_whole`) | สั่งแปลงรูป |
| DirectWrite | `rf-app/src/look/viewers/font.rs` → `cx.text_system().add_fonts` | เปิดไฟล์ฟอนต์ |

ไม่อยู่ในงานนี้: PDF ใน preview pane ใช้ preview handler ของ Windows ซึ่งรันนอกโปรเซสอยู่แล้ว ส่วน thumbnail ในรายการไฟล์ที่ไปทาง shell (`IShellItemImageFactory`) อาจโหลด handler ของโปรแกรมอื่นเข้าโปรเซส เป็นความเสี่ยงอีกแบบ ถ้าจะทำให้เพิ่มเป็นข้อใหม่ในแผน hardening

## แนวทาง

- helper ตัวใหม่ `rusty-explorer.exe --look-helper` ตามแบบของ `video_thumb` / `video_thumb_helper` ที่ใช้งานอยู่แล้ว: คุยผ่าน pipe ของ stdin/stdout (โปรเซสอื่นเข้าไม่ถึง) แต่ละข้อความมี magic และความยาวที่มีเพดาน ข้อความที่อ่านไม่ได้เป็น error ไม่ใช่ panic, เกินเวลาแล้ว kill, ล้มติดกันหลายครั้งแล้วเลิกใช้จนเปิดแอปใหม่, ไฟล์ที่ทำให้ helper ตายไม่ลองซ้ำ, CPU priority ต่ำกว่าปกติ, ปิดตัวเองเมื่อว่างนาน
- เมื่อ helper ตาย แอปยังทำงานต่อ ส่วนที่ preview อยู่ขึ้นว่าแสดงไม่ได้ หรือ preview pane กลับไปใช้ทางของ shell แบบเดิม
- PDF: เอกสารต้องเปิดค้างไว้ระหว่าง render จึงเป็น helper หนึ่งตัวต่อ viewer หนึ่งตัว ส่วน thumbnail ของ `.ai` ใช้ helper ร่วม
- รูป: ย้าย `pane_picture::decode` และ `decode_full` ไปทั้งก้อน รวมส่วนที่ใช้ crate `image` (กัน stack overflow และหน่วยความจำหมดได้ด้วย)
- ฟอนต์: GPUI ต้องโหลดฟอนต์เข้า text system ของตัวเองจึงจะวาดได้ จึงให้ helper โหลดฟอนต์ด้วย DirectWrite และวาดข้อความตัวอย่างก่อน แอปจะ `add_fonts` เมื่อ helper ทำผ่านเท่านั้น กันได้เกือบทั้งหมดแต่ไม่ 100% เพราะ GPUI อาจเรียก DirectWrite คนละทาง

## การตัดสินใจ

- ฟอนต์: ให้ helper ตรวจก่อน (ใช้ค่าที่เสนอ 16 ธันวาคม 2026 เปลี่ยนได้ ทางอื่นคือให้ helper วาดตัวอย่างทั้งหมดเป็นรูป ซึ่งต้องเขียน font viewer ใหม่)
- preview pane ของรูปช้าลงได้ไม่เกิน 10 ms จากค่าที่วัดใน T0 (ใช้ค่าที่เสนอ 16 ธันวาคม 2026)

## Tasks

หนึ่ง task ต่อหนึ่ง branch จาก `develop` เกณฑ์รับงานทุก task: ฆ่า helper ระหว่างทำงานแล้วแอปไม่ปิดและหน้าต่างยังตอบสนอง, ไม่ช้ากว่า T0 เกินที่ตกลง, มี test ของข้อความเสีย, build ARM64 ผ่าน และลองบนหน้าต่างจริงด้วยโปรไฟล์แยก

- [x] **T0. วัดก่อนเริ่ม** เวลา preview pane ของรูป, เวลาเปิดหน้าแรกของ PDF, `decode_full` ของรูปใหญ่, ต้นทุนของการส่งข้อมูลผ่าน pipe และการเปิด helper หนึ่งตัว พร้อมเครื่องมือวัดที่ใช้ซ้ำได้ใน task ถัดไป
  - **ผล (16 ธันวาคม 2026, Windows 11 26300, Intel Core i9-13980HX, release build)** เครื่องมือ `cargo run --release -p rf-win --example look_helper_baseline [<rusty-explorer.exe>]` สร้างไฟล์ทดสอบเองใน temp (JPEG 6000x4000 ขนาด 15 MB ที่มี noise, PNG 4000x3000 ขนาด 30 MB, PDF ข้อความ 30 หน้า A4) วัดครั้งแรกและ median ของอีก 10 ครั้ง รัน 3 รอบ ตัวเลขด้านล่างเป็นช่วงที่ได้

    | สิ่งที่วัด | ในโปรเซสวันนี้ | ข้อมูลที่ต้องส่งกลับ | ส่งผ่าน pipe (byte แรกถึงสุดท้าย) |
    |---|---|---|---|
    | preview pane, JPEG 6000x4000 → 1000 px (`pane_picture::decode`) | 143–176 ms | 2.6 MB | ราว 3 ms |
    | preview pane, PNG 4000x3000 → 1000 px | 128–153 ms | 2.9 MB | ราว 3 ms |
    | DirectLook, JPEG 6000x4000 (`decode_full`, 8192) | 255–277 ms | 91 MB | ราว 25 ms (ประมาณจาก 32 MB 9 ms และ 256 MB 61 ms) |
    | DirectLook, PNG 4000x3000 | 104–118 ms | 45 MB | ราว 13 ms (ประมาณ) |
    | PDF เปิดเอกสาร 30 หน้า | ครั้งแรก 9–34 ms ต่อไป 1 ms | – | – |
    | PDF render หน้าแรก 1200 px | ครั้งแรก 174–230 ms ต่อไป 44–48 ms | 8 MB | ราว 4 ms (ประมาณ) |
    | เปิด exe เล็ก ๆ แล้วรอจนจบ | – | – | 9–11 ms |
    | เปิด `rusty-explorer.exe --thumb-helper` (build 1.2.4, 105 MB) แล้วรอให้จบเมื่อปิด stdin | – | – | median 23–24 ms ครั้งแรก 29–68 ms |
    | pipe ล้วน 4 / 32 / 256 MB | – | – | 2.8 / 9.3 / 61 ms (1.4 / 3.4 / 4.1 GB/s) |

  - **สรุป** ถ้า helper เปิดค้างไว้แล้ว preview pane ช้าลงราว 3 ms ซึ่งอยู่ในเกณฑ์ 10 ms ส่วนการเปิด helper ใหม่ใช้ราว 25–70 ms จึงควรเปิดล่วงหน้าเมื่อ preview pane เปิดอยู่ ไม่ใช่รอให้คลิกรูปแรก (T3) ส่วน DirectLook ช้าลงราว 10% ของเวลา decode และ PDF ช้าลงราว 10% ต่อหน้า การส่งผ่าน pipe จึงพอ ยังไม่ต้องใช้ shared memory
  - **ต่างจากที่เคยเขียนไว้** คอมเมนต์ของ `pane_picture.rs` บอกว่ารูปหนึ่งใช้ 25 ms บนเครื่องว่าง แต่ JPEG 24 MP ที่มี noise ในชุดทดสอบนี้ใช้ 143–176 ms คาดว่าเพราะรูปใหญ่และบีบอัดยากกว่ารูปที่ใช้วัดตอนนั้น (ไม่ได้ลองกับรูปชุดเดิม) ไม่กระทบเกณฑ์เพราะเกณฑ์วัดเป็นส่วนที่เพิ่มขึ้น
  - **ยังไม่ได้วัด** หน่วยความจำของ helper (วัดใน T7 เมื่อมี helper จริง), รูป HEIC/RAW ที่ไปทาง WIC โดยตรง (ไม่มีไฟล์ทดสอบที่สร้างเองได้), ARM64
- [ ] **T1. โครงของ helper กับ thumbnail ของ `.ai`** module protocol (อ่าน/เขียนข้อความ มีเพดาน, fuzz ด้วยข้อมูลเสีย), ฝั่งแอป (เปิด, เกินเวลา, เลิกใช้, จำไฟล์ที่ทำให้ตาย), ฝั่ง helper (priority, DPI awareness เหมือนแอปเพราะ `ENGINE_SCALE` ของ PDF ขึ้นกับ DPI), คำสั่งให้ helper abort ตัวเองที่มีเฉพาะใน test/debug เพื่อพิสูจน์ว่าแอปรอด ผู้ใช้ตัวแรกคือ `design_thumbnail` ของ `.ai`
- [ ] **T2. PDF viewer** `look/viewers/pdf.rs` คุยกับ helper ของตัวเอง (open, จำนวนหน้า, ขนาดหน้า, render) ปิด viewer แล้ว helper จบ รหัสผ่านของ PDF ส่งผ่าน pipe เท่านั้น
- [ ] **T3. preview pane ของรูป** `pane_picture::decode` ผ่าน helper ร่วม ต้องไม่ช้ากว่าเกณฑ์ ถ้าช้าให้หาทางก่อน merge (เช่นเปิด helper ไว้ล่วงหน้า หรือ shared memory)
- [ ] **T4. รูปใน DirectLook** `decode_full` / `decode_picture` / `decode_raw_detail` ใน `image.rs` และ `image_cache.rs` รูปใหญ่สุดด้านละ 8192 px (ราว 256 MB) ต้องวัดการส่งผ่าน pipe และจำกัดขนาดรวมของรูปหลายเฟรม
- [ ] **T5. ฟอนต์** helper ตรวจด้วย DirectWrite ก่อน `add_fonts`
- [ ] **T6. ตัวแปลง** `convert_pdf_pages` และการแปลงรูป (`rf_win::convert`) ย้ายไปทำใน helper ตามแบบ `--document-helper` (ตัดสินใจหลัง T4 ว่าใช้ helper ตัวเดียวกันหรือแยก)
- [ ] **T7. ปิดงาน** ลองชุดไฟล์ทดสอบบนหน้าต่างจริงทั้งหมดอีกรอบ วัดหน่วยความจำของ helper อัปเดตข้อ 3 ในแผน hardening

## บันทึก

(ผลวัดและสิ่งที่พบของแต่ละ task ใส่ไว้ใต้หัวข้อของ task นั้นเมื่อทำ)
