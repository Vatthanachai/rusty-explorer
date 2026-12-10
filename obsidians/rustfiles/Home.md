---
tags: [rustyfiles, moc]
updated: 2026-12-10
---
# Rusty Explorer (เดิม rustyfiles)

ตัวจัดการไฟล์บน Windows เขียนด้วย Rust (GPUI) fork จาก `gelenmedya/rustyfiles` ไปที่ `Vatthanachai/rusty-explorer`

## Repository (2026-12-10)
- `Vatthanachai/rusty-explorer` (remote `origin`) = repo หลักของเรา (เดิมชื่อ `Vatthanachai/rustyfiles` เปลี่ยนชื่อ 2026-12-10) ไม่ใช่ GitHub fork; ลิงก์ในโค้ด/README/`fork-release.yml` เปลี่ยนแล้ว (`9d6a4389`)
- `Vatthanachai/rustyfiles` (remote `upstream-fork`) = GitHub fork จริงของ `gelenmedya/rustyfiles` ใช้เปิด PR ไป upstream เท่านั้น
- ผลข้างเคียง: v1.1.6 ที่ติดตั้งไปแล้วอ่าน `addons.json` จากชื่อเดิม → ตอนนี้ได้รายการของ upstream (มี HyperTask เพิ่ม) และลิงก์ใน About ของ v1.1.6 ไปที่ fork; v1.1.6 ไม่มีการเช็กรุ่นใหม่

## เปลี่ยนชื่อ
- [[Rename to Rusty Explorer]] — 2026-12-10 เปลี่ยนชื่อโปรแกรมทั้งหมดเป็น Rusty Explorer (branch `feature/rename-rusty-explorer`)

## แผนงาน
- [[Windows development plan]] — แผนรวมสามหัวข้อ
- [[Picker bookmarks]] — ✅ เสร็จ รวมเข้า `develop` แล้ว
- [[Shared thumbnail cache]] — ✅ เสร็จ รวมเข้า `develop` แล้ว (2026-12-10)
- [[Check to update]] — ✅ เสร็จ รวมเข้า `develop` แล้ว (2026-12-10) พร้อมตรวจ SHA-256, ซ่อน Community และปุ่มกาแฟ
- เวลาโหลดเมนูคลิกขวา — ยังไม่เริ่ม (ข้อ 3 ใน [[Windows development plan]])

## แก้ไข
- [[rf-win test fixes]] — เปิด PR แล้ว: [#1818](https://github.com/gelenmedya/rustyfiles/pull/1818) statepipe, [#1819](https://github.com/gelenmedya/rustyfiles/pull/1819) pdf, [#1820](https://github.com/gelenmedya/rustyfiles/pull/1820) island

## อ้างอิง
- [[Crate layout]]
- [[Testing with an isolated profile]]
- [[Measuring the thumbnail cache]]
- [[Contribution rules]]
- [[Build environment]]

## Branch
| Branch | สถานะ |
|---|---|
| `develop` | `d08fe857` merge upstream `main` `836cf5ff` เข้ามาแล้ว (2026-12-10) push แล้ว; README ใช้ย่อหน้าของ fork |
| `feature/picker-bookmarks` | ปิดแล้ว |
| `feature/shared-thumb-cache` | ปิดด้วย git flow แล้ว (ลบทั้ง local และ remote) |
| `feature/check-to-update` | ปิดด้วย git flow แล้ว (`--keepremote`): ลบ local, เก็บ branch บน fork ไว้ที่ `0cb58267` |
| `fix/statepipe-test-hang` | `9953ceaa` rebase บน upstream `836cf5ff` แล้ว push แล้ว ไปที่ `origin` และ `upstream-fork`, PR เปิดแล้ว |
| `fix/pdf-render-width` | `ca0007ea` rebase บน upstream `836cf5ff` แล้ว push แล้ว ไปที่ `origin` และ `upstream-fork`, PR เปิดแล้ว |
| `fix/island-test-dpi` | `d5a5c39d` rebase บน upstream `836cf5ff` แล้ว push แล้ว ไปที่ `origin` และ `upstream-fork`, PR เปิดแล้ว |

## ค้างอยู่ (ตรวจ 2026-12-10)
- รอ review PR #1818, #1819, #1820 ที่ upstream
- [[Check to update]]: ยังไม่ได้กด Check for updates / ดาวน์โหลดจริง, หัวข้อการ์ดซ้ำ "rustyfiles"
- โปรเซส test `rf_win` ค้าง 3 ตัว (PID 20164, 33728, 47704) ยังอยู่ ต้อง reboot
- test ของ upstream ที่ไม่ผ่านบนเครื่องนี้หลัง merge: `transfer_view::speeds_are_in_the_apps_own_sizes` สุ่มพัง (race กับ test ที่สลับภาษา, รันเดี่ยวผ่าน); `convert_documents::our_pdf_is_drawn_by_windows_and_split_into_page_pictures` (1158×1637 แทน 827×1170) แก้ด้วย `fix/pdf-render-width`

## ผล test หลัง merge upstream (2026-12-10, `--features rf-app/no-app-updates`, ข้าม `statepipe`)
- rf-app 1508/0 (รอบแรก 1507/1 จาก test สุ่มพังด้านบน), rf-core 514/0, rf-win 2617/3 (island, pdf, convert_documents: ทั้งสามแก้ใน branch fix)
- branch fix บน upstream `836cf5ff`: pdf 5/0 (รวม convert_documents), island 6/0, statepipe 4/0