---
tags: [rustyfiles, reference, architecture]
updated: 2026-12-11
---
# Crate layout

| Crate | หน้าที่ |
|---|---|
| `rf-app` | interface (GPUI) |
| `rf-win` | ทุกอย่างที่คุยกับ Windows |
| `rf-core`, `rf-archive`, `rf-nearby` | ใช้ร่วมกับแอป macOS |
| `rf-dialog` | DLL ที่รันในโปรแกรมอื่นสำหรับ Open/Save |
| `rf-shellguard` | เฝ้า Explorer replacement |
| `rf-convert` | แกน converter (pure Rust) |
| `rf-elevate` | ตัวช่วยงานที่ต้องใช้สิทธิ์ admin (ติดตั้งใน Program Files ที่อ่านจาก HKLM) |
| `rustdecoder`, `rf-player` | ถอดรหัส/เล่นวิดีโอและเสียง |
| `rf-jxl` | เขียน JPEG XL |
| `rf-launcher` | `rusty-explorer.exe` ที่ root ของโฟลเดอร์ติดตั้ง แทน stub ของ Velopack |
| `rf-mac`, `macos/` | แอป macOS (นอก Windows workspace) |

release ใช้ `panic = "abort"`: งานที่อาจล้มรันใน helper process ของ `rusty-explorer.exe` เอง: แปลงตาราง (`convert_table`), แปลงเอกสาร/ข้อความ (`convert_doc_helper`, `--document-helper`), thumbnail วิดีโอ; DirectLook อยู่ในโปรเซสเดียวกับหน้าต่างไฟล์ ดู [[Risk audit 2026-12]]

ไฟล์ที่เกี่ยวกับแคชภาพ: `rf-app/src/image_cache.rs`, `rf-app/src/thumb_cache.rs`, `rf-core/src/thumbcache.rs` — ดู [[Shared thumbnail cache]]
