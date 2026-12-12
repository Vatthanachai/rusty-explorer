---
tags: [rustyfiles, moc]
updated: 2026-12-12
---
# Rusty Explorer (เดิม rustyfiles)

ตัวจัดการไฟล์บน Windows เขียนด้วย Rust (GPUI) fork จาก gelenmedya/rustyfiles ไปที่ `Vatthanachai/rusty-explorer`

## Repository (2026-12-10)
- `Vatthanachai/rusty-explorer` (remote `origin`) = repo หลักของเรา (เดิมชื่อ `Vatthanachai/rustyfiles` เปลี่ยนชื่อ 2026-12-10) ไม่ใช่ GitHub fork; ลิงก์ในโค้ด/README/`fork-release.yml` เปลี่ยนแล้ว (`9d6a4389`)
- ไม่มี remote ของ repo ต้นฉบับแล้ว: ลบ `upstream-fork` ออกเมื่อ 2026-12-10 และทำงานเฉพาะใน `Vatthanachai/rusty-explorer`
- `addons.json` บน `main` เป็นรายการว่างแล้ว: รุ่นที่ติดตั้งไปแล้วไม่เห็น add-on ใหม่หรืออัปเดต (ตัวที่ติดตั้งไว้ยังใช้ได้); v1.1.6 ไม่มีการเช็กรุ่นใหม่
- ไม่มีลิงก์ไป repo ต้นฉบับในโปรเจกต์แล้ว เหลือแค่ชื่อในเครดิต (ข้อความธรรมดา), `LICENSE` (MIT ต้องเก็บ), gpui-pre-windows และ rarchive (ตัดสินใจคงไว้ 2026-12-10)

## Release
- **v1.2.2** — ไอคอน R สีเขียวและสีเขียวทั้งแอป; tag `v1.2.2` บน `main` (`277b94ea`) push 2026-12-12 → `fork-release.yml` build เสร็จ, published แล้ว (ไฟล์ครบ 8) และใส่ข้อความ [[v1.2.2 notes]] แล้ว 2026-12-12
- **v1.2.1** — tag `v1.2.1` บน `main` (`321231f4`) push 2026-12-11 → `fork-release.yml` build เสร็จ, published แล้ว (ไฟล์ครบ 8) และใส่ข้อความ [[v1.2.1 notes]] แล้ว 2026-12-12 (fix จาก [[Risk audit 2026-12]])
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
- ข้อความที่ fork นี้เขียน (16 ข้อความ) เป็นภาษาอังกฤษทั้งใน `t!()` และ `i18n_en.rs` ไม่มีตุรกี; สวิตช์ HyperTask ซ่อนขณะ add-on ปิด (`dock_page::entries`) — `feature/hide-hypertask`
- ไม่มีลิงก์ repo ต้นฉบับ, ลบ `release.yml` ของต้นฉบับ, **ปิด add-on** (`addons::ENABLED = false`, HyperDownload/HyperTask), ลบ Sponsor/Scoop/FUNDING — merge `9c20f8c4`

## แก้ไข
- [[Risk audit 2026-12]] — ✅ ตรวจความเสี่ยงทั้ง repo 26 task, แก้ 11 จุด (ความปลอดภัย, แอปปิด, interface ค้าง) merge `2a18eb9e` เข้า `develop` และ push แล้ว (2026-12-11) ยังไม่ได้ลองในหน้าต่างจริง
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
| `main` | `321231f4` = release 1.2.1 (tag `v1.2.1`), push แล้ว 2026-12-11; ก่อนหน้า `e3179d47` = 1.2.0 |
| `develop` | `429912bc` push แล้ว (2026-12-11): รับ `main` หลัง release 1.2.1 |
| `release/1.2.1` | เสร็จแล้ว: release v1.2.1 published; finish ด้วย git flow (merge เข้า `main` + `develop`, tag `v1.2.1` สร้างเองเพราะ git flow ไม่มี prefix `v`) ลบ local แล้ว (ไม่เคย push) (2026-12-11) |
| `feature/open-in-editor-ignores-folder-scripts` | ปิดด้วย git flow (`--no-ff`) แล้ว ลบ local แล้ว (ไม่เคย push branch) (2026-12-11) |
| `hotfix/release-tag-lookup`, `feature/own-dependency-forks` | merge แล้ว ลบ local แล้ว (ไม่เคย push) (2026-12-11) |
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

## ค้างอยู่ (ตรวจ 2026-12-11)
- ~~release v1.2.0~~ เผยแพร่แล้ว 2026-12-11 พร้อมข้อความจาก [[v1.2.0 notes]] (รอบแรกตกที่ขั้น publish: `commits/tags/<tag>` ได้ HTTP 422 แก้เป็น `commits/refs/tags/<tag>`)
- repo ของ dependency (rarchive, hyperdownload, hypertask, gpui-pre-windows, scoop-rusty-explorer) อยู่ใต้ `Vatthanachai` และออกจาก fork network แล้ว: Rusty Explorer กับ HyperTask ดึง `gpui-pre-windows` จาก fork เรา (rev เดิม); `rarchive` ยังมาจาก crates.io
- GitHub Actions ของ `hypertask` และ `scoop-rusty-explorer` เปิดแล้ว (CI ผ่านทั้งคู่ 2026-12-11); fork ของ hyperdownload/hypertask ไม่มี release (ต้องสร้างเองถ้าจะเปิด add-on)
- `scoop-rusty-explorer` (2026-12-11): `bucket/rusty-explorer.json` ชี้ release ของเรา (Portable.zip x64/arm64, hash จาก `.sha256`); `rustyfiles.json` ย้ายไป `deprecated/`. release ใส่ Portable.zip ตั้งแต่รุ่นหลัง 1.2.0 (`fork-release.yml`) → ก่อนถึงตอนนั้น `scoop install` โหลด 1.2.0 ไม่ได้; หลังออกรุ่นถัดไปให้ดูว่า Excavator อัปเดต manifest เองหรือเปล่า
- `.github/workflows/virustotal.yml` **เก็บไว้โดยตั้งใจ** จะเอากลับมาใช้ (ผู้ใช้ตัดสิน 2026-12-11) อย่าลบ ตอนนี้ไม่ทำอะไรเพราะ repo ไม่มี secret `VT_API_KEY` (ทุกขั้นข้ามเอง). ถ้าจะใช้: (1) ใส่ secret `VT_API_KEY` (2) เรียกจาก `fork-release.yml` หลัง publish ด้วย `uses: ./.github/workflows/virustotal.yml` + `tag` หรือรันเองทีละ tag (3) บรรทัด 96 หาไฟล์ที่ลงท้าย `win-Setup.exe` ไว้เป็นลิงก์ Deployments แต่ชื่อของเราคือ `…-win-x64-Setup.exe` → ตกไปใช้ไฟล์แรกแทน (4) ใส่ประโยคเรื่องผลตรวจ VirusTotal กลับในกล่องคำเตือนของ README (เอาออก 2026-12-11 เพราะยังไม่จริง)
- test ของ hypertask `a_program_without_its_own_icon_gets_the_generic_one` สุ่มพังตอนรันรวม (รันเดี่ยวผ่าน)
- [[Check to update]]: ยังไม่ได้กด Check for updates / ดาวน์โหลดจริงในแอป (ลองได้หลัง v1.2.0 เผยแพร่ ด้วยรุ่นที่เก่ากว่า)
- ~~การคัดลอกค่าตั้งจาก `%APPDATA%\rustyfiles`~~ ลองแล้ว 2026-12-11: ติดตั้ง v1.2.0 คู่กับ rustyfiles v1.1.6 ได้ `settings.toml`, `tags.json`, `layouts.json` มาครบ โฟลเดอร์เก่าไม่ถูกแตะ; log ไม่มี error ใหม่ (`window not found` / `0x80070578` มีใน rustyfiles เดิมอยู่แล้ว)
- [[Menu timings]]: ยังไม่ได้คลิกขวาจริง (ไฟล์/พื้นที่ว่าง, เปิด/ปิด Prepare the menu ahead)
- แอป macOS ยังไม่ได้ build หลังแก้ลิงก์ (ต้องใช้ Mac)
- [[Risk audit 2026-12]]: ยังไม่ได้ลองในหน้าต่างจริง, ยังไม่ได้ build ARM64 บนเครื่องนี้, ยังไม่ได้รายงาน bug `markdown` 1.0.0 `to_mdast` ให้ upstream
- test `rf-win` `dock::icons` สองตัว (ไอคอน explorer.exe / Recycle Bin) สุ่มพังตอนรันรวม (รันเดี่ยวผ่าน) ไม่เกี่ยวกับการแก้
- test ของ upstream ที่ไม่ผ่านบนเครื่องนี้: `transfer_view::speeds_are_in_the_apps_own_sizes` สุ่มพัง (รันเดี่ยวผ่าน); `rustdecoder` (ffmpeg) — test PDF ผ่านแล้วบน `develop` (6/0) หลัง merge `fix/pdf-render-width`
- `badges` (orphan branch บน `origin`) ต้องเก็บไว้: README ใช้ `downloads.json` จากมัน
- ถ้า build ฟ้อง `rustyfiles-shellguard` ไม่มี bin: cache ชื่อเดิมค้างใน `target` (เช่นจาก worktree ของ upstream) → `cargo clean -p rf-shellguard`
- ~~โปรเซส test `rf_win` ค้าง~~ หายแล้ว

## ผล test ก่อน release 1.2.0 (2026-12-10, `cargo test --workspace --locked`)
- ผ่านทั้งหมด ยกเว้น `rustdecoder` dnx/gpu_mpeg2/mxf/prores (ffmpeg บนเครื่องนี้ ตกมาตั้งแต่ก่อน)

## ผล test หลัง merge upstream `0a638aa6` (2026-12-10, `--features rf-app/no-app-updates`)
- rf-app 1562/0 (หลังงานต่อมา 1568/0), rf-core 542/0, rf-win 2659/2 (pdf สองตัว แก้ใน #1819)
