---
tags: [rustyfiles, plan, ctx-menu]
status: done-untested
updated: 2026-12-10
---
# Menu timings

ข้อ 3 ของ [[Windows development plan]] commit `7d812173` merge เข้า `develop` (`0ebeccb1`) push แล้ว

## ทำอะไร
- Settings › Menu › **"Write the menu's timings to the log"** (`menu.log_timings`, ปิดโดยค่าเริ่มต้น) ข้อความตุรกี `Menü sürelerini günlüğe yaz` เขียนโดย agent
- คลิกขวาแต่ละครั้งเขียนหนึ่งบรรทัด target `rusty-explorer::menu` (เพิ่มใน default filter ของ `lib.rs` ที่ info) ลง `rusty-explorer.log`
- ช่วงที่วัด (จากเริ่ม `show_context_menu`): เมนูของเราสร้างหน้าต่างแล้ว → คำสั่งของ Windows ใส่ในเมนู (บอก "built at the click" หรือ "prepared ahead X s"; เวลาของ worker: รอคิว `sta` + สร้าง ทุก handler รวมกัน) → เมนูย่อยที่เลื่อนไปทีหลังกลับจาก worker หรือ "none, step skipped"
- ไม่ระบุส่วนขยายรายตัว (worker สร้างทุก handler พร้อมกัน)
- โค้ด: `MenuTimes`, `WorkerTimes` และ `MenuJob { queued, times }` ใน `crates/rf-app/src/ctx_menu.rs`; test `menu_times_tests` 3 ตัว

ตัวอย่าง: `menu timings (2 items, built at the click): our menu 12 ms; Windows' commands 231 ms (worker: 3 ms waiting for it, 220 ms building, all handlers together); submenus left for later 300 ms`

## ยังไม่ได้ทำ
- ยังไม่ได้ลองในหน้าต่างจริง (session ไม่มีเครื่องมือควบคุมหน้าจอ): คลิกไฟล์/พื้นที่ว่าง × เปิด/ปิด Prepare the menu ahead
- เมนูในโฟลเดอร์ Shell (`show_shell_fluent_menu`) และเมนูคลาสสิก (Shift / always classic) ไม่ได้จับเวลา
- "our menu" คือตอนสร้างหน้าต่างเสร็จ ไม่ใช่ตอนวาดเสร็จ
