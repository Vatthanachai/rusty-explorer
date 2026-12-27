<p align="center">
  <b>English</b> ·
  <a href="README.th.md">ไทย</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.pt-BR.md">Português (Brasil)</a> ·
  <a href="README.ru.md">Русский</a> ·
  <a href="README.tr.md">Türkçe</a>
</p>

The English and Thai pages document this fork. The other translations describe the upstream project.

<img alt="Rusty Explorer: a file manager for Windows that never freezes. Written in Rust. Drawn as a Rusty Explorer window on a folder of 100,000 files, opened in 105 ms" src="docs/readme/cover.png" width="100%">

<p align="center">
  <b>A file manager that never waits on the disk.</b><br>
  Tabs, dual panes, archives that open like folders and a preview on <kbd>Space</kbd>.<br>
  Written from scratch in Rust, for Windows.
</p>

<table align="center">
  <tr>
    <td align="center" width="25%"><h3>0.1 s</h3>to open a folder of 100,000 files<br><sub>File Explorer: 1.15 s</sub></td>
    <td align="center" width="25%"><h3>17×</h3>faster copying of 10,000 small files<br><sub>1.0 s, File Explorer: 17 s</sub></td>
    <td align="center" width="25%"><h3>0.02 s</h3>to send 20,000 files to the Recycle Bin<br><sub>Windows' own engine: 2.3 s</sub></td>
    <td align="center" width="25%"><h3>10×</h3>faster RAR than the official UnRAR<br><sub>our own engine, rarchive</sub></td>
  </tr>
</table>

<p align="center">
  <a href="#install">Build for Windows</a> ·
  <a href="https://github.com/Vatthanachai/rusty-explorer/releases">Releases</a> ·
  <a href="https://github.com/Vatthanachai/rusty-explorer/issues">Issues</a> ·
  <a href="LICENSE">MIT license</a>
</p>

<p align="center">
  <a href="https://github.com/Vatthanachai/rusty-explorer/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/Vatthanachai/rusty-explorer"></a>
  <a href="https://github.com/Vatthanachai/rusty-explorer/releases"><img alt="Downloads" src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FVatthanachai%2Frusty-explorer%2Fbadges%2Fdownloads.json"></a>
</p>

> [!IMPORTANT]
> **Get Rusty Explorer only from this repository's [Releases](https://github.com/Vatthanachai/rusty-explorer/releases).** Every file of a release comes with a `.sha256` file, and GitHub shows each file's SHA-256 beside it: compare it with your download before you run it. The `.sha256` is also signed with the project's key, and from 1.2.4 on each Setup.exe and Portable.zip (from 1.2.5 also the Mac .dmg and .zip) has a build provenance attestation that names the release workflow which built it: [SECURITY.md](SECURITY.md#checking-a-download) shows how to check both. Nobody from Rusty Explorer will ask you to paste a command into PowerShell or the Run box to install or fix it: a comment or message that does is malware.

Rusty Explorer is a fork of gelenmedya/rustyfiles, renamed, that documents a local Windows 11 x64
build. The program is `rusty-explorer.exe`, its settings are in `%APPDATA%\rusty-explorer` and it is installed to
`%LOCALAPPDATA%\rusty-explorer`, so it does not share an install with a copy of rustyfiles; on its first start it copies rustyfiles'
settings once, and after that each keeps its own. The `develop` branch includes
the `no-app-updates` build option and points the Windows app's repository links and add-ons manifest to
[Vatthanachai/rusty-explorer](https://github.com/Vatthanachai/rusty-explorer). Nearby (Ferry) still speaks rustyfiles' protocol, so it
sends files to and from rustyfiles on other devices.

<table>
  <tr>
    <td width="33%" valign="top">
      <b>Never waits on the disk</b><br>
      Listing, icons, thumbnails, the context menu and every copy run off the window's thread.
      A slow network share or a folder of 100,000 files can't freeze it.
    </td>
    <td width="33%" valign="top">
      <b>Explorer's work, done faster</b><br>
      Tabs, dual panes, archives as folders, a name index for instant search, bulk rename, undo,
      and its own copy engine: 17 times faster than File Explorer on small files.
    </td>
    <td width="33%" valign="top">
      <b>Free and yours</b><br>
      No account or ads. The source is available under the MIT license.
    </td>
  </tr>
</table>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/projects-dark.png">
  <img alt="Rusty Explorer showing a Projects folder in details view, with tabs, a breadcrumb bar and pinned folders in the sidebar" src="docs/readme/projects-light.png" width="100%">
</picture>

<sub>Windows 11, with the Solid backdrop (Settings › Appearance). The default is Mica, as in Explorer.</sub>

## How fast

These measurements are from the upstream project, taken before the rename with rustyfiles 1.0.7 and 1.1.5; the charts carry the new name
and colours (`tools/readme-cards/make_cards.py` draws them) but the numbers are the upstream ones. Run Settings › Speed test to measure your own build.

<img alt="Opening folders: Rusty Explorer against File Explorer, Files, Arke and Sigma" src="docs/readme/compare-speed.png" width="100%">

A folder of 100,000 files opens in 101 ms while Rusty Explorer runs in the background (Settings › Advanced), and in 237 ms from a
cold start of the app; File Explorer takes 1.15 s. Rusty Explorer was the fastest of every file manager we measured, Arke included,
on every folder, both from a cold start and while running in the background. The numbers come from the speed test built into
the app, Settings › Speed test, so you can check them on your own PC.

<details>
<summary><b>Every measurement, and how it was taken</b></summary>

#### Opening a folder

Time from starting the app to the folder's list standing still, in a new window. Median of three runs after a warm-up; the folder
and the programs are already in Windows' file cache for every app. "In the background": the app's process was already running, as
Rusty Explorer, Arke and Files keep it by default (Rusty Explorer: Settings › Advanced › Keep running in the background when the window is closed). "From scratch":
no process of the app was running.

| Folder | Rusty Explorer, in the background | Rusty Explorer, from scratch | File Explorer | [Files](https://files.community) (in the background) | [Arke](https://github.com/Koimsurai/Arke), in the background | Arke, from scratch | [Explorer++](https://explorerplusplus.com) | [Double Commander](https://doublecmd.sourceforge.io) |
|---|--:|--:|--:|--:|--:|--:|--:|--:|
| Empty folder | **52 ms** | 180 ms | 972 ms | 700 ms | 74 ms | 291 ms | 494 ms | 544 ms |
| 1,000 files | **52 ms** | 195 ms | 1,147 ms | 1,489 ms | 78 ms | 300 ms | 824 ms | 590 ms |
| 10,000 files | **55 ms** | 216 ms | 1,088 ms | 1,707 ms | 84 ms | 313 ms | 1,986 ms | 589 ms |
| 100,000 files | **101 ms** | 237 ms | 1,148 ms | 3,962 ms | 111 ms | 362 ms | 14,913 ms | 1,395 ms |
| 2,000 pictures | **49 ms** | 191 ms | 1,152 ms | 1,401 ms | 51 ms | 302 ms | 839 ms | 548 ms |
| Memory with 100,000 files listed | 52 MB | 63 MB | 87 MB | 278 MB | 73 MB | 66 MB | 226 MB | 140 MB |

[Sigma File Manager](https://github.com/aleksey-hoffman/sigma-file-manager) starts in 346 ms; it can't be told which folder to open,
so it has no row of its own. Measured on one machine (Ryzen 7 9800X3D, 32 GB, NVMe SSD, Windows 11): rustyfiles 1.1.5, Files 4.3 and
Arke 0.12 on 2026-12-08; File Explorer (except the empty folder), Explorer++ and Double Commander on 2026-12-02. Memory is the private working set of the window's
own process (Task Manager's figure); for apps with several processes it counts only that one.

#### A 100,000-file folder that keeps changing

The folder open, one file selected, then about 1,000 files renamed per second in the background
for 5 seconds:

| | |
|---|--:|
| Launch to a listed folder (100,001 files) | 315 ms |
| The list follows the changes | every ~750 ms |
| Re-reading the folder (background thread) | ~70 ms |
| Work on the UI thread per update | 7–8 ms |
| Selection and cursor | stay on the selected file |

Frame times while the same folder is scrolled down and back up for 7.7 s, the selection (and so the
preview pane) moving every half second, about 680 files a second renamed in the background, on a
200 Hz display:

| | median | p95 | p99 | worst |
|---|--:|--:|--:|--:|
| Frame cost on the UI thread | 2.1 ms | 4.6 ms | 7.9 ms | 16.8 ms |
| Time between frames | 3.3 ms | 5.3 ms | 9.9 ms | 17.3 ms |

2,182 frames in 7.7 s; one gap longer than a 60 Hz frame. Measure it yourself with
`RUSTY_EXPLORER_TRACE_LIVE=1` and `RUST_LOG=warn,rf_app=info`, and log frames with
`GPUI_FRAME_LOG=frames.tsv`.

#### New tab in an open window

| Folder | Time to a settled list |
|---|--:|
| 1,000 files | ~48 ms |
| 10,000 files | ~46 ms |
| 100,000 files | ~129 ms |

Each extra tab costs about 3 MB of memory (1 tab: ~32 MB, 25 tabs: ~103 MB).

#### Search by file name

Rusty Explorer keeps a name index of the local drives and answers searches from it. Searching every
subfolder of a user folder with 3.6 million files and folders for "rapor", timed until the results
on screen stopped changing:

| | Time |
|---|--:|
| Rusty Explorer 0.4 | **0.38 s** |
| File Explorer | 1.8 s (its fastest of 4 runs; the others took 11–32 s) |

The index stores each different name once: a drive with 4.8 million entries but 490 thousand
different names takes 61 MB. A folder watcher keeps it current while Rusty Explorer runs; between runs,
NTFS's change journal (read without administrator rights) says which folders changed, so a start
lists only those again: 0.2 s for C: here, where a walk takes 30 s. App data, caches,
`node_modules` and `.git` are left out; a search started inside one walks the disk:

| `*.dll` under `C:\Windows` (342,492 items, 116,851 folders, cache warm) | Time |
|---|--:|
| Rusty Explorer | **7.8 s** |
| `dir /s /b` | 53 s |
| PowerShell `Get-ChildItem -Recurse` | 105 s |

It searches on six background-priority threads, so the rest of the machine stays responsive, and
doesn't follow junctions, which is why it finds 454 fewer duplicates.

#### Preview with Space (DirectLook)

| File | Content ready, from the key press |
|---|--:|
| JPEG, 3840 × 2160 | 24–86 ms |
| Source code, syntax-highlighted | 23–44 ms |
| 7z archive (contents listed) | 19–31 ms |
| MP3 (tags, lyrics) | 27–32 ms |
| H.264 video, 1080p | first frame in 146–185 ms |

#### Archives

Reading RAR with [rarchive](https://github.com/Vatthanachai/rarchive), our own engine, against the
official UnRAR (decode and check every CRC, archives in the file cache):

| Archive | UnRAR | rarchive |
|---|--:|--:|
| 1.3 GB, 32 MB dictionary, 195 files | 2.79 s | **0.28 s** (10×) |
| 400 MB solid | 0.95 s | **0.21 s** (4.5×) |
| 400 MB, 520 files | 1.03 s | **0.063 s** (16×) |

#### Copying

<img alt="Copying: Rusty Explorer against File Explorer, robocopy, FastCopy and TeraCopy" src="docs/readme/copy-speed.png" width="100%">

From one NVMe SSD to another (C: to E:), each tool until it says it is done, median of three:

| | Rusty Explorer | File Explorer / Files (Windows' engine) | robocopy /MT:16 | FastCopy 5.12 | TeraCopy |
|---|--:|--:|--:|--:|--:|
| 10,000 small files (40 MB) | **1.0 s** | 17.0 s | **1.0 s** | 5.1 s | 5.3 s |
| 150 photos and clips (3.3 GB) | **0.70 s** | 1.32 s | 0.82 s | 0.98 s | 3.02 s |
| One 4.3 GB file | 1.53 s | 1.92 s | 1.66 s | **1.35 s** | 3.41 s |
| 10,000 small files to a DRAM-less SSD (exFAT) | 3.9 s | 44.9 s | **2.0 s** | 32.5 s | 17.4 s |

On a spinning disk (also in a USB enclosure) Rusty Explorer copies one file at a time, as File Explorer does.

#### Deleting and extracting

| | Rusty Explorer | Windows' engine (File Explorer) |
|---|--:|--:|
| 20,000 files (2.48 GB) to the Recycle Bin | **0.02 s** | 2.3 s |
| Extracting a ZIP of 10,000 files | **3.2 s** | 26.2 s |

The Recycle Bin race is [Arke's own](https://github.com/Koimsurai/Arke/blob/main/docs/benchmarks.md): 20 folders of 1,000 files,
timed from the Delete key until the folder is gone. Arke 0.12 took 22 ms on the same files (median of three; Rusty Explorer 19 ms).

The copy engine handles name conflicts itself
(replace, skip or keep both), pauses and resumes, can verify every copy byte by byte and can cap its
speed. The copy test script is `crates/rf-win/examples/copybench.rs`.

All numbers: one machine (Ryzen 7 9800X3D, 32 GB, NVMe SSD, Windows 11), November and December 2026.

</details>

## What it does

- **Browsing.** Tabs you can drag out into a window, saved sessions, dual pane, Details, grid, list
  and column views, grouping, a preview pane, colour tags, the Shelf, network shares and FTP.
- **Files.** Undo and redo, bulk rename, folder sizes on demand, disk usage with a treemap, the full
  Explorer context menu, drag and drop with every other app.
- **Archives.** ZIP, 7z, RAR, tar and ISO open like folders; ZIP, 7z and tar can be edited inside.
- **Search.** A name index of your drives, and quick search (<kbd>Alt</kbd>+<kbd>Space</kbd>) for
  apps, files, bookmarks and Windows' settings.
- **Windows.** Optionally the default file manager, including <kbd>Win</kbd>+<kbd>E</kbd> and other
  apps' Open and Save dialogs.
- **49 languages**, following the system's.

<details>
<summary><b>Every feature in detail</b></summary>

**Browsing.** Tabs you can drag to reorder or pull out into a new window. Save a window's tabs,
split panes included, as a named session and open it again later. A new tab opens Home or the folder
you are in (Settings › General). Dual pane. Details, grid, list and column views (the list can fill
column by column, as Explorer's does), compact items like Explorer's compact view, grouping, a
preview pane, search, colour tags, the Shelf, libraries, network shares and FTP. A Git status
column. Folder sizes on demand: click "Calculate size"; they are remembered across restarts and can
show size on disk. "Show disk usage" on a folder or drive lists what takes the space, biggest first,
next to a treemap you can click through. Virtual folders such as Libraries and Gallery open in
Rusty Explorer, and devices Windows lists under This PC (phones over USB or Phone Link) appear under
Devices on the Home page. Cloud folders Windows knows (OneDrive, Proton Drive, Dropbox, MEGA and
others) are in the sidebar.

**Files.** Undo and redo for renames, copies, moves, deleting to the Recycle Bin and folder
flattening. Bulk rename. Duplicate, copy or move to the other pane, and paste copied text or a
picture as a new file. Compare the two panes' folders (<kbd>Shift</kbd>+<kbd>F2</kbd>): what the other
folder lacks, has newer, older or of another size is marked, "Select what's different" selects what to
copy, and "Compare the panes' contents too" reads the files that still look the same. Times two seconds
apart count as the same (FAT keeps them to two seconds), but a FAT or exFAT drive can store local time:
files copied there before a daylight saving change can then show as an hour newer or older. The full Explorer context menu with Send to, drag and drop with Explorer, the
desktop, browsers and Outlook, and drop targets on tabs, pinned folders, folders and programs. Send
files to your other computers with [Ferry](#ferry), and download with [HyperDownload](#hyperdownload).

**Archives.** ZIP, 7z, RAR, the tar family and ISO open like folders, password-protected ZIP, 7z
and RAR included. Add, delete and rename inside ZIP, 7z and tar. Create ZIP, 7z and tar.zst on every
core. Reading is done by [rarchive](https://github.com/Vatthanachai/rarchive), our own pure-Rust
engine (also [on crates.io](https://crates.io/crates/rarchive)): it decodes a 1.3 GB WinRAR archive
ten times faster than UnRAR.

**Windows.** Optionally the default file manager: folders, <kbd>Win</kbd>+<kbd>E</kbd>, This PC
and the Recycle Bin open in Rusty Explorer. Optionally, other apps' Open, Save and Select folder dialogs
open in Rusty Explorer too (Settings › Advanced), and a pin button there keeps a start folder for each
app. Pictures and videos opened in Photos or another Store app come with their folder, so its
Previous and Next work. Explorer's `/select,` and `shell:` paths work. Mica, dark mode and the
system accent colour. When a game or a render saturates the GPU, drawing moves to the CPU and back
again without a flicker.

**Commands in the address bar.** As in Explorer: press <kbd>Ctrl</kbd>+<kbd>L</kbd>, type `cmd`,
`powershell`, `wt` or `code .` and press <kbd>Enter</kbd>. The text is first taken as a place (a
path, a drive, `%VAR%`, `shell:`); a folder or file of that name in the open folder always wins.
Only when there is no such place is the first word looked up as a program, the way the Run box does,
and started in the open folder. Nothing is started from a completion, and no administrator rights are
asked for. A switch under Settings › Files and folders › Behaviors turns it off.

**Organizing.** Rules for a folder: conditions on name, extension, kind, size and age, and one action
(move, move into a folder built from a template, rename, or the Recycle Bin). A run by hand shows
every step in a preview and moves nothing before Apply, and a run can be undone. Nothing is deleted
for good and nothing is overwritten. Rules that run by themselves are off by default.

**Search.** Quick search (<kbd>Alt</kbd>+<kbd>Space</kbd>) finds apps, files and folders, browser
bookmarks and Windows' settings pages. What you open often comes first, and what you chose for the
same letters before is the first row.

**Languages.** 49 of them, following the system's display language (or pick one in Settings ›
General). The interface is written in Turkish and English; the other languages started from the Files
community's wording and are machine-translated from there on. Right-to-left names and text read right
to left (thanks to @ialhabbal), and in Hebrew, Arabic and Persian the windows are laid out from the right. Corrections are welcome:
each language is one JSON file in `crates/rf-app/locales/`.

</details>

<img alt="Rusty Explorer showing a folder of Windows' wallpapers in grid view, one of them selected and shown in the preview pane on the right" src="docs/readme/grid.png" width="100%">

## DirectLook

Select a file and press <kbd>Space</kbd>: video and audio with their own player, images, text and
code, the contents of archives, and a details card for everything else. Arrow keys move through the
folder while it stays open. It runs as its own program, so a heavy video never weighs on the file
manager, and if you turn it on it works in Explorer and on the desktop too (Settings › DirectLook).

## Ferry

Send files and folders to Rusty Explorer on your other computers on the same network, the way AirDrop
does: right-click › **Send with Ferry**. Off until you turn it on in Settings › Ferry.

<img alt="Settings › Ferry with two nearby devices, a paired Windows PC with its measured speed and a Windows laptop with an estimated one; a Windows notification asks whether to accept files from the laptop, and the status bar shows a transfer at 61 percent" src="docs/readme/ferry.png" width="100%">

<sub>A drawing of Settings › Ferry with invented devices, in the app's own words and layout.</sub>

<details>
<summary><b>How Ferry works</b></summary>

- Encrypted end to end (QUIC with TLS 1.3), straight from device to device: no server, no account,
  nothing leaves your network.
- Pair your devices the way you pair Bluetooth: both show the same six-digit code. A paired device's
  files can arrive without asking; anything else is asked first, in a notification.
- You choose who can see your computer: no one, your paired devices (the default), or everyone for
  ten minutes. While Settings › Ferry is open everyone can see it, so a new device can find it.
- A transfer that breaks off goes on from where it stopped, and every file is checked before it takes
  its name. Received files are marked as downloaded, so SmartScreen asks before a program among them
  runs.
- Each device shows an estimated speed, and **Test speed** measures it both ways in a few seconds.
- The protocol is written down in [docs/nearby-protocol.md](docs/nearby-protocol.md).
  Windows Firewall may ask about Ferry: allow it for private networks.

</details>

## Experimental on Windows: HyperGlass, the Dock and the desktop

Off by default and early: built and tried on one PC with two monitors. Expect rough edges, and please
report what you find. Explorer keeps running underneath; nothing of Windows is removed or replaced on
disk.

<img alt="A desktop with the Rusty Explorer Dock at the bottom (three islands: Start and search, the pinned and running apps, the tray and the clock), the Dock's Start panel open on the left with pinned apps and recent files, HyperSearch in the middle with the apps found for adobe, and the control centre on the right with Wi-Fi, Bluetooth, Ethernet, the song playing, volume and brightness" src="docs/readme/shell.png" width="100%">

<sub>Start, HyperSearch and the control centre, put together from three screenshots of the same desktop (they don't open all at once).</sub>

<details>
<summary><b>What each part does</b></summary>

- **HyperGlass** (Settings › Appearance) is a fifth backdrop: the window's background is glass that
  bends and frosts what is behind it.
- **The Dock** (Settings › Dock, one switch) puts three glass islands at the bottom of each monitor
  in place of Windows' taskbar: a Start panel and search of its own, the running and pinned apps with
  window previews, the tray icons, a control centre and a notification panel. While it is on, a tap
  of the Windows key opens the Dock's Start and <kbd>Alt</kbd>+<kbd>Tab</kbd> opens its switcher.
  Switch the Dock off and Windows' own are back.
- **The desktop** drawn by Rusty Explorer comes with the Dock: your wallpaper and icons, with an option
  for rounded corners.
- **Brightness for every monitor.** Windows has a slider only for a laptop's own screen; the Dock's
  control centre has one for each monitor. External monitors are set over DDC/CI, which almost every
  desktop monitor of the last fifteen years speaks over DisplayPort, HDMI and DVI. If a monitor has
  no slider, check that DDC/CI is on in its own menu; some docks, KVM switches and adapters don't
  pass it through.

</details>

## Install

> **Only download Rusty Explorer from this repository's [Releases](https://github.com/Vatthanachai/rusty-explorer/releases).** rustyfiles.com and the rustyfiles packages on winget, Scoop and SourceForge are the original project's, not this fork's.

### Install on Windows

On Windows 11, download the x64 or ARM64 `Setup.exe` that matches your PC from the fork's [GitHub Releases](https://github.com/Vatthanachai/rusty-explorer/releases) and run it. The installers are unsigned, so
Windows SmartScreen may warn before it starts. Updates are not installed by themselves: Settings › About › **Check for updates** looks at
this repository's releases, downloads the new `Setup.exe` and checks it against the SHA-256 the release publishes before you run it.

**Update channel** on the same page chooses what it looks for: **Release** (releases only) or **Beta** (beta versions too, whichever is
newer). Until you choose, a release looks for releases and a beta for betas. Choosing Release on a beta does not go back to an older
version: the beta stays until a newer release is out.

### Install on macOS

From 1.2.5 each release has a Mac app for macOS 26 or later, one build for Apple silicon and Intel:
`rusty-explorer-vX.Y.Z-mac-universal.dmg` (open it and drag the app to Applications) or the same app as a `.zip`. It is ad-hoc
signed and not notarized, so macOS refuses it the first time: right-click it and choose **Open**, or allow it in System Settings ›
Privacy & Security › **Open Anyway**. It does not update itself:
Settings › About › **Check for updates** looks at this repository's releases, by the **Update channel** chosen there, and opens the
page of a newer one to download it the same way.

### Install on Linux

From 1.3.0-beta.1 each release has a Linux app for x86_64 and aarch64. It needs glibc 2.39 or later, as on Ubuntu 24.04. It is an
early version, tried on Ubuntu 24.04 with GNOME and KDE Plasma.

- **AppImage**, `rusty-explorer-vX.Y.Z-linux-x86_64.AppImage`: make it executable (`chmod +x`) and run it. Settings › About › **Check for
  updates** downloads the next version, checks its signature and puts it in the old file's place.
- **`.deb`** (from the release after 1.3.0-beta.2), for Ubuntu 24.04, Debian 13 and later: `sudo apt install ./rusty-explorer-vX.Y.Z-linux-x86_64.deb`
  puts it in the applications menu with what it needs. It tells you of a new version; install that one the same way.
- **`.tar.gz`**: unpack it and run `rusty-explorer`. It tells you of a new version but does not update itself. To have it in the
  applications menu, run this in the unpacked folder (and again if you move the folder):

```sh
mkdir -p ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
cp rusty-explorer.png ~/.local/share/icons/hicolor/256x256/apps/
sed "s|^Exec=rusty-explorer|Exec=\"$PWD/rusty-explorer\"|" rusty-explorer.desktop > ~/.local/share/applications/rusty-explorer.desktop
```

Some things use programs of the system when they are there: PDFs need `poppler-utils`, converting videos `ffmpeg`, thumbnails of videos
`ffmpegthumbnailer`, and Windows shares gvfs (`gio`). Outside KDE a program cannot have a shortcut for the whole desktop: for HyperSearch,
add one in the desktop's keyboard settings that runs `rusty-explorer --quick-search`.

#### Moving from rustyfiles

Rusty Explorer 1.2.0 is the first version under the new name, and it installs beside rustyfiles instead of over it.

- On its first start it copies your settings, tags, bookmarks and layouts from `%APPDATA%\rustyfiles`. The old folder is left as it was;
  thumbnails and folder sizes are built again.
- What rustyfiles registered in Windows does not move over: if you used it as the default file manager, the shell, the Open/Save
  dialogs or to start with Windows, turn those on again in Rusty Explorer's Settings.
- Uninstall rustyfiles from Windows Settings › Apps when you no longer need it. Its uninstaller removes only its own registrations.
- Environment variables are now named `RUSTY_EXPLORER_*` (they were `RUSTYFILES_*`).

#### The new icon

From 1.2.2 the icon is a green R on a black tile, in place of the dark folder with the orange bolt; the splash, About,
the speed test card and the progress bars are green to match. Windows keeps the icons it has shown in a cache, so after an update a
pinned taskbar button, a Start menu tile or a desktop shortcut can go on showing the old folder. Unpin the button and pin it again,
or run `ie4uinit.exe -show` (no administrator rights needed) and sign out and back in.

The icon is drawn in `crates/rf-app/assets/rusty-explorer.svg`, with `rusty-explorer-small.svg` for 16 to 24 px (a flat tile and a
larger R, so it stays readable in the taskbar). After changing either, `python tools/make_icon.py` makes the `.ico` and `.png` again
and `python tools/make_wordmark.py` the logo with the name.

### Build from source on Windows

Build on Windows 11 x64 with [Rust](https://rustup.rs) 1.95 or newer, Visual Studio Build Tools with the
**Desktop development with C++** workload, and the Windows SDK.

```powershell
git clone --branch develop https://github.com/Vatthanachai/rusty-explorer.git
cd rusty-explorer
cargo build --release --locked -p rf-app -p rf-dialog -p rf-shellguard -p rf-elevate --features rf-app/no-app-updates
.\target\release\rusty-explorer.exe
```

The `no-app-updates` feature leaves out Velopack's updater: nothing is downloaded or applied in the background. Settings › About
keeps **Check for updates**, which asks this repository's releases only when you press it (or at start, if you turn that on). To move the build to another folder, copy `rusty-explorer.exe`, `directlook.exe`, `rusty-explorer-shellguard.exe`,
`rusty-explorer-elevated.exe` and `rusty_explorer_dialog.dll` together from `target/release/`.

### Publish a release of this fork

Push the release commit containing the workflow, then push a tag that matches the workspace version in `Cargo.toml`.
For version `1.2.0`, run the following from the release commit.

```powershell
git tag v1.2.0
git push origin v1.2.0
```

The **Release** workflow runs workspace tests, builds unsigned x64 and ARM64 installers, an ad-hoc signed Mac app (Apple
silicon and Intel, as a .dmg and a .zip) and the Linux app (x86_64 and aarch64, as an AppImage, a .deb and a .tar.gz) and publishes them with SHA-256 checksums on the fork's Releases page. A matching tag with a prerelease suffix, such as `v1.2.0-beta.1`, publishes a GitHub
prerelease. CI also runs workspace tests and release builds on branch pushes, pull requests and manual runs.

<details>
<summary><b>Default file manager and Open/Save dialogs</b></summary>

**Folders and <kbd>Win</kbd>+<kbd>E</kbd> in Rusty Explorer:** turn on Settings › Advanced › Set as
default file manager. You can turn it off any time.

**Uninstall a copy installed with the upstream installer** from Windows Settings › Apps. The uninstaller restores
File Explorer and the Windows dialogs.

**Open/Save dialogs in other apps fail or crash** after Rusty Explorer's files were removed without an
uninstall (a virus scanner, a broken update)? Starting Rusty Explorer again fixes it. If it no longer
starts, this PowerShell command gives every app Windows' own dialog back:

```powershell
Remove-Item -Recurse "HKCU:\Software\Classes\CLSID\{DC1C5A9C-E88A-4dde-A5A1-60F82A20AEF7}", "HKCU:\Software\Classes\CLSID\{C0B4E2F3-BA21-4773-8DBA-335EC946EB8B}"
```

</details>

Report bugs and suggest changes for this fork in [Vatthanachai/rusty-explorer Issues](https://github.com/Vatthanachai/rusty-explorer/issues).
The original project's website and community are at [rustyfiles.com](https://rustyfiles.com) and on [Discord](https://discord.gg/K2banZ36zJ).

## Under the hood

<details>
<summary><b>Keyboard</b></summary>

| Keys | Action |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>T</kbd> / <kbd>Ctrl</kbd>+<kbd>W</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> | New tab, close tab, reopen closed tab |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> or <kbd>Alt</kbd>+<kbd>D</kbd> | Address bar |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Search (<kbd>Enter</kbd> searches subfolders too) |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>P</kbd> or <kbd>F1</kbd> | Command palette |
| <kbd>Ctrl</kbd>+<kbd>P</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>A</kbd> | Find a folder you visited, find a tab |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>1</kbd> … <kbd>5</kbd> | Details, grid, columns, cards, list |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd>, <kbd>F6</kbd> | Dual pane, switch pane |
| <kbd>Shift</kbd>+<kbd>F5</kbd> / <kbd>Shift</kbd>+<kbd>F6</kbd> | Copy, move to the other pane |
| <kbd>Shift</kbd>+<kbd>F2</kbd> | Compare the two panes |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>D</kbd> | Duplicate |
| <kbd>Alt</kbd>+<kbd>P</kbd>, <kbd>Ctrl</kbd>+<kbd>B</kbd> | Preview pane, sidebar |
| <kbd>Space</kbd> | DirectLook |
| <kbd>F2</kbd> | Rename (bulk rename with several items selected) |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> / <kbd>Ctrl</kbd>+<kbd>Y</kbd> | Undo, redo |
| <kbd>Ctrl</kbd>+<kbd>H</kbd> | Show hidden items |

Every shortcut can be changed in Settings › Actions: click a command, then press the new keys.

</details>

<details>
<summary><b>Project layout</b></summary>

| Crate | What it holds |
|---|---|
| `crates/rf-app` | The Windows interface, and its two programs: `rusty-explorer` and `directlook` (`src/look/`) |
| `crates/rf-win` | Windows and shell integration, the file operation engine |
| `crates/rf-core` | The shared model: locations, history, entries, formats |
| `crates/rf-archive` | Archive operations: browse, extract, create, edit |
| `crates/rf-nearby` | Ferry |
| `crates/rf-player` | DirectLook's video and audio player |
| `crates/rustdecoder` | Our own video engine, work in progress: MP4/MOV and MKV/WebM; H.264, HEVC, VP9 and AV1 decoded on the graphics card through D3D11 Video, bit-exact with ffmpeg / dav1d in its tests; ProRes and DNxHR on the CPU; audio and A/V sync ([design](docs/design/rustdecoder.md)) |

The Windows interface is built with [GPUI](https://gpui.rs), the framework behind the Zed editor. Its
Windows layer is a fork that adds the GPU/CPU switch:
[Vatthanachai/rust-gpui-pre-windows](https://github.com/Vatthanachai/rust-gpui-pre-windows).

</details>

<details>
<summary><b>Environment variables</b></summary>

| Variable | Effect |
|---|---|
| `RUSTY_EXPLORER_RENDERER` = `gpu`, `cpu` or `auto` | Force where the window is drawn |
| `RUSTY_EXPLORER_CONFIG_DIR` = folder | Keep settings in another folder (portable use) |
| `RUSTY_EXPLORER_MULTI_INSTANCE=1` | Allow several copies at once (tests) |
| `RUSTY_EXPLORER_FRAME_LOG=1` | Log frame times |
| `RUSTY_EXPLORER_LOOK_TRACE=1` | Log DirectLook's timings to stderr |
| `RUSTY_EXPLORER_MUTE=1` | DirectLook plays without sound (tests) |

Settings are stored in `%APPDATA%\rusty-explorer\settings.toml`, DirectLook's in `directlook.toml` next
to it.

</details>

<details>
<summary><b>How it is made</b></summary>

Rusty Explorer is written with AI coding tools, and that is no secret. One developer decides what gets
built and how it should behave, tries each change on a real PC (two monitors, everyday work) and
turns down what doesn't hold up. The AI writes much of the code; it doesn't decide what ships.

What keeps that honest:

- **Tests.** More than 4,000 automated tests run before every change is pushed.
- **Measurements.** The speed numbers come from a test built into the app (Settings › Speed test),
  so anyone can check them on their own machine.
- **Reports.** Bugs come from the people who use it. Each issue gets an answer, the fix is made in
  the open, and the person who reported it is asked to try it before it is closed.
- **The code.** All of it is here under the MIT license, to read and to judge.

Why Rust: a file manager has to stay fast with 100,000 files in a folder and must never lose anyone's
data. Rust gives speed without a garbage collector and rules out whole classes of crashes before they
ship. Rusty Explorer is a new app written from scratch, not a rewrite of Explorer; it runs next to
Explorer and changes nothing of Windows on disk.

</details>

## Status

This fork builds Windows x64 and ARM64 installers and, from 1.2.5, the Mac app (Apple silicon and Intel). From 1.3.0-beta.1 it
also builds the Linux app (x86_64 and aarch64), an early version tried on Ubuntu 24.04 with GNOME and KDE Plasma (Wayland and X11). The plan and its status are in [docs/linux-plan.th.md](docs/linux-plan.th.md).

## Where the upstream project is listed

- [AlternativeTo](https://alternativeto.net/software/rustyfiles/about/), as an alternative to File Explorer
- [Awesome GPUI](https://github.com/zed-industries/awesome-gpui#productivity), in the Productivity section
- [Awesome Rust](https://github.com/rust-unofficial/awesome-rust#file-manager), in the File manager section

## Thanks

Rusty Explorer stands on other people's work, and borrowed a lot of ideas along the way.

[Files](https://github.com/files-community/Files) showed what a modern file manager for Windows can
be. Its feature set was our checklist, its settings and layout shaped ours, and its approach to
replacing Explorer as the default file manager guided ours. Thank you to the Files community.

[GPUI](https://gpui.rs), the UI framework of the [Zed](https://github.com/zed-industries/zed) editor,
draws every pixel of Rusty Explorer on Windows on the GPU and makes a window this fast possible. Thank you
to the Zed team for building it and sharing it, and to [Longbridge](https://github.com/longbridge/gpui-kit)
for gpui-kit, the components we build on.

DirectLook follows the idea of macOS Quick Look, and [QuickLook](https://github.com/QL-Win/QuickLook)
by Paddy Xu, which brought it to Windows first. rarchive learned the RAR format from the UnRAR source
by Alexander Roshal.

Built with [windows-rs](https://github.com/microsoft/windows-rs), [Velopack](https://velopack.io)
(install and updates), [Lucide](https://lucide.dev) icons, [zip](https://github.com/zip-rs/zip2),
[sevenz-rust2](https://github.com/hasenbanck/sevenz-rust), [tar](https://github.com/alexcrichton/tar-rs),
[notify](https://github.com/notify-rs/notify) and many more crates. The icon's R and the pictures use
[Bricolage Grotesque](https://github.com/ateliertriay/bricolage) by Atelier Triay,
[Instrument Sans](https://fonts.google.com/specimen/Instrument+Sans) and
[Doto](https://fonts.google.com/specimen/Doto).

## Code signing and privacy

The local Windows build described here is unsigned.

The [privacy policy](PRIVACY.md) describes network connections the app can make and how to control them. Builds using
`no-app-updates` ask GitHub for this repository's releases only when you press Check for updates, or once at start if
"Check for a new version at start" is on (off by default).

## License

MIT, see [LICENSE](LICENSE). The GPUI fork keeps Zed's Apache-2.0 license in its own repository.
