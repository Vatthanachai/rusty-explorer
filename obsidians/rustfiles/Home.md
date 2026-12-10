---
tags: [rustyfiles, moc]
updated: 2026-12-10
---
# Rusty Explorer (เดิม rustyfiles)

ตัวจัดการไฟล์บน Windows เขียนด้วย Rust (GPUI) fork จาก gelenmedya/rustyfiles ไปที่ `Vatthanachai/rusty-explorer`

## Repository (2026-12-10)
- `Vatthanachai/rusty-explorer` (remote `origin`) = repo หลักของเรา (เดิมชื่อ `Vatthanachai/rustyfiles` เปลี่ยนชื่อ 2026-12-10) ไม่ใช่ GitHub fork; ลิงก์ในโค้ด/README/`fork-release.yml` เปลี่ยนแล้ว (`9d6a4389`)
- ไม่มี remote ของ repo ต้นฉบับแล้ว: ลบ `upstream-fork` ออกเมื่อ 2026-12-10 และทำงานเฉพาะใน `Vatthanachai/rusty-explorer`
- `addons.json` บน `main` เป็นรายการว่างแล้ว: รุ่นที่ติดตั้งไปแล้วไม่เห็น add-on ใหม่หรืออัปเดต (ตัวที่ติดตั้งไว้ยังใช้ได้); v1.1.6 ไม่มีการเช็กรุ่นใหม่
- ไม่มีลิงก์ไป repo ต้นฉบับในโปรเจกต์แล้ว เหลือแค่ชื่อในเครดิต (ข้อความธรรมดา), `LICENSE` (MIT ต้องเก็บ), gpui-pre-windows และ rarchive (ตัดสินใจคงไว้ 2026-12-10)

## Release
- **v1.2.0** — tag `v1.2.0` บน `main` (`abf3b07d`) push 2026-12-10 → `fork-release.yml` build; ร่างข้อความ [[v1.2.0 notes]] (ใส่ด้วย `gh release edit` หลัง workflow เสร็จ)

## เปลี่ยนชื่อ
- [[Rename to Rusty Explorer]] — ✅ 2026-12-10 เปลี่ยนชื่อโปรแกรมทั้งหมดเป็น Rusty Explorer รวมเข้า `develop` แล้ว; คัดลอกค่าตั้งเดิม, คำลงท้ายตุรกี, splash ใหม่ และภาพใน `docs/readme` (ถ่ายใหม่ใน release 1.2.0)

## แผนงาน
- [[Windows development plan]] — แผนรวมสามหัวข้อ
- [[Picker bookmarks]] — ✅ เสร็จ รวมเข้า `develop` แล้ว
- [[Shared thumbnail cache]] — ✅ เสร็จ รวมเข้า `develop` แล้ว (2026-12-10)
- [[Check to update]] — ✅ เสร็จ รวมเข้า `develop` แล้ว (2026-12-10) พร้อมตรวจ SHA-256, ซ่อน Community และปุ่มกาแฟ
- [[Menu timings]] — ✅ เวลาโหลดเมนูคลิกขวา รวมเข้า `develop` แล้ว (2026-12-10) ยังไม่ได้ลองในหน้าต่างจริง

## งานเก็บกวาด (2026-12-10)
- คอมเมนต์ภาษาตุรกีแปลเป็นอังกฤษ (ยกเว้นข้อความ i18n) — merge `c3784656`
- ลิงก์ดาวน์โหลด/issue/clone ชี้มาที่ rusty-explorer — merge `827ca547`
- ไม่มีลิงก์ repo ต้นฉบับ, ลบ `release.yml` ของต้นฉบับ, **ปิด add-on** (`addons::ENABLED = false`, HyperDownload/HyperTask), ลบ Sponsor/Scoop/FUNDING — merge `9c20f8c4`

## แก้ไข
- [[rf-win test fixes]] — #1818 statepipe ✅ merged, #1820 island ✅ merged, #1819 pdf ปิดเอง (2026-12-10) — โค้ดอยู่ใน `develop` แล้ว

## อ้างอิง
- [[Crate layout]]
- [[Testing with an isolated profile]]
- [[Measuring the thumbnail cache]]
- [[Contribution rules]]
- [[Build environment]]

## Branch
| Branch | สถานะ |
|---|---|
| `main` | `abf3b07d` = release 1.2.0 (tag `v1.2.0`), push แล้ว |
| `develop` | `d69646ce` push แล้ว (2026-12-10): merge `main` กลับมาหลัง release 1.2.0 |
| `release/1.2.0` | merge เข้า `main` และ tag แล้ว ลบ local แล้ว (ไม่เคย push) |
| `feature/english-comments`, `feature/repo-links`, `feature/no-upstream-links` | merge เข้า `develop` แล้ว ลบ local แล้ว (ไม่เคย push) |
| `feature/rename-rusty-explorer` | รวมเข้า `develop` แล้ว ลบ local แล้ว |
| `feature/menu-timings` | merge เข้า `develop` แล้ว ลบ local แล้ว (ไม่เคย push) |
| `feature/picker-bookmarks` | ปิดแล้ว |
| `feature/shared-thumb-cache` | ปิดด้วย git flow แล้ว (ลบทั้ง local และ remote) |
| `feature/check-to-update` | ปิดแล้ว ลบ branch บน `origin` แล้ว (2026-12-10) |
| `fix/statepipe-test-hang` | PR #1818 merged แล้ว ลบทั้ง local, `origin`, `upstream-fork` (2026-12-10) |
| `fix/pdf-render-width` | merge เข้า `develop` (`6b4b0f53`) แล้ว PR #1819 ปิดเอง; ลบ branch ทุกที่แล้ว (2026-12-10) |
| `fix/island-test-dpi` | PR #1820 merged แล้ว ลบทั้ง local, `origin`, `upstream-fork` (2026-12-10) |

## ค้างอยู่ (ตรวจ 2026-12-10 รอบสาม)
- release v1.2.0: รอ workflow เสร็จแล้วใส่ข้อความจาก [[v1.2.0 notes]]
- [[Check to update]]: ยังไม่ได้กด Check for updates / ดาวน์โหลดจริงในแอป (ลองได้หลัง v1.2.0 เผยแพร่ ด้วยรุ่นที่เก่ากว่า)
- การคัดลอกค่าตั้งจาก `%APPDATA%\rustyfiles`: ยังไม่ได้ลองกับโปรไฟล์จริง
- [[Menu timings]]: ยังไม่ได้คลิกขวาจริง (ไฟล์/พื้นที่ว่าง, เปิด/ปิด Prepare the menu ahead)
- ข้อความตุรกีที่ agent เขียน (Check to update, Menu timings, "Eklentiler bu sürümde kapalı.") ควรให้คนรู้ตุรกีตรวจ
- สวิตช์ HyperTask ในหน้า Dock ยังแสดงแต่ไม่มีผล (ซ่อนต้องแก้ test ที่บังคับว่าทุกค่า `dock_*` มีปุ่ม)
- แอป macOS ยังไม่ได้ build หลังแก้ลิงก์ (ต้องใช้ Mac)
- test ของ upstream ที่ไม่ผ่านบนเครื่องนี้: `transfer_view::speeds_are_in_the_apps_own_sizes` สุ่มพัง (รันเดี่ยวผ่าน); `rustdecoder` (ffmpeg) — test PDF ผ่านแล้วบน `develop` (6/0) หลัง merge `fix/pdf-render-width`
- `badges` (orphan branch บน `origin`) ต้องเก็บไว้: README ใช้ `downloads.json` จากมัน
- ถ้า build ฟ้อง `rustyfiles-shellguard` ไม่มี bin: cache ชื่อเดิมค้างใน `target` (เช่นจาก worktree ของ upstream) → `cargo clean -p rf-shellguard`
- ~~โปรเซส test `rf_win` ค้าง~~ หายแล้ว

## ผล test ก่อน release 1.2.0 (2026-12-10, `cargo test --workspace --locked`)
- ผ่านทั้งหมด ยกเว้น `rustdecoder` dnx/gpu_mpeg2/mxf/prores (ffmpeg บนเครื่องนี้ ตกมาตั้งแต่ก่อน)

## ผล test หลัง merge upstream `0a638aa6` (2026-12-10, `--features rf-app/no-app-updates`)
- rf-app 1562/0 (หลังงานต่อมา 1568/0), rf-core 542/0, rf-win 2659/2 (pdf สองตัว แก้ใน #1819)
