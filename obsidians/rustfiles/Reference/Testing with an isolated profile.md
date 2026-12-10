---
tags: [rustyfiles, reference, testing]
updated: 2026-12-10
---
# Testing with an isolated profile

ห้ามทดสอบบน settings จริงของผู้ใช้

```powershell
$env:RUSTYFILES_CONFIG_DIR = "C:\temp\rf-test"   # โฟลเดอร์ว่าง
$env:RUSTYFILES_MULTI_INSTANCE = "1"            # หรือ RUSTYFILES_INSTANCE=<ชื่อ> ถ้าต้องการหลายหน้าต่างในโปรเซสเดียว
$env:RUSTYFILES_PREVIEW_TRACE = "1"             # ถ้าต้องการ preview-trace.log
cargo run -p rf-app --bin rustyfiles -- C:\some\folder
```

- `preview-trace.log` อยู่ใน `RUSTYFILES_CONFIG_DIR` — ใช้วัด [[Shared thumbnail cache]] (ดู [[Measuring the thumbnail cache]])
- picker: `rustyfiles --pick` — ใช้ตรวจ [[Picker bookmarks]]
- ห้าม kill `explorer.exe`, แก้ shell ใน registry หรือทำอะไรที่ต้องสิทธิ์ admin

## Tests
`cargo test -p rf-app -p rf-win -p rf-core`
- ใช้ `-j 4` ถ้าเครื่องหน่วยความจำน้อย (รอบเต็มเคยถูกหยุดเพราะ memory)
- ใช้ `--no-fail-fast` เพื่อให้ target ที่เหลือรันต่อหลัง crate แรกที่ไม่ผ่าน
- ที่ display scale ≠ 100 % rf-win มี test ไม่ผ่านบน `develop` ของ fork → [[rf-win test fixes]]
- โปรแกรม test ของ rf-win อยู่ที่ `target\debug\build\rf-win\<hash>\out\rf_win-<hash>.exe` (รันตรงได้, `--list`, filter ตามชื่อ)

CI: `cargo test --workspace`, release build `rf-app` + `rf-dialog`, ARM64 `--locked --target aarch64-pc-windows-msvc`
