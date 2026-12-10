---
tags: [rustyfiles, plan, done, updates, security]
branch: feature/check-to-update
status: merged-to-develop
updated: 2026-12-10
---
# Check to update

✅ ปิด feature ด้วย `git flow feature finish --keepremote --no-push` เข้า `develop` แล้ว (fast-forward ไม่มี merge commit) — push `develop` แล้ว (`8844a249..0cb58267`), branch บน fork ยังอยู่ที่ `0cb58267`

| commit | เรื่อง |
|---|---|
| `f8a9f0ea` | About เช็กรุ่นใหม่จาก release ของ repo เรา |
| `06c9a152` | ซ่อน section Community (`SHOW_COMMUNITY = false`) |
| `54120b36` | ซ่อนปุ่ม "Buy a coffee" และแถบขอกาแฟ (`installer::SHOW_DONATE = false`) |
| `0cb58267` | ดาวน์โหลดตัวติดตั้งแล้วตรวจ SHA-256 |

## ทำไม
- `installer::REPO` ชี้ไปที่ `Vatthanachai/rusty-explorer` แล้ว (commit `1ba7cb93`)
- แต่ `.github/workflows/fork-release.yml` build ด้วย `--features rf-app/no-app-updates` → Velopack updater ปิด และ release มีแค่ `Setup.exe` + `.sha256` ต่อ arch ไม่มี feed → สำเนาที่ติดตั้งจาก release ของเราไม่เคยรู้ว่ามีรุ่นใหม่
- ผู้ใช้เลือก **ตรวจและแจ้งเตือน** ไม่ใช่ in-app update เต็ม

## การทำงาน (`crates/rf-app/src/release_check.rs`)
- `applies()` = `!APP_UPDATES_ENABLED && !is_packaged()` → การ์ดแสดงเฉพาะ build ของเรา
- `check()` GET `api.github.com/repos/Vatthanachai/rusty-explorer/releases?per_page=20` (ureq, 10 s, User-Agent `rustyfiles/<version>` เท่านั้น)
- `newest()` pure: ข้าม draft, pre-release เฉพาะเมื่อเปิด beta, หา `-win-<x64|arm64>-Setup.exe` และ `<ชื่อเดียวกัน>.sha256`, รับเฉพาะลิงก์ `https://github.com/`
- สวิตช์ `release_check_at_start` "Açılışta yeni sürümü denetle" ปิดโดยค่าเริ่มต้น (เช็ก 30 s หลังเปิด; ไม่ทำเมื่อมี `RUSTYFILES_CONFIG_DIR`)

### ตรวจ SHA-256
1. **Download and verify** → ดึง `.sha256` ก่อน (`parse_checksum` รับรูปแบบ `sha256sum`: `<hash>  name` / `<hash> *name` / hash เดี่ยว, ชื่อต้องตรงกับ installer) ไม่มีหรืออ่านไม่ได้ = ไม่ดาวน์โหลด
2. ดาวน์โหลดลง Downloads เป็น `<name>.part` พร้อม hash ไปด้วย (`copy_hashing`, จำกัด 1 GiB, timeout ต่อการอ่าน 30 s) การ์ดแสดง %
3. ตรง → rename เป็นชื่อจริง, State `Verified`; ไม่ตรง → ลบทิ้ง, `DownloadError::Mismatch`
4. **Run the installer** → hash ใหม่อีกรอบ ถ้าเปลี่ยน = ไม่รัน (`ChangedSince`); **Show in folder** เปิดแท็บ rustyfiles เลือกไฟล์

ข้อจำกัด: `.sha256` อยู่ใน release เดียวกัน → กันไฟล์เสีย/ถูกแก้ระหว่างทาง ไม่กัน release ถูกแทนทั้งชุด (ต้อง code signing; installer ยัง unsigned)

## Tests
- rf-app ทั้งชุดด้วย `--features rf-app/no-app-updates`: 1459 ผ่าน 0 ไม่ผ่าน
- release_check 15 tests รวม 2 live (`--ignored`): `the_real_releases_offer_a_setup`, `the_real_installer_downloads_and_verifies` (ดาวน์โหลด v1.1.6 จริง ตรวจผ่าน และไฟล์ที่แก้ 1 byte ไม่ผ่าน)

## เปิดดูในแอปจริง (2026-12-10)
- `cargo build --release -p rf-app --features rf-app/no-app-updates` แล้วเปิด `rustyfiles.exe --settings=about` ด้วย `RUSTYFILES_CONFIG_DIR` แยก (Windows 11, scale 150 %)
- About เรียง: wordmark → การ์ดเวอร์ชัน (Copy) → การ์ด release ("New versions are looked for in this repository's GitHub releases." + **Check for updates**) → สวิตช์ "Check for a new version at start" (Off) → GitHub (Star, Release notes) → Help and support → Open source; ไม่มีปุ่มกาแฟ ไม่มี Community ✅
- build ที่ไม่ใส่ `no-app-updates` ยังแสดงการ์ด Velopack เดิม (Updates come from GitHub / ดาวน์โหลดอัตโนมัติ / beta) ตามที่ออกแบบ

## ยังไม่ได้ทำ
- ยังไม่ได้กด **Check for updates** / Download and verify / Run the installer ในแอปจริง (ทดสอบแค่ผ่าน live test)
- ~~หัวข้อการ์ด release ซ้ำ~~ → `cab3ca44` ใช้ `t!("Güncellemeler")` (Updates)
- ข้อความตุรกีเขียนโดย agent: อ่านแล้วไวยากรณ์ดูถูก แต่ยังไม่มีเจ้าของภาษาตรวจ
- ไม่มีการแจ้งเตือนนอกหน้า About
