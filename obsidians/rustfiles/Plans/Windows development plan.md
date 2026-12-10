---
tags: [rustyfiles, plan]
source: docs/windows-development-plan.th.md
updated: 2026-12-10
---
# Windows development plan

ข้อเสนอ ณ 2026-12-09 แต่ละหัวข้อแยกเป็น PR ได้ ก่อนเริ่มให้ตรวจ issue/PR ล่าสุดของ upstream

1. **บุ๊กมาร์กใน Open / Save As** → [[Picker bookmarks]] ✅
2. **จำกัดหน่วยความจำรวมของแคชภาพหลายหน้าต่าง** → [[Shared thumbnail cache]] ✅ (รวมเข้า `develop` 2026-12-10)
3. **แสดงเวลาที่ใช้โหลดเมนูคลิกขวา** → [[Menu timings]] ✅ (รวมเข้า `develop` 2026-12-10)
   - ตัวเลือกวินิจฉัย ปิดโดยค่าเริ่มต้น
   - วัด: คลิก → เมนูหลักแสดง, ขอรายการ Shell → ได้คำตอบ, คลิก → เมนูย่อยพร้อม
   - ระบุว่าใช้ผลที่เตรียมไว้ล่วงหน้าหรือโหลดใหม่; ห้ามกล่าวหาส่วนขยายรายตัวจากเวลารวม
   - โค้ด: `crates/rf-app/src/ctx_menu.rs`

ต้นฉบับ: `docs/windows-development-plan.th.md`
