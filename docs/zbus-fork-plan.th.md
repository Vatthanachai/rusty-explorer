# แผนย้าย zbus ที่แก้แล้วไปอยู่ใน fork

ร่าง 27 ธันวาคม 2026 สถานะ: **ไม่ต้องใช้แล้ว (30 ธันวาคม 2026)** `zbus` ออก 5.19.2 ที่แก้ทั้ง RUSTSEC-2026-0724 และ RUSTSEC-2026-0740 เราจึงใช้ตัวทางการจาก crates.io และลบ `vendor/zbus` แล้ว ส่วนที่เหลือของเอกสารนี้เป็นแผนเดิม (1.3.0 ยังใช้ `vendor/zbus`)

เป้าหมาย: ใช้ `zbus` จาก https://github.com/Vatthanachai/zbus แทนสำเนาใน `vendor/zbus` ผู้ใช้ไม่เห็นความต่าง จึงไม่ต้องออกรุ่นใหม่เพื่อเรื่องนี้

## ทำไมต้องมี zbus ของเราเอง

`zbus` 5.19 หยุดอ่านการเชื่อมต่อเมื่อได้ข้อความที่มี header field หรือ flag ที่ไม่รู้จัก (RUSTSEC-2026-0724) แอปจะขาดจาก D-Bus จนกว่าจะเปิดใหม่ ทาง `zbus` แก้ในรุ่น 6.9.0 เท่านั้น ส่วน GPUI ฝั่ง Linux, `accesskit_unix`, `atspi`, `ashpd` และ `oo7` ยังต้องใช้รุ่น 5 (branch `zbus-5` ของต้นทางก็ยังไม่มีตัวแก้ ตรวจ 27 ธันวาคม 2026)

## ข้อตัดสินใจ

- **ไม่ใช้ `main` ของ fork** เพราะเป็นรุ่น 6.9 `main` ตามต้นทางโดยไม่มีการแก้ ตัวแก้อยู่ใน branch `rusty-explorer-5.19` ซึ่งเริ่มจาก commit `7518d73d` ที่ใช้ออก 5.19.0
- **ล็อกด้วย `rev`** แบบเดียวกับ `rust-gpui-pre-windows`
- **`zvariant`, `zbus_names` และ `zbus_macros` มาจาก crates.io** ถ้าใช้ชุดใน fork จะมี `zvariant` สองชุดที่ใช้ร่วมกันไม่ได้

## ขั้นตอน

1. ใน fork: branch `rusty-explorer-5.19` มีตัวแก้ 3 ไฟล์ชุดเดียวกับ 1.3.0, เทสต์ `unknown_field_or_flag_is_ignored` และ `FORK.md`
2. ใน repo นี้: `Cargo.toml` ชี้ไปที่ fork, `Cargo.lock` เปลี่ยนเฉพาะที่มาของ `zbus`, `deny.toml` อนุญาต fork และลบ `vendor/zbus`
3. ตรวจ: เทียบโค้ดกับ 1.3.0, เทสต์, `cargo deny`, CI ทุกระบบ และลองการแจ้งเตือนกับหน้าต่างเลือกไฟล์ใน VM Ubuntu

## กติกาหลังย้าย

- fork ต้องเป็น public และห้ามลบหรือเขียนทับ commit ที่ล็อกไว้ ไม่อย่างนั้น build รุ่นที่ใช้ commit นั้นไม่ได้ (tag `v1.3.0` ใช้ `vendor/zbus` ของตัวเอง จึงไม่เกี่ยว)
- `cargo deny` ไม่แจ้ง advisory ของ crate ที่มาจาก git ทุกรอบ release ต้องดู https://rustsec.org/packages/zbus.html เอง
- จะแก้เพิ่ม: แก้ใน branch ของ fork เขียนใน `FORK.md` แล้วเลื่อน `rev` กับ `Cargo.lock` ที่นี่
- เลิกใช้ fork เมื่อทุก crate ข้างบนรับ `zbus` 6.9 ขึ้นไป: ลบบรรทัดใน `[patch.crates-io]` และใน `deny.toml`

## เตรียมไว้แล้ว (27 ธันวาคม 2026)

- fork มี branch `rusty-explorer-5.19` (commit `78a8a9dd`) ตามข้อ 1 เทสต์ของ `zbus` ผ่าน 26 ตัว
- repo นี้มี branch `feature/zbus-from-fork` (`bd25d121`) ตามข้อ 2 ยังไม่ merge
- โค้ดตรงกับ `vendor/zbus` ของ 1.3.0 ต่างแค่คอมเมนต์ 2 บรรทัดและเทสต์ใหม่ ใน `Cargo.lock` มี `zvariant` ชุดเดียว
- เทสต์ของ `rf-linux` ผ่าน 700 ตัว (Ubuntu 24.04 ใน WSL) และ `cargo deny check advisories sources` ผ่านทั้งสอง lockfile

## เหลือเมื่อสั่งให้ทำ

1. ดูก่อนว่ายังจำเป็นไหม: ถ้า GPUI รับ `zbus` 6.9 แล้ว ให้ลบ `vendor/zbus` แทนการย้าย และดู advisory ใหม่ของ `zbus`
2. นำ `feature/zbus-from-fork` ขึ้นมาบน `develop` ล่าสุด แล้วรอ CI ทุกระบบ
3. ลองการแจ้งเตือนกับหน้าต่างเลือกไฟล์ใน VM Ubuntu (ยังไม่ได้ลอง แค่เปิดโปรแกรมกับหน้า Settings ได้)
4. merge เข้า `develop` และแก้สถานะในเอกสารนี้
