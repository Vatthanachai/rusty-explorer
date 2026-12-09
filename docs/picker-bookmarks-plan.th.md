# บุ๊กมาร์กในหน้าต่าง Open, Save As และ Select Folder

Branch `feature/picker-bookmarks` แตกจาก `develop` ด้วย Git Flow สำหรับหัวข้อแรกใน [แผนพัฒนา Windows](windows-development-plan.th.md)

## เป้าหมายและขอบเขต

เมื่อเปิด **Settings → Appearance → Bookmarks bar** ผู้ใช้เลือกโฟลเดอร์จากบุ๊กมาร์กเดิมใน dialog ของ rustyfiles ได้ในคลิกเดียว สาเหตุที่เดิมไม่เห็นแถบคือ `render_bookmarks_bar` ข้ามการวาดเมื่อ workspace มี picker session ผู้ใช้ upstream เคยขอพฤติกรรมนี้ใน [issue 1535](https://github.com/gelenmedya/rustyfiles/issues/1535) ซึ่งถูกย้ายไป Discussions

ใช้รายการจากหน้าต่างหลักเมื่ออยู่ในโปรเซสเดียวกัน หรืออ่านรายการที่บันทึกไว้เมื่อ picker ทำงานแยกโปรเซส กรองไฟล์ เว็บลิงก์ โฟลเดอร์ที่เข้าไม่ถึง และกลุ่มที่ว่างออก คงลำดับ กลุ่มย่อย และปุ่มดูรายการล้นไว้ รุ่นแรกใช้การตั้งค่าเดิมและให้จัดการบุ๊กมาร์กจากหน้าต่างหลัก

## งานพัฒนา

- [x] ตรวจเส้นทางจากคำขอของแอปอื่นไปยัง picker และตำแหน่งที่แถบถูกซ่อน
- [x] เตรียมรายการโฟลเดอร์เบื้องหลังเมื่อเปิด dialog (จำกัดเวลาเช็กต่อรายการกัน network share ที่ออฟไลน์ค้าง) และซ่อนแถบเมื่อรายการว่าง
- [x] ใช้แถบและเมนูกลุ่มเดิม เปิดปลายทางในแท็บปัจจุบัน กันการลากเพื่อแก้ไขรายการใน dialog และกันไม่ให้ส่งกลับโฟลเดอร์ที่ถูกย้ายจนเปิดไม่สำเร็จ
- [x] เพิ่ม regression test สำหรับลำดับ กลุ่มซ้อน โฟลเดอร์หาย ไฟล์ เว็บลิงก์ และโฟลเดอร์ที่ถูกย้ายหลังเปิด dialog

ไฟล์ที่แก้ไขบน `feature/picker-bookmarks`:
- [bookmarks.rs](../crates/rf-app/src/bookmarks.rs): เพิ่ม `read_saved`, `picker_folders` และชุดทดสอบการกรองโฟลเดอร์และกลุ่มซ้อน
- [bookmarks_bar.rs](../crates/rf-app/src/bookmarks_bar.rs): แสดงแถบและเมนูรายการล้นในโหมด picker เปิดปลายทางในแท็บปัจจุบัน และปิดการลาก/เมนูแก้ไข
- [picker.rs](../crates/rf-app/src/picker.rs): โหลดรายการบุ๊กมาร์กเบื้องหลังแบบจำกัดเวลา คงชื่อไฟล์ใน Save As (`entering_bookmark`) และกันการส่งกลับโฟลเดอร์ที่เปิดไม่สำเร็จ (`usable_picker_dir`)
- [workspace.rs](../crates/rf-app/src/workspace.rs): ปรับเส้นขอบด้านบนของ command bar ให้สอดคล้องเมื่อ picker มีแถบบุ๊กมาร์ก

## การตรวจรับบน Windows

ใช้โปรไฟล์ชั่วคราวผ่าน `RUSTYFILES_CONFIG_DIR` และ `RUSTYFILES_MULTI_INSTANCE=1`

- [x] รัน `cargo test --locked -p rf-app --lib bookmarks` และบันทึกผล (`bookmarks`: 6 passed, 0 failed; `picker`: 17 passed, 0 failed; `cargo build --locked -p rf-app --bin rustyfiles` ผ่าน)
- [ ] ใน Open และ Select Folder ทดลองคลิกบุ๊กมาร์กทั้งจากแถบ กลุ่มย่อย และรายการล้น ตรวจว่าพาธที่ส่งกลับตรงกับที่เลือก
- [ ] ใน Save As พิมพ์ชื่อไฟล์ เปลี่ยนโฟลเดอร์ผ่านบุ๊กมาร์ก และตรวจว่าชื่อเดิมคงอยู่จนยืนยันบันทึก
- [ ] สลับลำดับบุ๊กมาร์กในหน้าต่างหลัก เปิด picker ใหม่ ตรวจลำดับล่าสุดและตรวจว่า Ctrl+คลิกไม่เปิดแท็บอื่น
- [ ] ปิดการตั้งค่าแถบ ทดสอบรายการว่าง และย้ายโฟลเดอร์หลังเปิด dialog ตรวจว่ายังไปโฟลเดอร์อื่นหรือยกเลิกได้
