---
tags: [rustyfiles, reference, tooling]
updated: 2026-12-10
---
# Build environment

- Rust: `rustup default stable` ติดตั้งเมื่อ 2026-12-10 (rustc 1.100.1) เดิมไม่มี toolchain
- `cargo` ไม่อยู่ใน PATH ของ Git Bash → ใช้ PowerShell กับ `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"`
- release build เต็ม ~8–28 นาที, ไฟล์ `target\release\rustyfiles.exe` ~60 MB
- build dir ของ test อยู่ใต้ `target\debug\build\<crate>\<hash>\out\` (ไม่ใช่ `target\debug\deps`)
- ไม่มี debugger (cdb/procdump) ในเครื่อง

## git flow
- `git-flow-next` 2.0.0, feature → `develop`, release/hotfix → `main`
- `git flow feature finish <name> --no-ff --no-push` **ยังลบ branch บน remote ด้วย** ถ้าต้องการเก็บใช้ `--keepremote`
- upstream: `git fetch https://github.com/gelenmedya/rustyfiles main` (ไม่มี remote ชื่อ upstream)

ดู [[Contribution rules]]
