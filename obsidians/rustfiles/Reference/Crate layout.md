---
tags: [rustyfiles, reference, architecture]
updated: 2026-12-10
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
| `rf-mac`, `macos/` | แอป macOS (นอก Windows workspace) |

ไฟล์ที่เกี่ยวกับแคชภาพ: `rf-app/src/image_cache.rs`, `rf-app/src/thumb_cache.rs`, `rf-core/src/thumbcache.rs` — ดู [[Shared thumbnail cache]]
