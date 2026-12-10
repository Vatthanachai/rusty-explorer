---
tags: [rustyfiles, reference]
source: AGENTS.md
updated: 2026-12-10
---
# Contribution rules

สรุปจาก `AGENTS.md` (ต้นฉบับเข้มกว่า)

- ทำงานจาก `develop` ล่าสุดของ `Vatthanachai/rusty-explorer`; ตรวจ issue/PR ว่ายังเปิดอยู่
- หาสาเหตุก่อนแก้ และเขียนสาเหตุใน PR
- PR เดียว = การเปลี่ยนแปลงเดียว; **ห้าม `cargo fmt`**
- ไม่มี dependency ใหม่โดยไม่ถามก่อน; setting ใหม่ปิดโดยค่าเริ่มต้นและมีสวิตช์ใน Settings
- ไม่มีอะไรรอบน interface thread
- ข้อความ UI เป็นภาษาตุรกีใน `t!("...")` + อังกฤษใน `i18n_en.rs`; ห้ามแก้ `locales/*.json`
- commit title ภาษาอังกฤษธรรมดา < 72 ตัวอักษร บอกสิ่งที่ผู้ใช้เห็น (merge ไม่ squash)
- บอกสิ่งที่ไม่ได้ทดสอบใน PR

ดู [[Testing with an isolated profile]]
