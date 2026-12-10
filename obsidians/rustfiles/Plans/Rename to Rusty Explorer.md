---
tags: [rustyfiles, plan, rename]
branch: feature/rename-rusty-explorer
status: done
updated: 2026-12-10
---
# Rename to Rusty Explorer

ผู้ใช้เลือก **Full rename** (2026-12-10): เปลี่ยนชื่อโปรแกรมจาก rustyfiles เป็น **Rusty Explorer** ทั้งชื่อที่คนเห็นและชื่อที่ระบบใช้ ยอมรับว่าสำเนาที่ติดตั้งไว้จะไม่ได้ค่าตั้งเดิม และการ merge จาก upstream จะ conflict มากขึ้น

## ชื่อใหม่
| อะไร | เดิม | ใหม่ |
|---|---|---|
| ชื่อที่แสดง | rustyfiles | Rusty Explorer (`i18n::NAME`) |
| โปรแกรม | `rustyfiles.exe` | `rusty-explorer.exe` |
| ตัวช่วย | `rustyfiles-shellguard/-elevated/-launcher.exe` | `rusty-explorer-…exe` |
| DLL Open/Save | `rustyfiles_dialog.dll` | `rusty_explorer_dialog.dll` (crate lib `rusty_explorer_dialog`) |
| ตัวแปรแวดล้อม | `RUSTYFILES_*` | `RUSTY_EXPLORER_*` |
| ค่าตั้ง / ข้อมูล | `%APPDATA%\rustyfiles`, `%LOCALAPPDATA%\rustyfiles` | `…\rusty-explorer` |
| log | `rustyfiles.log` | `rusty-explorer.log` |
| Velopack | `-u rustyfiles`, `velopack.rustyfiles` | `-u rusty-explorer`, `velopack.rusty-explorer`, `--packTitle "Rusty Explorer"` |
| ทางลัด Start | `rustyfiles.lnk` | `Rusty Explorer.lnk` (Velopack ตั้งชื่อตาม packTitle) |
| pipe / mutex / registry / task | `rustyfiles-…` | `rusty-explorer-…` |

## ทำอย่างไร
- ข้อความ UI ทั้ง 50 ภาษา: **ไม่แก้ key และไม่แก้ locales** เพราะ id ของคำแปลคือ hash (FNV-1a) ของ key ภาษาตุรกี — แทนที่ตอนแสดงผลใน `i18n::renamed()` (เรียกจาก `t`, `tx`, `t_tip`, `td`, `english_of`) ไม่แตะลิงก์/ชื่อไฟล์/`rustyfiles.com`/`.org`, ใส่ `'s` ให้ possessive อังกฤษ
- ชื่อในโค้ด: สคริปต์แก้เฉพาะใน string literal (ไม่แตะ comment ร้อยแก้ว, ชื่อ symbol ของ Rust, key ของ `t!`)
- wordmark ใหม่: `tools/make_wordmark.py` ("Rusty " สีหมึก + "Explorer" สีส้ม) กว้าง 4935 (เดิม 3568)

## ที่ตั้งใจไม่เปลี่ยน
- โปรโตคอล Nearby/Ferry (`_rustyfiles._udp.local.`, ALPN `rustyfiles-nearby/1`, ชื่อใบรับรอง) — ต้องคุยกับแอป macOS และ rustyfiles ของคนอื่นได้
- key `"rustyfiles"` ในไฟล์ที่ HyperDownload (add-on ของ gelenmedya) อ่าน
- `<!-- rustyfiles: important -->` ใน release notes, `X-RUSTYFILES-FEED`
- ลิงก์ upstream, Store identity (`scripts/msix-pack.ps1`), workflow ของ upstream (release/sign-test/moderate/virustotal), `.signpath`, `packaging/msix`
- แอป macOS (`macos/`, `crates/rf-mac`) — build ได้บน Mac เท่านั้น
- `crates/rf-app/locales/*.json`, `i18n_en.rs`, `scripts/i18n_audit.py`

## Test (2026-12-10, `--features rf-app/no-app-updates`, ข้าม `statepipe`)
- rf-app 1509/0, rf-core 514/0, rf-win 2617/3 (3 ตัวเดิมเรื่อง scale 150 % แก้ใน PR #1819/#1820)
- test ที่ต้องแก้เพราะชื่อ: wordmark aspect, command palette ("tyf"), 3 test english-pair + i18n identity (ข้อความแสดงชื่อใหม่), ตัวพิมพ์ใหญ่ `RUSTYFILES.EXE`/`-SHELLGUARD.EXE`, `default_fm` heal (เคยผ่านเพราะ path ของ checkout มีคำว่า rustyfiles)
- `rustdecoder` (dnx/mpeg2/mxf/prores) ไม่ผ่าน: ffmpeg เปิดไฟล์ชั่วคราวที่ชื่อมี `ThreadId(2)` ไม่ได้ ไม่เกี่ยวกับการเปลี่ยนชื่อ (crate นั้นแก้แค่ description)

## ทำต่อ 2026-12-10 (รวมเข้า `develop`, push แล้ว)
- `91956ae7` เปิดครั้งแรก **คัดลอก** `%APPDATA%\rustyfiles` → `rusty-explorer` (ไม่ย้าย; เฉพาะเมื่อยังไม่มีโฟลเดอร์ใหม่; ไม่เอา log; ทำใน `settings::app_dir()` ครั้งเดียว, log นอก once เพราะ log file เรียก `app_dir()` เอง) ข้อมูล Ferry ถูกคัดลอกด้วย; `%LOCALAPPDATA%` ไม่คัดลอก (แคช)
- `ae7229ed` `i18n::renamed()` เปลี่ยน `'ta`/`'tan` → `'da`/`'dan` (Explorer ลงท้าย r ก้อง) สระ `'ı 'ın 'a 'lar` เหมือนเดิม
- `e1ab0585` splash.gif/.webp ใหม่: ชื่อสองบรรทัด "Rusty / Explorer" (บรรทัดเดียวล้นขอบ) เรนเดอร์ด้วย three + `@fontsource/bricolage-grotesque` จาก npm ในโฟลเดอร์ชั่วคราว
- merge upstream `0a638aa6`: ชื่อ IPC ใหม่ของ upstream (`glass/reveal.rs`, pipe test ใน `statepipe.rs`) เปลี่ยนเป็น `rusty-explorer`

## ยังไม่ได้ทำ
- ภาพใน `docs/readme/*.png`: `speed.png` เป็นผลวัด "rustyfiles 0.8.6" จริง (ไม่ควรแก้ชื่อ), `shell.png` ต้องใช้โหมดแทน Explorer และเป็นหน้าจอของผู้พัฒนาเดิม → ต้องถ่ายเอง
