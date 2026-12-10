---
tags: [rustyfiles, plan, done]
branch: feature/picker-bookmarks
source: docs/picker-bookmarks-plan.th.md
status: done
updated: 2026-12-10
---
# Picker bookmarks

หัวข้อ 1 ของ [[Windows development plan]] — **เสร็จและรวมเข้า `develop` แล้ว (2026-12-09)**

## สาเหตุเดิม
`render_bookmarks_bar` ข้ามการวาดเมื่อ workspace มี picker session จึงไม่เห็นแถบบุ๊กมาร์กใน dialog (upstream issue #1535)

## สิ่งที่ทำ
- `bookmarks.rs`: `read_saved`, `picker_folders` + tests กรองไฟล์/เว็บลิงก์/โฟลเดอร์ที่เข้าไม่ถึง/กลุ่มว่าง
- `bookmarks_bar.rs`: แสดงแถบ + เมนูรายการล้น (`»`) ในโหมด picker เปิดในแท็บปัจจุบัน ปิดการลากและเมนูแก้ไข
- `picker.rs`: โหลดรายการเบื้องหลังแบบจำกัดเวลาต่อรายการ (กัน network share ออฟไลน์ค้าง), คงชื่อไฟล์ใน Save As (`entering_bookmark`), กันส่งกลับโฟลเดอร์ที่เปิดไม่ได้ (`usable_picker_dir`)
- `workspace.rs`: เส้นขอบ command bar

## ผลทดสอบ
- `bookmarks` 6 passed, `picker` 17 passed
- ตรวจรับบนหน้าต่างจริง (`rustyfiles --pick`) ด้วย [[Testing with an isolated profile]] ครบทุกหัวข้อ รวม Save As ตรวจผ่าน UIA ValuePattern
