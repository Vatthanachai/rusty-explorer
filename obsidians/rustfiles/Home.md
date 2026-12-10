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
- [[Rename to Rusty Explorer]] — ✅ 2026-12-10 เปลี่ยนชื่อโปรแกรมทั้งหมดเป็น Rusty Explorer รวมเข้า `develop` แล้ว; คัดลอกค่าตั้งเดิม, คำลงท้ายตุรกี, splash ใหม่ (เหลือภาพใน `docs/readme`)

## แผนงาน
- [[Windows development plan]] — แผนรวมสามหัวข้อ
- [[Picker bookmarks]] — ✅ เสร็จ รวมเข้า `develop` แล้ว
- [[Shared thumbnail cache]] — ✅ เสร็จ รวมเข้า `develop` แล้ว (2026-12-10)
- [[Check to update]] — ✅ เสร็จ รวมเข้า `develop` แล้ว (2026-12-10) พร้อมตรวจ SHA-256, ซ่อน Community และปุ่มกาแฟ
- [[Menu timings]] — ✅ เวลาโหลดเมนูคลิกขวา รวมเข้า `develop` แล้ว (2026-12-10) ยังไม่ได้ลองในหน้าต่างจริง

## แก้ไข
- [[rf-win test fixes]] — [#1818](https://github.com/gelenmedya/rustyfiles/pull/1818) statepipe ✅ merged, [#1820](https://github.com/gelenmedya/rustyfiles/pull/1820) island ✅ merged, [#1819](https://github.com/gelenmedya/rustyfiles/pull/1819) pdf รอ review

## อ้างอิง
- [[Crate layout]]
- [[Testing with an isolated profile]]
- [[Measuring the thumbnail cache]]
- [[Contribution rules]]
- [[Build environment]]

## Branch
| Branch | สถานะ |
|---|---|
| `develop` | `0ebeccb1` push แล้ว (2026-12-10): merge upstream `0a638aa6` (`87ff1c2f`), งานเปลี่ยนชื่อ, [[Menu timings]] |
| `feature/rename-rusty-explorer` | รวมเข้า `develop` แล้ว ลบ local แล้ว |
| `feature/menu-timings` | merge เข้า `develop` แล้ว ลบ local แล้ว (ไม่เคย push) |
| `feature/picker-bookmarks` | ปิดแล้ว |
| `feature/shared-thumb-cache` | ปิดด้วย git flow แล้ว (ลบทั้ง local และ remote) |
| `feature/check-to-update` | ปิดแล้ว ลบ branch บน `origin` แล้ว (2026-12-10) |
| `fix/statepipe-test-hang` | PR #1818 merged แล้ว ลบทั้ง local, `origin`, `upstream-fork` (2026-12-10) |
| `fix/pdf-render-width` | merge เข้า `develop` แล้ว (`6b4b0f53`) แต่**เก็บ branch ไว้**จนกว่า PR #1819 จะปิด; `99a5c6c0` (แก้ตามที่ denfry ถาม: ตัด/เติมขอบแทนการย่อ) PR #1819 เปิดอยู่ CI ผ่าน merge กับ upstream `0a638aa6` ได้ไม่มี conflict test PDF 6/0 |
| `fix/island-test-dpi` | PR #1820 merged แล้ว ลบทั้ง local, `origin`, `upstream-fork` (2026-12-10) |

## ค้างอยู่ (ตรวจ 2026-12-10 รอบสอง)
- รอ review PR #1819 (pdf) ที่ upstream — ตอบคำถาม denfry แล้ว ยังไม่มีคำตอบกลับ
- [[Check to update]]: ยังไม่ได้กด Check for updates / ดาวน์โหลดจริงในแอป
- [[Menu timings]]: ยังไม่ได้คลิกขวาจริง (ไฟล์/พื้นที่ว่าง, เปิด/ปิด Prepare the menu ahead)
- [[Rename to Rusty Explorer]]: ภาพใน `docs/readme` ยังเป็นชื่อเดิม (ต้องถ่ายเอง)
- ข้อความตุรกีที่ agent เขียน (Check to update, Menu timings) ควรให้คนรู้ตุรกีตรวจ
- test ของ upstream ที่ไม่ผ่านบนเครื่องนี้: `transfer_view::speeds_are_in_the_apps_own_sizes` สุ่มพัง (รันเดี่ยวผ่าน); `rustdecoder` (ffmpeg) — test PDF ผ่านแล้วบน `develop` (6/0) หลัง merge `fix/pdf-render-width`
- `badges` (orphan branch บน `origin`) ต้องเก็บไว้: README ใช้ `downloads.json` จากมัน
- ถ้า build ฟ้อง `rustyfiles-shellguard` ไม่มี bin: cache ชื่อเดิมค้างใน `target` (เช่นจาก worktree ของ upstream) → `cargo clean -p rf-shellguard`
- ~~โปรเซส test `rf_win` ค้าง~~ หายแล้ว

## ผล test หลัง merge upstream `0a638aa6` (2026-12-10, `--features rf-app/no-app-updates`)
- rf-app 1562/0 (หลังงานต่อมา 1568/0), rf-core 542/0, rf-win 2659/2 (pdf สองตัว แก้ใน #1819)
