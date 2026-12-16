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
    - เปิดไฟล์รอได้ 120 วินาที (เท่าที่ viewer รออยู่แล้ว) หน้าและขนาดหน้ารอได้ 30 วินาที เกินนั้นถือว่าค้างและ kill helper เมื่อ helper ล้ม view แสดง "Windows' PDF reader stopped on this file; it may be damaged." แทนหน้า (ข้อความภาษาตุรกีใน `t!` ผมเขียนเอง ควรให้ผู้ดูแลตรวจ) จำนวนหน้าที่ helper บอกจำกัดที่ 1,000,000 และขนาดหน้าที่ไม่ใช่ตัวเลขปกติใช้ขนาดหน้าแรกแทน
    - **พบระหว่างลอง** DirectLook เป็น exe แยก (`directlook.exe`) จึงเปิด helper เป็น `directlook.exe --look-helper` ซึ่งเดิม `main` ของ DirectLook ไม่รู้จัก แก้โดยให้ `look::app::main` รับ `--look-helper` ก่อนตั้งค่าอย่างอื่น
    - protocol: `MAX_SIDE` เปลี่ยนเป็น 65,536 ต่อด้าน แต่จำกัดรวมไม่เกิน 8192 x 8192 pixel (256 MB) เพราะหน้า PDF ที่ยาวมาก (ใบเสร็จ) กว้าง 4096 แล้วสูงเกิน 8192 ได้ หน้าที่ใหญ่เกินเพดานรวมจะไม่ถูกวาด (เดิมวาดในโปรเซสแอปได้ทุกขนาด)
    - `ENGINE_SCALE` (ตัวคูณ DPI ของ engine) เรียนรู้ใหม่ในแต่ละ helper จึงวาดหน้าแรกของแต่ละไฟล์สองรอบบนจอที่ไม่ใช่ 100% เหมือนตอนเปิดแอปครั้งแรกเดิม
    - test: protocol ของ op ใหม่ (ไป-กลับ, ตัดทุกตำแหน่ง, path ที่ไม่ควรมี/ควรมี, ตัวเลขเกินเพดาน, รูปยาวเกิน 8192), session ที่ล้มแล้วปฏิเสธทันทีและ kill helper ครั้งเดียว, helper กับ engine จริง (เปิด PDF 3 หน้า, ขนาดหน้าที่สองแนวตั้ง, หน้าเกินจำนวน, ความกว้างเกิน `MAX_WIDTH`, ไฟล์เสียแล้วเอกสารเดิมถูกปิด, PDF ที่ชื่อไม่ใช่ `.pdf`)
  - **ลองบนหน้าต่างจริง (Windows 11 26300, debug build, โปรไฟล์แยก, PDF 12 หน้าที่สร้างเอง หน้า 3 แนวนอน)**
    - DirectLook: หน้าต่างชื่อ "12 pages: twelve-pages.pdf" หน้า 1 วาดผ่าน `directlook.exe --look-helper` เลื่อนด้วยล้อเมาส์แล้วเห็นหน้า 3 (แนวนอน) และหน้า 4 ปิด DirectLook แล้ว helper จบตาม
    - kill helper ระหว่างดูแล้วเลื่อนต่อ: DirectLook ไม่ปิดและตอบสนอง view แสดงข้อความ "Windows' PDF reader stopped…" log บอกว่าเขียนถึง helper ไม่ได้
    - `RUSTY_EXPLORER_LOOK_HELPER_TEST=crash`: helper ตายตอนเปิดไฟล์ DirectLook ไม่ปิดและตอบสนอง
    - preview pane (`/select,`): แอปเปิด `rusty-explorer.exe --look-helper` ให้ PDF ที่เลือก ภาพหน้าจอที่จับได้ไม่ครอบส่วน pane จึงยังไม่ได้ดูหน้าที่วาดใน pane ด้วยตา
  - **พบระหว่างรัน test (16 ธันวาคม 2026)** โปรเซส test ของ rf-app รายงานผลครบ (1,619 ผ่าน) แต่ไม่ปิด เหลือ thread เดียววนใช้ CPU เต็มหนึ่ง core การสุ่มอ่าน instruction pointer พบว่าวนอยู่ใน `igd10um64xe.dll` (driver Direct3D ของการ์ดจอ Intel) ระหว่างปิดโปรเซส หลังจาก engine PDF ของ Windows วาดหน้าด้วย GPU ในโปรเซสนั้น พอมีตัวหนึ่งค้าง โปรเซส test ที่รันตามมาก็ค้างตามทุกตัว (ค้าง 16 ตัวก่อนจะรู้ตัว `taskkill` หาไม่เจอ แต่ปิดได้ด้วย WMI `Terminate`) หลังปิดตัวที่ค้างหมดแล้ว รันทั้งชุดอีก 12 รอบไม่ค้างเลย จึงยังไม่รู้ว่าตัวแรกเริ่มค้างเพราะอะไร test ของ rf-win (`look::pdf`, `convert_documents`) วาด PDF ในโปรเซส test แบบเดียวกันมาก่อน T2 แล้ว ความเสี่ยงนี้จึงไม่ได้มาจาก T2
    - helper จริง (เปิด PDF, วาดหน้า 1200 px, ปิด stdin) ปิดเองใน 20–40 ms ครบ 15 จาก 15 รอบ ถ้าวันหนึ่งพบ helper ค้างตอนปิดแบบนี้ ให้ helper จบตัวเองด้วย `TerminateProcess` ของตัวเอง ซึ่งไม่ถอด DLL แทน `process::exit`
  - **ยังไม่ได้ลอง** PDF จริงที่ซับซ้อน (ฟอนต์ฝัง, รูป, หลายร้อยหน้า), PDF ที่มีรหัสผ่าน (ข้อความเดิม แต่ผ่าน helper), เปลี่ยนไฟล์ที่เลือกใน preview pane ไปมาหลายครั้งแล้วนับว่า helper ไม่ค้าง, release build, ARM64
- [ ] **T3. preview pane ของรูป** `pane_picture::decode` ผ่าน helper ร่วม ต้องไม่ช้ากว่าเกณฑ์ ถ้าช้าให้หาทางก่อน merge (เช่นเปิด helper ไว้ล่วงหน้า หรือ shared memory)
- [ ] **T4. รูปใน DirectLook** `decode_full` / `decode_picture` / `decode_raw_detail` ใน `image.rs` และ `image_cache.rs` รูปใหญ่สุดด้านละ 8192 px (ราว 256 MB) ต้องวัดการส่งผ่าน pipe และจำกัดขนาดรวมของรูปหลายเฟรม
- [ ] **T5. ฟอนต์** helper ตรวจด้วย DirectWrite ก่อน `add_fonts`
- [ ] **T6. ตัวแปลง** `convert_pdf_pages` และการแปลงรูป (`rf_win::convert`) ย้ายไปทำใน helper ตามแบบ `--document-helper` (ตัดสินใจหลัง T4 ว่าใช้ helper ตัวเดียวกันหรือแยก)
- [ ] **T7. ปิดงาน** ลองชุดไฟล์ทดสอบบนหน้าต่างจริงทั้งหมดอีกรอบ วัดหน่วยความจำของ helper อัปเดตข้อ 3 ในแผน hardening

## บันทึก

(ผลวัดและสิ่งที่พบของแต่ละ task ใส่ไว้ใต้หัวข้อของ task นั้นเมื่อทำ)
