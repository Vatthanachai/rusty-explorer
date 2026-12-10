---
tags: [rustyfiles, moc]
updated: 2026-12-10
---
# rustyfiles

ตัวจัดการไฟล์บน Windows เขียนด้วย Rust (GPUI) fork จาก `gelenmedya/rustyfiles` ไปที่ `Vatthanachai/rustyfiles`

## แผนงาน
- [[Windows development plan]] — แผนรวมสามหัวข้อ
- [[Picker bookmarks]] — ✅ เสร็จ รวมเข้า `develop` แล้ว
- [[Shared thumbnail cache]] — ✅ เสร็จ รวมเข้า `develop` แล้ว (2026-12-10)
- [[Check to update]] — ✅ เสร็จ รวมเข้า `develop` แล้ว (2026-12-10) พร้อมตรวจ SHA-256, ซ่อน Community และปุ่มกาแฟ
- เวลาโหลดเมนูคลิกขวา — ยังไม่เริ่ม (ข้อ 3 ใน [[Windows development plan]])

## แก้ไข
- [[rf-win test fixes]] — 3 branch push ขึ้น fork แล้ว ยังไม่เปิด PR

## อ้างอิง
- [[Crate layout]]
- [[Testing with an isolated profile]]
- [[Measuring the thumbnail cache]]
- [[Contribution rules]]
- [[Build environment]]

## Branch
| Branch | สถานะ |
|---|---|
| `develop` | `0cb58267` รวม picker-bookmarks, release 1.1.6, shared-thumb-cache และ check-to-update (fast-forward) push แล้ว |
| `feature/picker-bookmarks` | ปิดแล้ว |
| `feature/shared-thumb-cache` | ปิดด้วย git flow แล้ว (ลบทั้ง local และ remote) |
| `feature/check-to-update` | ปิดด้วย git flow แล้ว (`--keepremote`): ลบ local, เก็บ branch บน fork ไว้ที่ `0cb58267` |
| `fix/statepipe-test-hang` | `2f6f6b40` push แล้ว แตกจาก upstream `main` |
| `fix/pdf-render-width` | `dde917d3` push แล้ว แตกจาก upstream `main` |
| `fix/island-test-dpi` | `248a0560` push แล้ว แตกจาก upstream `main` |

## ค้างอยู่ (ตรวจ 2026-12-10)
- ซิงก์ fork กับ upstream: `develop` ตามหลัง upstream `main` 142 commit, conflict ที่ `README.md` (README ของ fork) ต้องแก้เอง
- เปิด PR ของ [[rf-win test fixes]] ไปที่ upstream: ยังไม่มี PR, upstream เดินไป 11 commit (ไม่มีอันที่แก้เรื่องเดียวกัน) ต้อง rebase ก่อน
- [[Check to update]]: เปิดดูในแอปจริงแล้ว ยังไม่ได้กด Check for updates / ดาวน์โหลดจริง, หัวข้อการ์ดซ้ำ "rustyfiles"
- โปรเซส test `rf_win` ค้าง 3 ตัว (PID 20164, 33728, 47704) ยังอยู่ ต้อง reboot
- `.gitignore`, `.ignore`, `obsidians/` commit ลง `develop` แล้ว (2026-12-10)
