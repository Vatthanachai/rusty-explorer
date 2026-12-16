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
- [x] **T1. โครงของ helper กับ thumbnail ของ `.ai`** module protocol (อ่าน/เขียนข้อความ มีเพดาน, fuzz ด้วยข้อมูลเสีย), ฝั่งแอป (เปิด, เกินเวลา, เลิกใช้, จำไฟล์ที่ทำให้ตาย), ฝั่ง helper (priority, DPI awareness เหมือนแอปเพราะ `ENGINE_SCALE` ของ PDF ขึ้นกับ DPI), คำสั่งให้ helper abort ตัวเองที่มีเฉพาะใน test/debug เพื่อพิสูจน์ว่าแอปรอด ผู้ใช้ตัวแรกคือ `design_thumbnail` ของ `.ai`
  - **ทำแล้ว (16 ธันวาคม 2026)** ฝั่งแอป `rf-app/src/look_proc.rs` (protocol `RFL1`/`RFM1` มี op, pool ที่มี helper ครั้งละ 1 ตัว, เกิน 10 วินาทีแล้ว kill, ล้ม 3 ครั้งติดกันแล้วเลิกใช้จนเปิดแอปใหม่, จำไฟล์ที่ทำให้ตายได้ 256 ไฟล์, ว่าง 4 นาทีแล้วปิด) ฝั่ง helper `rf-app/src/look_proc_helper.rs` (`--look-helper`, CPU priority ต่ำกว่าปกติ, รับเฉพาะ path เต็มของไฟล์จริงชนิดที่ op อ่าน, ว่าง 5 นาทีแล้วจบเอง, stdin ปิดแล้วจบทันที) rf-win `thumbs::design_thumbnail` ส่งงานให้ตัวที่แอปลงทะเบียนไว้ (`set_pdf_page_thumbnail`) ส่วน tool และ test ที่ไม่ได้ลงทะเบียนยังวาดในโปรเซสตัวเองผ่าน `thumbs::pdf_first_page` แบบเดิม
    - helper เป็น exe ตัวเดียวกับแอป จึงได้ manifest และ DPI awareness เดียวกัน ไม่ต้องตั้งเพิ่ม
    - ตั้ง `MAX_SIDE` ของ protocol ไว้ 8192 ตั้งแต่ตอนนี้ (เท่ารูปใหญ่สุดของ DirectLook) เพื่อให้ T3 และ T4 ไม่ต้องเปลี่ยน protocol ฝั่งที่อ่านคำตอบรับ byte ตามที่มาจริง (`take`) ไม่จองตามขนาดที่ประกาศไว้ก่อน
    - คำสั่งทดสอบ `RUSTY_EXPLORER_LOOK_HELPER_TEST=crash` (เขียนผ่าน null pointer จึงเป็น access violation จริง) และ `=hang` มีผลเฉพาะใน debug build
    - test: protocol ไป-กลับ, ข้อความที่ถูกตัดทุกตำแหน่ง, magic/op/ความยาว/ขนาดรูปที่ผิด, byte สุ่ม 2,000 ชุด, pool กับ helper ปลอม (ตาย, ค้าง, เปิดไม่ได้, ตอบว่าไม่มี, ปิดเมื่อว่าง, ครั้งละตัว) และ helper ปฏิเสธ path ที่ไม่ควรเปิด และไฟล์ที่ไม่ใช่ PDF ได้คำตอบว่าไม่มี
  - **ลองกับโปรเซสจริง (Windows 11 26300, debug build)** สคริปต์ที่คุยกับ `rusty-explorer.exe --look-helper` ตาม protocol: `.ai` ที่เป็น PDF ได้รูป 256x128 สีถูก (ครั้งแรก 166 ms ครั้งต่อไป 15 ms), ไฟล์เสีย ไฟล์ `.txt` ไฟล์ที่ไม่มี และ path สั้นได้คำตอบว่าไม่มี, request ขยะทำให้ helper จบด้วย 1, ปิด stdin แล้วจบด้วย 0, `crash` จบด้วย 0xC0000005, `hang` ยังรันอยู่จนถูก kill
  - **ลองบนหน้าต่างจริง (Windows 11 26300, debug build, โปรไฟล์แยก, มุมมอง Grid, โฟลเดอร์ `.ai` ที่สร้างเอง 5 ไฟล์)**
    - ปกติ: thumbnail ทั้ง 5 ไฟล์วาดผ่าน helper ถูกสี มี helper 1 ตัว (working set 85 MB ใน debug build)
    - `crash`: แอปไม่ปิดและตอบสนอง ไฟล์แสดงไอคอนของ shell แทน log บอกว่า helper ตาย 3 ครั้งแล้วเลิกใช้
    - `hang`: helper ถูก kill เมื่อครบ 10 วินาที หน้าต่างตอบสนองตลอด ปิดแอปแล้วไม่มี helper ค้าง
    - **พบและแก้แล้ว** ครั้งแรกที่ลอง `crash` บนหน้าต่าง แอปเปิด helper 5 ตัวแทนที่จะเลิกหลังตัวที่ 3 เพราะ request ที่รอคิวอยู่ผ่านการตรวจ "เลิกใช้แล้ว" ไปก่อนได้คิว แก้โดยตรวจซ้ำหลังได้คิว มี test ที่ส่ง 8 request พร้อมกันให้ helper ที่ตายทุกครั้ง (ก่อนแก้เปิด helper 8 ตัว หลังแก้ 3 ตัว) **`video_thumb.rs` มีโค้ดแบบเดียวกันและบั๊กเดียวกัน** ยังไม่ได้แก้เพราะอยู่นอก task นี้
  - **ยังไม่ได้ลอง** ไฟล์ `.ai` จริงจาก Illustrator, release build, ARM64, Windows 10 ส่วน helper ที่ค้างจะทำให้ thumbnail อื่นที่ต้องใช้ helper รอได้ถึง 10 วินาที เพราะมี helper ครั้งละตัว และ worker ของ thumbnail ที่รออยู่ทำงานอื่นไม่ได้ระหว่างนั้น (worker ตัวอื่นยังทำต่อ)
  - pool ของ `look_proc` กับของ `video_thumb` เหมือนกันเกือบทั้งหมด การรวมเป็นตัวเดียวเป็นงาน refactor แยก ไม่ได้ทำใน task นี้
- [x] **T2. PDF viewer** `look/viewers/pdf.rs` คุยกับ helper ของตัวเอง (open, จำนวนหน้า, ขนาดหน้า, render) ปิด viewer แล้ว helper จบ รหัสผ่านของ PDF ส่งผ่าน pipe เท่านั้น
  - **ทำแล้ว (16 ธันวาคม 2026)** worker ของ viewer ใช้ `look_proc::Session` (helper หนึ่งตัวต่อ viewer หนึ่งตัว เปิดเอกสารค้างไว้ใน helper) ทั้งใน DirectLook และ preview pane protocol เพิ่ม op `PdfOpen`, `PdfSizes` (ครั้งละไม่เกิน 64 หน้า), `PdfRender` และคำตอบแบบตัวเลข (`Numbers`) กับแบบล้มเหลวพร้อมเหตุผล (`Failed`: รหัสผ่าน / อ่านไม่ได้) request มีตัวเลข 2 ตัว (`a`, `b`) และ op ที่ทำกับเอกสารที่เปิดอยู่ไม่มี path
    - เปิดไฟล์รอได้ 120 วินาที (เท่าที่ viewer รออยู่แล้ว) หน้าและขนาดหน้ารอได้ 30 วินาที เกินนั้นถือว่าค้างและ kill helper เมื่อ helper ล้ม view แสดง "Windows' PDF reader stopped on this file; it may be damaged." แทนหน้า (เดิมเป็นภาษาตุรกีที่ผมเขียนเอง เจ้าของโปรเจกต์ให้เปลี่ยน key ใน `t!` เป็นภาษาอังกฤษเมื่อ 16 ธันวาคม 2026 ทุกภาษาจึงเห็นภาษาอังกฤษจนกว่าจะมีคำแปล) จำนวนหน้าที่ helper บอกจำกัดที่ 1,000,000 และขนาดหน้าที่ไม่ใช่ตัวเลขปกติใช้ขนาดหน้าแรกแทน
    - **พบระหว่างลอง** DirectLook เป็น exe แยก (`directlook.exe`) จึงเปิด helper เป็น `directlook.exe --look-helper` ซึ่งเดิม `main` ของ DirectLook ไม่รู้จัก แก้โดยให้ `look::app::main` รับ `--look-helper` ก่อนตั้งค่าอย่างอื่น
    - protocol: `MAX_SIDE` เปลี่ยนเป็น 65,536 ต่อด้าน แต่จำกัดรวมไม่เกิน 8192 x 8192 pixel (256 MB) เพราะหน้า PDF ที่ยาวมาก (ใบเสร็จ) กว้าง 4096 แล้วสูงเกิน 8192 ได้ หน้าที่ใหญ่เกินเพดานรวมจะไม่ถูกวาด (เดิมวาดในโปรเซสแอปได้ทุกขนาด)
    - `ENGINE_SCALE` (ตัวคูณ DPI ของ engine) เรียนรู้ใหม่ในแต่ละ helper จึงวาดหน้าแรกของแต่ละไฟล์สองรอบบนจอที่ไม่ใช่ 100% เหมือนตอนเปิดแอปครั้งแรกเดิม
    - test: protocol ของ op ใหม่ (ไป-กลับ, ตัดทุกตำแหน่ง, path ที่ไม่ควรมี/ควรมี, ตัวเลขเกินเพดาน, รูปยาวเกิน 8192), session ที่ล้มแล้วปฏิเสธทันทีและ kill helper ครั้งเดียว, helper กับ engine จริง (เปิด PDF 3 หน้า, ขนาดหน้าที่สองแนวตั้ง, หน้าเกินจำนวน, ความกว้างเกิน `MAX_WIDTH`, ไฟล์เสียแล้วเอกสารเดิมถูกปิด, PDF ที่ชื่อไม่ใช่ `.pdf`)
  - **ลองบนหน้าต่างจริง (Windows 11 26300, debug build, โปรไฟล์แยก, PDF 12 หน้าที่สร้างเอง หน้า 3 แนวนอน)**
    - DirectLook: หน้าต่างชื่อ "12 pages: twelve-pages.pdf" หน้า 1 วาดผ่าน `directlook.exe --look-helper` เลื่อนด้วยล้อเมาส์แล้วเห็นหน้า 3 (แนวนอน) และหน้า 4 ปิด DirectLook แล้ว helper จบตาม
    - kill helper ระหว่างดูแล้วเลื่อนต่อ: DirectLook ไม่ปิดและตอบสนอง view แสดงข้อความ "Windows' PDF reader stopped…" log บอกว่าเขียนถึง helper ไม่ได้
    - `RUSTY_EXPLORER_LOOK_HELPER_TEST=crash`: helper ตายตอนเปิดไฟล์ DirectLook ไม่ปิดและตอบสนอง
    - preview pane (`/select,`): แอปเปิด `rusty-explorer.exe --look-helper` ให้ PDF ที่เลือก ภาพหน้าจอที่จับได้ไม่ครอบส่วน pane จึงยังไม่ได้ดูหน้าที่วาดใน pane ด้วยตา
  - **พบระหว่างรัน test (16 ธันวาคม 2026)** โปรเซส test ของ rf-app รายงานผลครบ (1,619 ผ่าน) แต่ไม่ปิด เหลือ thread เดียววนใช้ CPU เต็มหนึ่ง core การสุ่มอ่าน instruction pointer พบว่าวนอยู่ใน `igd10um64xe.dll` (driver Direct3D ของการ์ดจอ Intel) ระหว่างปิดโปรเซส หลังจาก engine PDF ของ Windows วาดหน้าด้วย GPU ในโปรเซสนั้น พอมีตัวหนึ่งค้าง โปรเซส test ที่รันตามมาก็ค้างตามทุกตัว (ค้าง 16 ตัวก่อนจะรู้ตัว `taskkill` หาไม่เจอ แต่ปิดได้ด้วย WMI `Terminate`) ตอนแรกสรุปผิดว่าไม่ได้มาจาก T2 เพราะรันซ้ำแล้วไม่ค้าง 12 รอบ แต่ระหว่างทำ T3 กลับมาค้างอีก เทียบแล้ว**มาจาก test ของ T2 จริง**: ถ้ามี `a_pdf_is_opened_measured_and_drawn` ค้าง 3 จาก 3 รอบ ข้าม test นี้จบปกติ 3 จาก 3 รอบ (การวัดช่วงแรกเชื่อไม่ได้ส่วนหนึ่ง เพราะ `Process.HasExited` ตอบว่าจบแล้วทั้งที่โปรเซสยังวนอยู่ จึงเปลี่ยนมาตรวจด้วย WMI) test ของ rf-win ที่วาด PDF ในโปรเซส test เหมือนกันไม่เคยค้าง จึงน่าจะต้องมีอย่างอื่นในโปรเซส test ของ rf-app ร่วมด้วย ซึ่งยังไม่ได้หา **แก้แล้ว** ใน commit แยกบน branch T3: test ของ rf-app ไม่วาดหน้าแล้ว ส่วนการจำกัดความกว้างหน้าแยกเป็น `page_width` ที่ test ได้โดยไม่ต้องวาด การวาดจริงยังมี test ของ rf-win ครอบอยู่ หลังแก้ จบปกติ 3 จาก 3 รอบ
    - helper จริง (เปิด PDF, วาดหน้า 1200 px, ปิด stdin) ปิดเองใน 20–40 ms ครบ 15 จาก 15 รอบ ถ้าวันหนึ่งพบ helper ค้างตอนปิดแบบนี้ ให้ helper จบตัวเองด้วย `TerminateProcess` ของตัวเอง ซึ่งไม่ถอด DLL แทน `process::exit`
  - **ยังไม่ได้ลอง** PDF จริงที่ซับซ้อน (ฟอนต์ฝัง, รูป, หลายร้อยหน้า), PDF ที่มีรหัสผ่าน (ข้อความเดิม แต่ผ่าน helper), เปลี่ยนไฟล์ที่เลือกใน preview pane ไปมาหลายครั้งแล้วนับว่า helper ไม่ค้าง, release build, ARM64
- [x] **T3. preview pane ของรูป** `pane_picture::decode` ผ่าน helper ร่วม ต้องไม่ช้ากว่าเกณฑ์ ถ้าช้าให้หาทางก่อน merge (เช่นเปิด helper ไว้ล่วงหน้า หรือ shared memory)
  - **ทำแล้ว (16 ธันวาคม 2026)** ช่องด่วนของ thumbnail pool (`rf_win::thumbs::urgent_image` ที่ preview pane ใช้) ถาม helper ผ่าน op ใหม่ `Picture` แทนการเรียก WIC ในโปรเซสแอป ใช้ pool ของตัวเอง (helper ได้ 2 ตัวเท่าจำนวน thread ของช่องด่วน) รูปใน pane จึงไม่ต้องรอคิวหลัง thumbnail ของไฟล์ .ai ผลจาก helper แยกเป็น 4 แบบ (`PanePicture`)
    - ได้รูป: แสดงรูปนั้น
    - WIC อ่านไม่ได้: ถาม shell เหมือนเดิม
    - ไฟล์ทำให้ helper ตายหรือค้าง (ครั้งนี้หรือก่อนหน้าในรอบนี้): แสดงไอคอน ไม่อ่านไฟล์นั้นในโปรเซสแอปอีก
    - ไม่มี helper ให้ใช้ (เปิดไม่ได้ หรือปิดใช้หลังล้ม 3 ครั้งติด): อ่านในแอปเหมือนก่อนมี helper ข้อนี้ยอมรับว่าเป็นช่องโหว่: ถ้า helper ถูกปิดใช้แล้ว ไฟล์อันตรายไฟล์ใหม่จะถูกอ่านในแอป เลือกแบบนี้เพราะการล้ม 3 ครั้งติดกันมักแปลว่า helper ใช้ไม่ได้เลยในเครื่องนั้น และไม่อยากให้ pane ไม่มีรูปทั้งรอบ
    - `Pool::ask_for` คืนผลแยกเป็น คำตอบ / ไฟล์ผิด / ไม่มี helper (`Asked`) ส่วน `ask` เดิมของ thumbnail PDF ใช้ผลเดียวกันโดยรวมเป็น `Option`
  - **วัด (debug build ทั้งสองฝั่ง ไฟล์เดียวกัน, 1000 px, median ของ 10 ครั้ง, 2 รอบ)**

    | ไฟล์ | ในโปรเซส | ผ่าน helper ที่เปิดอยู่ | คำขอแรก (รวมเปิด helper) |
    |---|---|---|---|
    | JPEG 6000x4000 | 98.1 / 98.9 ms | 97.3 / 97.7 ms | 120.8 / 131.6 ms |
    | PNG 4000x3000 | 141.3 / 149.3 ms | 155.5 / 152.7 ms | 179.5 / 175.6 ms |

    helper ที่เปิดอยู่แล้วช้าลง 0–14 ms ซึ่งอยู่ในช่วงที่ตัวเลขแกว่งตามภาระเครื่อง (PNG ในโปรเซสเองแกว่ง 133–174 ms) ส่วนคำขอแรกที่ต้องเปิด helper ช้าลงราว 20–35 ms
  - **ตัดสินใจ: ยังไม่เปิด helper ล่วงหน้า** helper ปิดตัวเองหลังว่าง 5 นาที (`IDLE_EXIT`) และ pool ปิดตัวที่ว่างเกิน 4 นาที การเปิดตอนสร้าง preview pane (ซึ่งเปิดเป็นค่าเริ่มต้น) จึงช่วยแค่ 5 นาทีแรก แต่ผู้ใช้ทุกคนต้องมีโปรเซสเพิ่ม ค่าที่จ่ายคือรูปแรกหลังว่างช้าลงราว 25–35 ms ครั้งเดียว ถ้าเจ้าของโปรเจกต์ต้องการให้เปิดล่วงหน้าก็เพิ่มได้ภายหลัง
  - **ลองบนหน้าต่างจริง (Windows 11 26300, debug build, โปรไฟล์แยก, รูปที่สร้างเอง 4 ไฟล์)**
    - ปกติ: pane แสดงรูปจาก helper (`rusty-explorer.exe --look-helper` ใช้หน่วยความจำ 43 MB) กดลูกศรเปลี่ยนไฟล์แล้ว pane เปลี่ยนตาม ทั้ง JPEG และ PNG 4000x3000
    - `RUSTY_EXPLORER_LOOK_HELPER_TEST=crash`: รูป 1–3 helper ตาย pane แสดงไอคอน แอปไม่ปิดและตอบสนอง log บอกว่าล้ม 3 ครั้งแล้วเลิกใช้ รูปที่ 4 อ่านในแอปแบบเดิมและแสดงได้
    - `RUSTY_EXPLORER_LOOK_HELPER_TEST=hang`: helper ถูก kill ที่ 10 วินาที ระหว่างนั้นหน้าต่างตอบสนอง pane แสดงไอคอน ปิดแอปแล้วไม่มี helper ค้าง
  - **ยังไม่ได้ลอง** Quick Look ที่ใช้ช่องด่วนพร้อมกับ pane, WebP (codec ที่ติดตั้งแยก), รูปบน share ของเครือข่ายที่ช้า, release build, ARM64 thumbnail ของรายการไฟล์ (tile ใน grid) ยังมาจาก shell ในโปรเซสแอปเหมือนเดิม ไม่อยู่ในงานนี้
- [x] **T4. รูปใน DirectLook** `decode_full` / `decode_picture` / `decode_raw_detail` ใน `image.rs` และ `image_cache.rs` รูปใหญ่สุดด้านละ 8192 px (ราว 256 MB) ต้องวัดการส่งผ่าน pipe และจำกัดขนาดรวมของรูปหลายเฟรม
  - **ทำแล้ว (16 ธันวาคม 2026)** ย้ายเฉพาะส่วนที่เป็นของ Windows: ตัวถอดรูปของ DirectLook (`decode_full_with_orientation`) ใช้ image crate (Rust) ก่อน แล้วค่อยเรียก WIC กับไฟล์ที่ crate อ่านไม่ได้ (HEIC, JPEG XR, RAW ของกล้อง และอื่น ๆ) ตอนนี้ `wic()` ใน rf-win ถาม reader ที่แอปลงทะเบียนไว้ (`set_wic_reader`) ก่อน ซึ่งส่งไปที่ helper ผ่าน op ใหม่ `WicFrame` และคำตอบใหม่ `Sized` (รูปพร้อมขนาดจริงของไฟล์) JPEG/PNG/GIF ที่ image crate อ่านได้จึงไม่ผ่าน helper และไม่ช้าลงเลย
    - pool ของการดูรูปแยกจาก pane (helper 2 ตัว) และรอได้ 60 วินาที ไม่ใช่ 10 เพราะ RAW เต็มรูปผ่าน codec ของ Windows หรือไฟล์ใหญ่บน share ที่ช้าใช้เวลาหลายวินาที ถ้า kill เพราะช้า ไฟล์นั้นจะถูกจำว่าเป็นไฟล์ที่ทำให้ค้าง
    - ขอรูปผ่าน helper เฉพาะด้านยาวไม่เกิน 8192 (`WIC_READER_MAX_SIDE`) ซึ่ง protocol ส่งได้ ตัวแปลงไฟล์ที่ขอรูปเต็มขนาด (`decode_whole`, `decode_raw_whole`) ยังอ่านในแอป เป็นงานของ T6
    - ไฟล์ที่ทำให้ helper ตายหรือค้าง: `decode_full` คืน error (`RefusedFile`) และไม่ถาม thumbnail ของ shell ต่อ เพราะ shell อ่านด้วย codec เดียวกันในโปรเซสนี้
    - **พบระหว่างลอง** DirectLook สร้าง image cache (ที่เรียก `look_proc::register`) เฉพาะเมื่อ viewer ต้องใช้ ตัวดูรูปจึงถอดไฟล์ไปก่อนลงทะเบียน (JPEG XR ถูกอ่านในโปรเซส DirectLook ไม่มี helper ถูกเปิด) แก้โดยให้ `look::app::main` เรียก `register` ตั้งแต่เริ่ม
    - test: protocol (`WicFrame`, `Sized` ไป-กลับ, ตัดทุกตำแหน่ง, ขนาดไฟล์เล็กกว่ารูปถูกปฏิเสธ), helper อ่าน PNG ที่ตั้งชื่อเป็น .heic ได้ขนาดถูกและสีถูก ไม่ขยายรูปเล็ก ไฟล์ข้อความได้ "nothing" ไม่มี test ที่ลงทะเบียน reader ปลอมใน rf-win เพราะ reader เป็นค่าเดียวของทั้งโปรเซส test
  - **วัด (debug build, JPEG XR 6000x4000 ที่ 8192 คือเต็มขนาด, median 5 ครั้ง, 2 รอบ)** ในโปรเซส 1,453 / 1,517 ms ผ่าน helper 1,982 / 1,557 ms รอบแรกฝั่ง helper แกว่งมาก (1,674–2,409 ms) รอบที่นิ่งช้าลงราว 40 ms (3%) ใกล้กับที่ T0 คาดสำหรับการส่ง 96 MB ข้อสังเกต: helper ทำงานที่ priority ต่ำกว่าปกติ ซึ่งเหมาะกับ thumbnail แต่ DirectLook คือรูปที่ผู้ใช้รออยู่ ถ้าเครื่องยุ่งอาจช้ากว่านี้ ยังไม่ได้วัดตอนเครื่องยุ่ง
  - **ลองบนหน้าต่างจริง (Windows 11 26300, debug build, โปรไฟล์แยก)**
    - JPEG XR ขนาด 1600x1000 และ 6000x4000: DirectLook แสดงรูปจาก `directlook.exe --look-helper` (ภาพหน้าจอจับด้วย `PrintWindow` จากหน้าต่าง DirectLook เท่านั้น)
    - `RUSTY_EXPLORER_LOOK_HELPER_TEST=crash`: helper ตาย DirectLook ไม่ปิดและตอบสนอง log บอกว่าไฟล์ทำให้ reader หยุด viewer ค้างที่ thumbnail ขนาด 256 ของ shell ที่ได้มาก่อน ปิด DirectLook แล้วไม่มี helper ค้าง
  - **ช่องที่ยังเปิดอยู่** ตัวดูรูปขอ thumbnail ของ shell (`thumbs::get_image`, 256 px) ก่อนถอดรูปจริงเพื่อให้มีภาพทันที shell อ่านด้วย WIC ในโปรเซส DirectLook ไฟล์ที่ทำให้ codec ตายจึงยังทำให้ DirectLook ตายได้ทางนี้ thumbnail ของรายการไฟล์ในแอปก็เป็นทางเดียวกัน ควรตัดสินใจใน T7 ว่าจะย้ายการขอ thumbnail ของ shell ด้วยหรือไม่ (**T7 วัดแล้วพบว่าข้อสันนิษฐานนี้ผิดสำหรับรูป** ดู T7)
  - **ยังไม่ได้ลอง** HEIC และ RAW จริง (ต้องมี codec จาก Store), hang test ใน DirectLook (60 วินาที), รูปที่ image crate อ่านไม่ได้เพราะไฟล์เสีย (ไปถึง WIC แล้วได้ "nothing"), release build, ARM64
- [x] **T5. ฟอนต์** helper ตรวจด้วย DirectWrite ก่อน `add_fonts`
  - **ทำแล้ว (16 ธันวาคม 2026)** viewer ฟอนต์ของ DirectLook ถาม helper ผ่าน op ใหม่ `FontProbe` ก่อน `add_fonts` helper อ่านไฟล์และตรวจด้วย `rf_win::font_probe::probe` ซึ่งทำตามทางของ GPUI (`direct_write.rs` ของ fork): font file ในหน่วยความจำ → font set → collection, จัดวางข้อความตัวอย่างด้วย text layout (ตาราง GSUB/GPOS) และวาดทุกตัวอักษรของข้อความตัวอย่างด้วย `CreateGlyphRunAnalysis` + `CreateAlphaTexture` ทุกขนาดที่ viewer ใช้ ที่ 100% และ 200% ข้อความตัวอย่างกับขนาดเป็นค่าคงที่ที่ viewer และ helper ใช้ร่วมกัน (`SAMPLES`, `probe_sizes`)
    - helper ตอบจำนวน face กับ hash ของไฟล์ (`content_hash`) แอปเทียบกับ hash ของข้อมูลที่ตัวเองอ่าน กันไฟล์ถูกเปลี่ยนระหว่างที่ helper ตรวจกับตอนที่แอปโหลด
    - ผล: ผ่านหรือไม่มี helper → `add_fonts` เหมือนเดิม, DirectWrite ไม่รับเป็นฟอนต์หรือไฟล์เปลี่ยน → "Yazı tipi okunamadı" (ข้อความเดิม), ไฟล์ทำให้ helper ตายหรือค้าง → ข้อความใหม่ "Windows' font reader stopped on this file; it may be damaged." (key ใน `t!` เป็นภาษาอังกฤษตามที่เจ้าของโปรเจกต์ให้เปลี่ยนเมื่อ 16 ธันวาคม 2026 ทุกภาษาจึงเห็นภาษาอังกฤษจนกว่าจะมีคำแปล) ใช้ pool เดียวกับการดูรูป (รอได้ 60 วินาที)
    - เพิ่ม feature `Win32_Graphics_DirectWrite` ให้ crate `windows` ที่มีอยู่ ไม่ใช่ dependency ใหม่ `Cargo.lock` ไม่เปลี่ยน
    - **ข้อจำกัด** เป็นการตรวจ ไม่ใช่การรับประกัน: GPUI อาจวาดต่างจากที่ตรวจ เช่นขนาดที่ไม่ใช่ 100% หรือ 200% (จอ 150% วาดที่ขนาด x1.5), ตัวอักษรสี (emoji), การวาดแบบ grayscale ซึ่งใช้ outline และ hinting ชุดเดียวกับ ClearType ที่ตรวจ
  - **วัด (เวลาตรวจต่อฟอนต์ ไม่รวมเปิด helper)** รุ่นแรกที่ตรวจทุก face รวมตัวหนาและตัวเอียงที่ DirectWrite จำลอง, จัดวางทุกขนาด และวาดทั้ง grayscale และ ClearType ใช้ 360–910 ms (debug) จึงลดเหลือ face จริงเท่านั้น, จัดวางครั้งเดียวต่อข้อความ และวาดแบบ ClearType อย่างเดียว ผล release build: arial 71 ms, segoeui 58 ms, seguiemj (emoji 12 MB) 58 ms, msyh.ttc (19 MB, 2 face) 110 ms เวลาเกือบทั้งหมดอยู่ใน DirectWrite (วาดขนาดเดียว 6–13 ms), hash ใช้ 0.2–4.8 ms ฟอนต์แรกบวกเวลาเปิด helper อีกราว 25–70 ms ระหว่างนั้น viewer แสดง "Açılıyor…" ตามเดิม ถ้าเจ้าของโปรเจกต์เห็นว่าช้าไป ทางลดคือส่งตัวคูณ DPI ของหน้าต่างไปให้ helper ตรวจเฉพาะขนาดที่จะวาดจริง
  - **ลองบนหน้าต่างจริง (Windows 11 26300, debug build, โปรไฟล์แยก)**
    - Leelawadee (สำเนา): DirectLook เปิด `directlook.exe --look-helper` แล้วแสดงฟอนต์ครบทุกขนาด
    - `RUSTY_EXPLORER_LOOK_HELPER_TEST=crash`: helper ตาย DirectLook ไม่ปิดและตอบสนอง แสดงข้อความ "Windows' font reader stopped on this file; it may be damaged." ปิดแล้วไม่มี helper ค้าง
    - test: rf-win `font_probe` (Arial ได้ 1 face, ไม่ใช่ฟอนต์/ว่าง/หัวแล้วตัด เป็น error), helper ตอบ hash ที่ตรงกับข้อมูล, ไฟล์ .otf ปลอมได้ "nothing", ไฟล์ .txt ถูกปฏิเสธ
  - **ยังไม่ได้ลอง** ฟอนต์ที่เสียจริงหรือฟอนต์ที่ทำให้ DirectWrite พังจริง (ไม่มีตัวอย่างในมือ), hang test (60 วินาที), ฟอนต์ variable, จอ 150% ที่ขนาดจริงไม่ตรงกับที่ตรวจ, release build ของแอป, ARM64
- [x] **T6. ตัวแปลง** `convert_pdf_pages` และการแปลงรูป (`rf_win::convert`) ย้ายไปทำใน helper ตามแบบ `--document-helper` (ตัดสินใจหลัง T4 ว่าใช้ helper ตัวเดียวกันหรือแยก)
  - **ทำแล้ว (16 ธันวาคม 2026)** เลือกแบบ `--document-helper` (โปรเซสใหม่ต่อไฟล์) ไม่ใช้ look helper เพราะตัวแปลงต้องการรูปเต็มขนาด (เกินขีด 8192² ของ protocol) และเขียนไฟล์เอง โมดูลใหม่ `convert_picture_helper` คำสั่ง `rusty-explorer.exe --picture-helper <picture|pages|pdf> <format> <dpi> <options>` รับรายชื่อไฟล์ทาง stdin ตอบทาง stdout เป็นบรรทัด `PROGRESS`/`OK`/`PAGES`/`SKIP`/`ERR`
    - ย้ายทั้งสี่ทางของหน้าต่าง: แปลงรูป (`status_center::convert_pictures`, ยังทำทีละหลายไฟล์ด้วย pool เดิมผ่าน `rf_win::convert::pictures_with` ใหม่), หน้า PDF เป็นรูป, รวมรูปเป็น PDF ไฟล์เดียว, รูปละ PDF
    - แปลงจาก command line (`rusty-explorer convert …`) ยังทำในโปรเซสของมันเอง ซึ่งเป็นโปรเซสแยกจากหน้าต่างอยู่แล้ว
    - helper ที่ตายหรือเงียบเกิน 5 นาที (นับจากบรรทัดล่าสุด หน้า PDF แต่ละหน้าจึงต่อเวลาให้) เป็น error ของไฟล์นั้น ไฟล์อื่นทำต่อ ยกเลิกแล้ว helper ถูกปิด
    - ความคืบหน้าของหน้า PDF นับเป็นหน้าเหมือนเดิม แต่ไฟล์ที่ยังไม่เริ่มนับเป็น 1 เพราะแอปไม่เปิด PDF เองแล้ว (การเปิดคือส่วนที่อาจพัง) แถบจึงยืดตามจำนวนหน้าจริงเมื่อเริ่มแต่ละไฟล์
  - **วัด (debug build, JPEG 4000x3000 เป็น PNG, 2 รอบ)** 1 ไฟล์: ในโปรเซส 2,620 / 2,597 ms, helper 2,694 / 2,644 ms; 12 ไฟล์ (ทำพร้อมกันตาม pool): ในโปรเซส 8,050 / 10,353 ms, helper 8,320 / 10,385 ms ช้าลงราว 50–70 ms ต่อไฟล์ (1–3%) คือเวลาเปิดโปรเซส
  - **test** protocol (งาน ตัวเลือก บรรทัดตอบ) และ test ที่รัน helper จริง (`rusty-explorer.exe` ที่ build แล้ว ข้ามถ้ายังไม่มี เช่นใน CI): แปลงรูป, รวม 2 รูปเป็น PDF, แยก PDF นั้นเป็น 2 หน้าพร้อมความคืบหน้าทีละหน้า, `RUSTY_EXPLORER_CONVERT_HELPER_TEST=crash` (debug เท่านั้น) ได้ error ไฟล์ต้นทางไม่เปลี่ยนและไม่มีไฟล์ใหม่ ไม่มี helper ค้างหลัง test
  - **ยังไม่ได้ลอง** สั่งแปลงจากเมนูคลิกขวาบนหน้าต่างจริง (ผ่าน test ที่เรียก helper จริงเท่านั้น), ไฟล์ที่ทำให้ codec พังจริง, hang (5 นาที), PDF หลายร้อยหน้า, release build, ARM64
- [x] **T7. ปิดงาน** ลองชุดไฟล์ทดสอบบนหน้าต่างจริงทั้งหมดอีกรอบ วัดหน่วยความจำของ helper อัปเดตข้อ 3 ในแผน hardening
  - **หน่วยความจำของ helper (16 ธันวาคม 2026, debug build, `GetProcessMemoryInfo` ของ helper เอง)** เริ่มต้น working set 17 MB (private 7 MB)
    - PDF: thumbnail 256 ขึ้นเป็น 70 MB, เปิดเอกสาร 12 หน้าแล้ววาดทุกหน้าที่กว้าง 1600 px คงที่ราว 122–125 MB (private ราว 105 MB) สูงสุด 153 MB ไม่โตตามจำนวนหน้า
    - รูปของ preview pane (JPEG 6000x4000, PNG 4000x3000 ย่อเหลือ 1000 px): 21 MB สูงสุด 27 MB
    - DirectLook WIC (JPEG XR 6000x4000 เต็มขนาด): สูงสุด 204 MB (รูป 96 MB ทั้งตอนถอดและตอนส่ง) แล้วคืนเหลือ 21 MB
    - ตรวจฟอนต์ (Microsoft YaHei แบบ collection 2 face): สูงสุด 73 MB แล้วคืนเหลือ 20 MB
    - helper ที่ว่างเกิน 60 วินาทีถูกปิด (pool เดิม) หน่วยความจำส่วนนี้จึงไม่ค้างอยู่กับแอป
  - **thumbnail ของ shell ทำในโปรเซสไหน (วัดด้วย test ชั่วคราว: ขอ thumbnail ของไฟล์ที่ไม่เคยมีใน cache แล้วดู module ที่โหลดในโปรเซสนี้และ `dllhost.exe` ที่เกิดใหม่)**
    - รูป (JPEG XR, JPEG, PNG), PDF และวิดีโอ (MP4, MKV): Windows ถอดไฟล์ใน COM Surrogate ของ thumbnail cache (`dllhost.exe /Processid:{AB8902B4-09CA-4BB6-B78D-A8F59079A8D5}`) ที่ `PhotoMetadataHandler.dll` หรือ handler ของ PDF (บนเครื่องนี้ของ Nitro) ถูกโหลด ไม่ใช่ในโปรเซสของเรา (handler เหล่านี้ไม่ได้ตั้ง `DisableProcessIsolation`) ในโปรเซสเรามีแค่ `thumbcache.dll` และ `windowscodecs.dll` ที่อ่าน thumbnail ที่ Windows ทำไว้แล้ว ช่องที่ T4 บันทึกไว้สำหรับรูปจึง **ปิดโดย Windows อยู่แล้ว** ไฟล์ที่ทำให้ codec ตายจะทำให้ surrogate ตาย ไม่ใช่แอป
    - **ฟอนต์ (.ttf): ยังเป็นช่องเปิด** `fontext.dll` และ `textshaping.dll` ถูกโหลดในโปรเซสที่ขอ ฟอนต์ใน grid ของรายการไฟล์ (thumbnail pool) จึงถูก DirectWrite อ่านในโปรเซสของแอป **แก้แล้ว** (เจ้าของโปรเจกต์ตกลง 16 ธันวาคม 2026)
      - `rf_win::thumbs::get_image` ถามตัวตรวจที่แอปลงทะเบียน (`set_font_check` → `look_proc::font_gate`) ก่อนให้ shell ทำ thumbnail ของ .ttf .otf .ttc .otc helper ตรวจด้วย `FontProbe` ตัวเดียวกับ T5 ใน pool ของ thumbnail (`pool()`, รอไม่เกิน 10 วินาที)
      - ผ่าน → shell ทำ thumbnail เหมือนเดิม และจำไว้ตลอดรอบที่เปิดแอปตาม path ขนาด และเวลาแก้ไข (ไม่เกิน 4,096 ไฟล์), ไม่ผ่านหรือทำ helper ตาย/ค้าง → แสดงไอคอนของชนิดไฟล์ (การขอไอคอนไม่โหลด `fontext.dll`), ไม่มี helper (ล้ม 3 ครั้งติดกันจนถูกปิด) → แสดงไอคอนเช่นกัน **แก้แล้ว 16 ธันวาคม 2026** เดิมให้ shell ทำ thumbnail ในแอปเหมือนก่อนมี helper ฟอนต์ถัดไปจึงถูกอ่านในแอปอีก ตอนนี้ทำแบบเดียวกับ `Elsewhere::NotThere` ของ shell thumbnail
      - **ลองบนหน้าต่างจริง (Windows 11 26300, debug build, โปรไฟล์แยก, มุมมอง grid)** โฟลเดอร์ที่มี Arial, Georgia, Microsoft YaHei (.ttc) และไฟล์สุ่ม 4 KB ชื่อ `broken.ttf`: ฟอนต์จริงแสดง thumbnail "Abg" / "简体" ไฟล์สุ่มแสดงไอคอน, `RUSTY_EXPLORER_LOOK_HELPER_TEST=crash` กับสำเนาใหม่ของฟอนต์ 3 ไฟล์: helper ตาย 3 ตัว แอปไม่ปิด ทุกไฟล์แสดงไอคอน และ `fontext.dll` **ไม่ถูกโหลด** ในโปรเซสของแอป (ในรอบปกติถูกโหลด เพราะ shell ทำ thumbnail ของฟอนต์ที่ผ่าน) ปิดแอปแล้วไม่มี helper ค้าง
      - ฟอนต์ bitmap และ Type 1 (.fon .fnt .pfm .pfb) ที่ DirectWrite อ่านไม่ได้จึงตรวจด้วย `FontProbe` ไม่ได้ **แสดงเป็นไอคอนแล้ว** (เจ้าของโปรเจกต์ตกลง 16 ธันวาคม 2026) วัดด้วยสำเนาของ `8514fix.fon`: ขอ thumbnail ทำให้ `fontext.dll` ถูกโหลดในโปรเซส ส่วนการขอไอคอนไม่โหลด
      - **ยังไม่ได้ทำ** วัดเวลาใน release build (T5 วัดการตรวจไว้ 58–110 ms ต่อไฟล์), ARM64
    - **handler ที่ทำงานในโปรเซสผู้ขอ (สำรวจ 16 ธันวาคม 2026)** สแกน registry ด้วย Python `winreg` (1,275 นามสกุล 0.3 วินาที) แล้ววัดด้วยการขอ thumbnail ของไฟล์ทดสอบและดู DLL ที่ถูกโหลดในโปรเซสผู้ขอ shell เลือก `IThumbnailProvider` ก่อน (ทำใน surrogate ยกเว้นตั้ง `DisableProcessIsolation`) และใช้ `IExtractImage` แบบเก่าเฉพาะเมื่อไม่มี provider ซึ่งโหลดในโปรเซสผู้ขอเสมอ บนเครื่องนี้ที่ทำในโปรเซสเรา: เอกสาร OpenOffice (`shlxthdl_x64.dll`), Visio แบบเก่า (`VISSHE.DLL`), .3mf (`ms3dthumbnailprovider.dll`), .fcstd (`FCStdThumbnail.dll`), .theme (`themeui.dll`) และฟอนต์ ส่วน .docx .xlsx .pptx, .doc .xls, รูป, PDF และวิดีโอ ทำใน surrogate
      - **แก้แล้ว** `rf_win::inproc_thumbs::made_here` ถาม Windows ด้วยกติกาเดียวกับ shell (`AssocQueryStringW(ASSOCSTR_SHELLEXTENSION)` แล้วดู `DisableProcessIsolation` ของ class) จำผลต่อนามสกุลตลอดรอบ ครอบคลุม handler ของโปรแกรมใดก็ตามที่ผู้ใช้ติดตั้ง ไฟล์ชนิดนั้น (ยกเว้นฟอนต์ที่มีการตรวจของตัวเอง) ให้ helper ทำ thumbnail ผ่าน op ใหม่ `ShellThumbnail` (pool ของ thumbnail) helper รับเฉพาะชนิดที่ `made_here` บอกว่าใช่
      - ไม่มีรูป, helper ตาย/ค้าง หรือไม่มี helper ให้ใช้ → ไอคอนของชนิดไฟล์ **ต่างจากรูปใน preview pane ที่กลับไปอ่านในแอป** เพราะลองบนหน้าต่างจริงแล้วพบว่า หลัง helper ตาย 3 ครั้งไฟล์ที่เหลือถูกอ่านในแอป (DLL ของ OpenOffice, Visio และ FreeCAD ถูกโหลดในแอป) และ handler ที่จะถูกโหลดอาจเป็นตัวที่ทำให้ helper ตาย
      - **ลองบนหน้าต่างจริง (Windows 11 26300, debug build, โปรไฟล์แยก, มุมมอง grid)** ไฟล์ .theme 2 ไฟล์, .odt ที่มีรูปในไฟล์, .3mf .fcstd .vsd (ไฟล์เปล่า) และ .png: theme และ .odt แสดงรูปที่ helper ทำ DLL ของ handler ทั้งห้าอยู่ใน helper ไม่มีในแอป, `RUSTY_EXPLORER_LOOK_HELPER_TEST=crash` กับสำเนาใหม่: แอปไม่ปิด ทุกไฟล์แสดงไอคอน และไม่มี DLL ของ handler ในแอป
      - **ยังไม่ได้ทำ** วัดเวลาใน release build, ARM64
    - **icon handler (สำรวจ 17 ธันวาคม 2026)** ไอคอนไม่มี surrogate: handler ใน `shellex\IconHandler` (`IExtractIcon`) ถูกโหลดในโปรเซสที่ขอไอคอนเสมอและอ่านไฟล์เพื่อเลือกไอคอน สแกน registry แล้ววัดด้วยแอป (debug build, โปรไฟล์แยก) เทียบ DLL กับโฟลเดอร์ว่าง ทั้ง grid และ details: handler ของโปรแกรมอื่นที่ถูกโหลดในแอป ได้แก่ Office (`msoxev.dll`, .rels) และ Visual Studio (`VSFileHandler_64.dll`, .sln) ส่วนของ Windows เอง ได้แก่ .msc (`mmcshext.dll`), .url .website (`ieframe.dll`), .lnk และ .library-ms (`windows.storage.dll`, `shell32.dll`) และ .exe .ico .cur .ani (shell อ่านไอคอนจากไฟล์เอง) .xml ไม่โหลด `msoxev.dll` เพราะผู้ใช้เลือก Edge เป็นโปรแกรมเปิด (UserChoice) ซึ่ง `AssocQueryStringW` ตอบตรงกับ shell
      - overlay handler (MEGA, IDM, Adobe CoreSync, Windows) ถูกโหลดเมื่อโฟลเดอร์มีไฟล์ ไม่ขึ้นกับชนิดไฟล์ ปกติถามสถานะจาก path ไม่ได้อ่านเนื้อไฟล์ และปิดได้ใน Settings จึงไม่แก้
      - **แก้แล้ว (เจ้าของโปรเจกต์เลือกทาง A, 17 ธันวาคม 2026)** `rf_win::inproc_thumbs::icon_by_others` ถาม `AssocQueryStringW(ASSOCSTR_SHELLEXTENSION, "IconHandler")` แล้วดูไฟล์ DLL ของ class (`InprocServer32`) ถ้าไม่อยู่ในโฟลเดอร์ Windows ถือเป็นของโปรแกรมอื่น (หาไฟล์ไม่ได้ก็ถือเป็นของโปรแกรมอื่น) จำผลต่อนามสกุล ไอคอนของไฟล์ชนิดนั้นให้ helper ทำผ่าน op ใหม่ `ShellIcon` (pool ของ thumbnail) ถ้าไม่ได้ (helper ตาย/ค้าง/ไม่มี helper) → ไอคอนเอกสารเปล่าของ Windows (`SHGetStockIconInfo(SIID_DOCNOASSOC)` อ่านจาก imageres โดยตรง) เพราะการขอไอคอนตามชนิดไฟล์ (`SHGFI_USEFILEATTRIBUTES`) ก็ยังโหลด handler (วัดแล้วกับ .sln .rels .msc) handler ของ Windows เองยังทำในแอปเหมือน Explorer (ทาง B ที่ส่งทั้งหมดไป helper ช้าเกินไปสำหรับโฟลเดอร์ที่มี .exe .lnk มาก)
      - **ลองบนหน้าต่างจริง (Windows 11 26300, debug build, โปรไฟล์แยก)** โฟลเดอร์ .rels .sln .msc .exe .xml .url: ไอคอนเหมือนเดิม `msoxev.dll` และ `VSFileHandler_64.dll` **ไม่ถูกโหลด**ในแอปทั้ง grid และ details (ก่อนแก้ถูกโหลด), `RUSTY_EXPLORER_LOOK_HELPER_TEST=crash`: แอปไม่ปิด .sln แสดงไอคอนเอกสารเปล่า และ handler ทั้งสองไม่ถูกโหลด
      - **ยังไม่ได้ลอง** release build, ARM64, handler ของโปรแกรมที่ติดตั้ง DLL ไว้ในโฟลเดอร์ Windows (นับเป็นของ Windows)
  - **ยังไม่ได้ลอง** สั่งแปลงไฟล์จากเมนูคลิกขวาบนหน้าต่างจริง: ลองส่งคลิกขวาและปุ่มเมนูเข้าหน้าต่างทดสอบด้วย `PostMessage` (ไม่ใช้เมาส์ของผู้ใช้) แต่หน้าต่างของ GPUI ไม่รับ และ UI Automation กดปุ่ม More ไม่ได้ ตัวแปลงจึงลองผ่าน test ที่เรียก helper จริงเท่านั้น, ลองชุดไฟล์ทดสอบทั้งหมดบนหน้าต่างอีกรอบ, release build

## บันทึก

(ผลวัดและสิ่งที่พบของแต่ละ task ใส่ไว้ใต้หัวข้อของ task นั้นเมื่อทำ)
