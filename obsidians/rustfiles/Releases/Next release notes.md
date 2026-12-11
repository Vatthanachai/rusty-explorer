---
tags: [rustyfiles, release]
status: draft
updated: 2026-12-11
---
# รุ่นถัดไป — ร่างข้อความ release

ส่วน "Fixed" จาก [[Risk audit 2026-12]] (อยู่บน `develop` แล้ว ยังไม่อยู่ใน release ไหน) ใช้ตอนออกรุ่นถัดไปด้วย `gh release edit <tag> -R Vatthanachai/rusty-explorer --notes-file <ไฟล์>` เหมือน [[v1.2.0 notes]] และเติมงานอื่นที่เข้ามาก่อนออกรุ่น

---

### Fixed
- **Open in editor** no longer runs a `code.bat` or `code.cmd` that someone left in the opened folder.
- The admin helper is always installed into the real Program Files, whatever the `ProgramFiles` variables say.
- A crafted PSD file, a crafted video, a Word file with unusual field text, or a Markdown file the parser chokes on no longer closes the app. Documents and text are now converted in a separate helper process, as tables already were.
- Clicking a bookmark to a network share that is offline no longer freezes the window.
- In DirectLook, a very large font, notebook (`.ipynb`) or SVG no longer holds up every window. Fonts and notebooks over 256 MB say the file is too large; SVGs over 2 MB open at the window's own size first.
