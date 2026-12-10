---
tags: [rustyfiles, reference, testing, memory]
updated: 2026-12-10
---
# Measuring the thumbnail cache

ใช้ใน [[Shared thumbnail cache]] สคริปต์อยู่ใน scratchpad ของ session (ไม่ได้อยู่ใน repo) — เขียนใหม่ได้จากรายละเอียดนี้

## ชุดภาพ
Python + Pillow: 4 โฟลเดอร์ (setA–setD) × 300 JPEG 1600×1200 วงรีสุ่มจาก seed `folder*100000+i` (thumbnail ~281 KB ต่อภาพที่ grid size 4)

## โปรไฟล์และการเปิดหลายหน้าต่างในโปรเซสเดียว
- `RUSTYFILES_CONFIG_DIR=<โฟลเดอร์ว่าง>` + `RUSTYFILES_INSTANCE=<ชื่อ>` → การเปิดครั้งที่สองส่งต่อไปที่สำเนาทดสอบ เปิดหน้าต่างใหม่ในโปรเซสเดียวกัน **ไม่ไปถึง rustyfiles ของผู้ใช้** (`RUSTYFILES_MULTI_INSTANCE=1` ใช้ไม่ได้ เพราะแยกโปรเซสทุกครั้ง)
- `RUSTYFILES_PREVIEW_TRACE=1`, `RUSTYFILES_MUTE=1`
- `settings.toml`: `default_view = "grid"`, `default_grid_size = 4`, `show_thumbnails = true`, `launch_in_new_window = true`, `thumb_disk_cache = false` (+ `thumb_cache_shared = true` สำหรับรอบเปิดสวิตช์)

## ขั้นตอน
เปิด A → เลื่อน (WM_MOUSEWHEEL ผ่าน PostMessage 120 ครั้ง) → เปิด A อีกหน้าต่าง → B → C → D แต่ละหน้าต่างเลื่อนจนสุด → ปิด 2–5 (WM_CLOSE) → เลื่อนหน้าต่างแรกกลับขึ้นบน หลังแต่ละขั้นอ่าน `PrivateMemorySize64` และบรรทัดสุดท้าย `thumb-stats` ใน `preview-trace.log`

## อ่าน trace
- `thumb-stats caches= charged_bytes= ready_images= unique_cache_bytes= unique_cache_images= shared_bytes= shared_images= unique_all_bytes=` — `unique_all_bytes` คือหน่วยความจำภาพจริง
- `thumb-shared-limit total= budget= freed_bytes= freed_images=` — ทุกครั้งที่เพดานรวมคืนภาพ

ดู [[Testing with an isolated profile]]
