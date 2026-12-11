---
tags: [rustyfiles, fix, security, audit]
status: merged
updated: 2026-12-11
---
# Risk audit 2026-12

ไล่ตรวจโค้ดที่เสี่ยงทั้ง repo ทีละ crate/feature (26 task) บน `feature/open-in-editor-ignores-folder-scripts` ปิดด้วย git flow (`--no-ff`) เป็น merge `2a18eb9e` บน `develop` และ push แล้ว (2026-12-11) หนึ่ง commit ต่อหนึ่ง fix แผนละเอียดกับ fuzz harness อยู่ที่ `notes/risk-audit/` (gitignored อยู่แค่ในเครื่องนี้)

ประเภทความเสี่ยงที่ใช้: **S** ความปลอดภัย, **C** แอปปิดตัว, **D** ข้อมูลหาย, **F** interface ค้าง

## ที่แก้ (11)

| | ปัญหา | สาเหตุ | แก้ | commit |
|---|---|---|---|---|
| S | Open in editor รัน `code.bat` ที่วางไว้ในโฟลเดอร์ที่เปิด | fallback `cmd /c code .` ตั้ง `current_dir` เป็นโฟลเดอร์นั้น และ `cmd` หาโปรแกรมในโฟลเดอร์ปัจจุบันก่อน PATH | ตั้ง `NoDefaultCurrentDirectoryInExePath=1` ให้ `cmd` | `487b9f87` |
| S | ตัวช่วย admin (`rf-elevate`) ติดตั้งไปที่โฟลเดอร์ที่ผู้ใช้กำหนด | `program_files()` อ่าน `ProgramW6432`/`ProgramFiles` จาก environment ซึ่งผู้ใช้ตั้งเองได้ | อ่าน `ProgramFilesDir` จาก HKLM; +test | `2e5e784e` |
| C | ไฟล์ PSD ที่ปลอมขนาดใน header ทำให้แอปปิด | จองหน่วยความจำตามขนาดใน header (วัดได้ 340 GB) → allocation fail → abort | จำกัดด้าน/channel, `checked_mul`, จำกัดความยาวแถว RLE; +2 test | `51448257` |
| S/C | วิดีโอที่ crop เกินภาพ ทำให้ decoder อ่านเลยเฟรม | ค่า crop จาก SPS (H.264/HEVC) ไม่ถูกตรวจ แล้ว `d3d11::read_back` อ่านด้วย raw pointer | ตรวจด้วย `checked_add/mul` ก่อนเก็บ; +2 test | `33c1abf5` |
| S | version ของ add-on ในรายการชี้โฟลเดอร์อื่นได้ (`..\..`) | ใช้ version จาก `addons.json` เป็นชื่อโฟลเดอร์ตรง ๆ | `plain_version()` ก่อน `install()`; feature ปิดอยู่ (`ENABLED=false`) | `14db40af` |
| C | แปลงไฟล์ Word ที่ field มีตัวอักษรเช่น `ç` แล้วแอปปิด | `t[..9]` ตัดกลางตัวอักษร UTF-8 → panic | `t.get(..9)`; +test | `2e4c174f` |
| C | แปลง Markdown บางไฟล์แล้วแอปปิด | `markdown` 1.0.0 (รุ่นล่าสุด) `to_mdast` panic กับ ``"- ```\n1."`` และการแปลงรันในโปรเซสของแอป | แปลงเอกสาร/ข้อความใน helper process (`convert_doc_helper.rs`, `--document-helper`) แบบ `convert_table` | `74aa0ba4` |
| C | `contains_ignore_case` ค้นด้วยข้อความว่าง panic กับชื่อ ASCII | `windows(0)` panic | needle ว่าง = เจอเสมอ; +test (ยังไม่มีจุดไหนเรียกแบบนี้) | `a16e6c54` |
| F | คลิก bookmark ไป share ที่ออฟไลน์ หน้าต่างค้าง | `path.is_file()` บน interface thread (วัดได้ 21 s) | ถามบน background executor | `91beb75a` |
| F | DirectLook เปิดไฟล์ `.ttf`/`.ipynb` ใหญ่ ๆ แล้วทุกหน้าต่างค้าง | `prepare` อ่านทั้งไฟล์บน interface thread ไม่จำกัด (1 GB = 0.38 s จาก SSD) | `viewers::read_whole` หยุดที่ 256 MB; +test | `b6d94599` |
| F | DirectLook เปิด SVG ใหญ่แล้วทุกหน้าต่างค้าง | `decode::dimensions` parse SVG ทั้งไฟล์บน interface thread (20 MB = 0.7 s) | SVG > 2 MB ไม่ถามขนาด (เหมือน RAW); +test | `eaee73ad` |

## ข้อควรรู้ที่ได้จากการตรวจ
- release ใช้ `panic = "abort"`: panic ที่ไหนก็ปิดทั้งแอป `catch_unwind` ใน `embedded_thumb`, `dc_thumb`, `look/decode`, `convert_documents` ใช้ไม่ได้ใน release; งานที่อาจล้มต้องอยู่ใน helper process
- `std::fs::read` ของไฟล์ที่ใหญ่เกินหน่วยความจำ **ไม่ abort**: คืน `OutOfMemory` (ทดสอบไฟล์ sparse 64 GB, Rust 1.100) แต่ `vec![0; n]` ที่ใหญ่เกิน abort (กรณี PSD)
- `std::process::Command` ไม่หาโปรแกรมในโฟลเดอร์ปัจจุบัน (ตั้งแต่ Rust 1.58) อันตรายอยู่ที่ `cmd`/`powershell` หาเอง
- `VerQueryValueW` ยอมให้ string ยาวเกิน block ได้ ~1.75 เท่า แต่ buffer จาก `GetFileVersionInfoSizeW` = 2 เท่าของ block จึงไม่หลุดนอก buffer (`pe.rs` ปลอดภัย)
- DirectLook อยู่ในโปรเซสเดียวกับหน้าต่างไฟล์: งานช้าใน `prepare` ทำให้ทุกหน้าต่างค้าง

## ตรวจแล้วไม่ต้องแก้
- `rf-archive` sanitize ชื่อใน archive; การเรียกโปรแกรม (git ปิด fsmonitor/filters/protocols, PowerShell quoting); `rf-dialog` (pipe สุ่มชื่อ, ตรวจ client, จำกัด 16 MB); IPC pipes; network (github เท่านั้น, ตรวจ SHA-256), `rf-nearby` `safe_parts`
- fuzz ไม่เจอ panic: `rf-core` 306k + ชื่อไฟล์ 300k + parser ที่เหลือ 820k input; container 230k; av1/vp9/mpeg2/prores/dnx อย่างละ 30k; `doc_read` html/plain/docx 100k
- copy/delete (`fastcopy`, `fastdelete`), rename plan (`rename_no_replace`), flatten/restore, settings import (`PROGRAM_KEYS`), shellguard, registry commands (quote แล้ว), Windows Search scope, keyboard hook ทั้งสาม, raw slice ใน `rf-win` ทั้งหมด, Organizer template (ไม่มี `..`), `rf-launcher`, macOS (UniFFI, อ่านอย่างเดียว)

## ค้าง / ยังไม่ได้ลอง
- ยังไม่ได้ลองทุก fix ในหน้าต่างจริง และยังไม่ได้ build ARM64 (เครื่องนี้ไม่มี target)
- รายงาน bug `to_mdast` ให้ wooorm/markdown-rs (ยังไม่ได้ทำ)
- `cert::info` อ่านทั้งไฟล์ก่อนเช็ก 1 MB (บน background ไม่ทำให้ปิด) ไม่ได้แก้
- FTP เก็บรหัสผ่านใน URL (ตามที่ออกแบบไว้) ไม่ได้แก้
- การหาจุดค้างที่ลึกกว่า handler → method → disk ยังไม่ครอบคลุม: ถ้าจะทำต่อให้ log frame ที่ยาว (`ui_stall.rs`) ระหว่างคลิกใช้งานจริง

ผล test บน `eaee73ad`: rf-app 1574, rf-core 543, rf-win 2666 ผ่าน ไม่มีตก; release build ผ่าน (`-j 4`, รอบแรกถูกหยุดเพราะหน่วยความจำเหลือน้อย)
