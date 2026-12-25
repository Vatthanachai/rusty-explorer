---
tags: [rustyfiles, release]
status: draft
updated: 2026-12-25
---
# รุ่นถัดไป — ร่างข้อความ release

เลขรุ่นยังไม่ได้เลือก: ตอนออกรุ่นให้เปลี่ยนชื่อไฟล์นี้เป็น `vX.Y.Z notes` และแทน `vX.Y.Z` ด้านล่าง ใส่ข้อความแบบเดียวกับ [[v1.2.2 notes]]: รอ workflow Release สร้าง release ก่อน แล้ว `gh release edit vX.Y.Z -R Vatthanachai/rusty-explorer --notes-file <ไฟล์ที่มีส่วนด้านล่าง>`

เป็นรุ่นแรกที่มีไฟล์ Linux: job `linux` ใน `fork-release.yml` ยังไม่เคยรันจริง (รันเมื่อ push tag เท่านั้น) ถ้าอยากลองก่อนให้ออก `vX.Y.Z-beta.1` ซึ่งเป็น prerelease

---

**Rusty Explorer runs on Linux.** This is the first release with a Linux app. It is an early version, tried on Ubuntu 24.04 with GNOME (Wayland and X11) and KDE Plasma 5.27 (both on Wayland and X11), in a virtual machine: a real PC, its sound card and the aarch64 files have not been tried yet.

### New: Linux (x86_64 and aarch64)
- Make the **.AppImage** executable (`chmod +x`) and run it, or unpack the **.tar.gz** and run `rusty-explorer`. It needs glibc 2.39 or later, as on Ubuntu 24.04.
- Browse, search, copy, move, rename and delete to the trash, with tabs, panes, tags and the preview pane. Files can be copied, cut and dragged to and from other programs.
- Space opens **DirectLook**, Ctrl+Shift+` a terminal in the folder. Shortcuts work on layouts without Latin letters too, such as Thai.
- **Thumbnails** of pictures and camera files, and, through the desktop's own thumbnailer programs, of fonts and videos (a video needs a program such as `ffmpegthumbnailer`). **PDFs** show in the preview pane, in DirectLook and as thumbnails with Poppler installed (`poppler-utils`). Those programs run confined: they can read the system and the one file, and reach no network. This needs Linux 6.2 or later; on an older kernel these files keep their symbol.
- FTP folders, archives, Git, disk usage, duplicate files and Convert (videos too, with `ffmpeg` installed).
- **Windows shares (SMB)**: type `smb://server` or open Network. It asks for the name and password itself. This uses the desktop's gvfs (`gio`).
- **Folder icons** set in GNOME Files or Dolphin are shown, can be set in Properties > Customize, and follow a folder that is renamed or moved.
- **HyperSearch from any program**: on KDE its shortcut works everywhere. On other desktops add a shortcut of your own that runs `rusty-explorer --quick-search`.
- Turning pictures, the sound of videos and music in the preview, and descriptions of files (the same ones Dolphin shows).
- Home lists the desktop's **recent files**, and the app wears the desktop's **accent color**, light or dark.
- The AppImage **updates itself** from Settings > About: the download is checked against this project's signature before it takes the old file's place.
- **Not there yet:** the Dock and the desktop shell, and converting from HEIC. A copy from the .tar.gz is told of a new version but does not update itself. SMB has been tried with Samba only, and Ferry only between two Linux copies. Folders on another computer have no icon of their own.

### Fixed
- **Files dragged from another program and dropped after a key press** arrive. Until now they were silently not taken when the last thing used in Rusty Explorer's window was the keyboard.
- **Ferry tells the sender that its files were declined.** It used to say that the connection was lost.
- The preview pane shows a renamed file's new name at once.
- A folder size that is no longer wanted is not measured first.

Windows: run the Setup.exe for your architecture (x64 or ARM64), or unzip the Portable.zip anywhere. Mac (macOS 26 or later): open the .dmg and drag the app to Applications. The installers are unsigned (Windows SmartScreen may warn; on a Mac, right-click the app the first time and choose Open), and in-app automatic updates are off: use Check for updates.

**Full Changelog**: https://github.com/Vatthanachai/rusty-explorer/compare/v1.2.5...vX.Y.Z
