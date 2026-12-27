<p align="center">
  <a href="README.md">English</a> · <b>ไทย</b>
</p>

# Rusty Explorer

<img alt="หน้าต่าง Rusty Explorer แสดงโฟลเดอร์ที่มีไฟล์ 100,000 รายการ" src="docs/readme/cover.png" width="100%">

Rusty Explorer คือโปรแกรมจัดการไฟล์ที่เขียนด้วย Rust รองรับแท็บ มุมมองสองพาเนล การเปิดไฟล์บีบอัดเหมือนโฟลเดอร์ และการดูตัวอย่างด้วย <kbd>Space</kbd>
งานอ่านดิสก์ โหลดภาพตัวอย่าง และคัดลอกไฟล์ทำงานเบื้องหลัง เพื่อให้หน้าต่างยังตอบสนองระหว่างทำงานกับโฟลเดอร์ขนาดใหญ่หรือไดรฟ์เครือข่าย

Rusty Explorer เป็น fork ของ gelenmedya/rustyfiles ที่เปลี่ยนชื่อแล้ว สำหรับ build บน Windows 11 x64 ในเครื่อง
โปรแกรมชื่อ `rusty-explorer.exe` เก็บค่าตั้งไว้ที่ `%APPDATA%\rusty-explorer` และติดตั้งลง `%LOCALAPPDATA%\rusty-explorer` จึงไม่ใช้ที่ติดตั้งร่วมกับ rustyfiles ตอนเปิดครั้งแรกจะคัดลอกค่าตั้งของ rustyfiles มาครั้งเดียว หลังจากนั้นต่างฝ่ายต่างใช้ของตัวเอง
ส่วน Nearby (Ferry) ยังใช้โปรโตคอลของ rustyfiles จึงส่งไฟล์ไปมากับ rustyfiles บนเครื่องอื่นได้
สาขา `develop` มีตัวเลือก `no-app-updates` และตั้งค่าให้ลิงก์ GitHub กับแหล่งรายการ Add-ons ของแอป Windows ชี้มายัง [Vatthanachai/rusty-explorer](https://github.com/Vatthanachai/rusty-explorer)

[วิธี build บน Windows](#build-windows) · [Releases ของ fork](https://github.com/Vatthanachai/rusty-explorer/releases) · [แจ้งปัญหาหรือเสนอไอเดีย](https://github.com/Vatthanachai/rusty-explorer/issues)

[![รุ่นล่าสุด](https://img.shields.io/github/v/release/Vatthanachai/rusty-explorer)](https://github.com/Vatthanachai/rusty-explorer/releases) [![ยอดดาวน์โหลด](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2FVatthanachai%2Frusty-explorer%2Fbadges%2Fdownloads.json)](https://github.com/Vatthanachai/rusty-explorer/releases)

> [!IMPORTANT]
> **ดาวน์โหลด Rusty Explorer จาก [Releases](https://github.com/Vatthanachai/rusty-explorer/releases) ของ repo นี้เท่านั้น** ไฟล์ทุกไฟล์ใน release มีไฟล์ `.sha256` มาด้วย และ GitHub แสดงค่า SHA-256 ไว้ข้างแต่ละไฟล์ ให้เทียบกับไฟล์ที่ดาวน์โหลดมาก่อนเปิด ไม่มีใครจาก Rusty Explorer จะขอให้คุณวางคำสั่งลงใน PowerShell หรือช่อง Run เพื่อติดตั้งหรือแก้ปัญหา ความคิดเห็นหรือข้อความที่ขอแบบนั้นคือมัลแวร์

## คุณสมบัติ

- **เรียกดูไฟล์** จัดแท็บหรือแยกแท็บออกเป็นหน้าต่างใหม่ บันทึกและเปิดเซสชันเดิม ใช้มุมมองรายละเอียด ตาราง รายการ คอลัมน์ หรือสองพาเนล พร้อมแท็กสีและแถบแสดงตัวอย่าง
- **จัดการไฟล์** เปลี่ยนชื่อหลายไฟล์พร้อมกัน ย้อนกลับการคัดลอก ย้าย หรือส่งไฟล์เข้าถังรีไซเคิล คำนวณขนาดโฟลเดอร์ และสำรวจการใช้พื้นที่ดิสก์ด้วยแผนภาพสี่เหลี่ยม (treemap)
- **ไฟล์บีบอัด** เปิด ZIP, 7z, RAR, tar และ ISO เหมือนโฟลเดอร์ เพิ่ม ลบ และเปลี่ยนชื่อไฟล์ใน ZIP, 7z และ tar ได้
- **ค้นหา** ค้นหาไฟล์จากดัชนีชื่อไฟล์ หรือกด <kbd>Alt</kbd>+<kbd>Space</kbd> เพื่อค้นหาแอป ไฟล์ บุ๊กมาร์ก และหน้าการตั้งค่า Windows
- **ทำงานร่วมกับ Windows** ตั้งเป็นโปรแกรมจัดการไฟล์เริ่มต้นสำหรับ <kbd>Win</kbd>+<kbd>E</kbd> และเลือกใช้หน้าต่าง Open/Save ของ Rusty Explorer ในแอปอื่นได้ที่ Settings › Advanced
- **เครือข่ายและการจัดระเบียบ** เปิดโฟลเดอร์เครือข่ายและ FTP ใช้กฎจัดไฟล์ที่แสดงผลล่วงหน้าก่อนกดใช้ และดูสถานะ Git ในคอลัมน์ของโฟลเดอร์

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/projects-dark.png">
  <img alt="โฟลเดอร์ Projects ในมุมมองรายละเอียด พร้อมแท็บ แถบตำแหน่ง และโฟลเดอร์ที่ปักหมุด" src="docs/readme/projects-light.png" width="100%">
</picture>

### DirectLook

เลือกไฟล์แล้วกด <kbd>Space</kbd> เพื่อดูตัวอย่างภาพ วิดีโอ หรือเอกสารได้ทั้งจาก Rusty Explorer และ File Explorer
ไฟล์ `directlook.exe` อยู่ในชุด build สำหรับ Windows

### Ferry

ส่งไฟล์ระหว่างคอมพิวเตอร์ผ่านเครือข่ายท้องถิ่น ใช้ชั้นวางไฟล์ (Shelf) รวบรวมไฟล์ก่อนส่งได้

### ฟีเจอร์ทดลองบน Windows

HyperGlass, Dock และเดสก์ท็อปมีไว้ให้ทดลองใน Settings

## ประสิทธิภาพ

ในการทดสอบของโปรเจกต์ต้นทาง โฟลเดอร์ที่มีไฟล์ 100,000 รายการเปิดได้ใน 105 มิลลิวินาทีเมื่อแอปทำงานอยู่เบื้องหลัง และ 211 มิลลิวินาทีเมื่อเริ่มแอปใหม่
ตัวเลขเหล่านี้โปรเจกต์ต้นทางวัดไว้ก่อนเปลี่ยนชื่อ (rustyfiles 1.0.7 และ 1.1.5) กราฟใน README ภาษาอังกฤษใช้ชื่อและสีใหม่แล้ว แต่ตัวเลขยังเป็นของต้นทาง ทดสอบกับเครื่องของคุณได้ที่ Settings › Speed test และดูตารางเปรียบเทียบใน [README ภาษาอังกฤษ](README.md#how-fast)

## ติดตั้งบน Windows

บน Windows 11 ให้ดาวน์โหลด `Setup.exe` รุ่น x64 หรือ ARM64 ให้ตรงกับเครื่องจาก [Releases ของ fork](https://github.com/Vatthanachai/rusty-explorer/releases) แล้วเปิดไฟล์เพื่อติดตั้ง ตัวติดตั้งไม่มีลายเซ็นดิจิทัล Windows SmartScreen จึงอาจเตือนก่อนเปิด
แอปไม่ติดตั้งอัปเดตเอง แต่ Settings › About › **Check for updates** จะดู Releases ของ repo นี้ ดาวน์โหลด `Setup.exe` รุ่นใหม่ และตรวจกับค่า SHA-256 ที่ release เผยแพร่ไว้ก่อนให้คุณเปิด

**Update channel** ในหน้าเดียวกันใช้เลือกว่าจะรับรุ่นไหน: **Release** รับเฉพาะรุ่นจริง ส่วน **Beta** รับรุ่น beta ด้วย แล้วแต่ตัวไหนใหม่กว่า ถ้ายังไม่เลือก รุ่นจริงจะรับรุ่นจริง และรุ่น beta จะรับ beta การเลือก Release บนรุ่น beta ไม่ลดรุ่นให้ แต่จะรอจนมีรุ่นจริงที่ใหม่กว่า

### ย้ายมาจาก rustyfiles

Rusty Explorer 1.2.0 เป็นรุ่นแรกที่ใช้ชื่อใหม่ และติดตั้งแยกจาก rustyfiles ไม่ได้ทับของเดิม

- ตอนเปิดครั้งแรกจะคัดลอกค่าตั้ง แท็ก บุ๊กมาร์ก และเลย์เอาต์จาก `%APPDATA%\rustyfiles` มาให้ โฟลเดอร์เดิมยังอยู่ครบ ส่วนภาพตัวอย่างและขนาดโฟลเดอร์จะสร้างใหม่
- สิ่งที่ rustyfiles ลงทะเบียนไว้ใน Windows ไม่ได้ย้ายมาด้วย ถ้าเคยตั้งเป็นตัวจัดการไฟล์หลัก ใช้แทน shell ใช้กับหน้าต่าง Open/Save หรือให้เปิดพร้อม Windows ให้เปิดตัวเลือกนั้นอีกครั้งใน Settings ของ Rusty Explorer
- ถอน rustyfiles ได้ที่ Windows Settings › Apps เมื่อไม่ใช้แล้ว ตัวถอนของมันลบเฉพาะรายการที่มันลงทะเบียนเอง
- ตัวแปรแวดล้อมเปลี่ยนชื่อเป็น `RUSTY_EXPLORER_*` (เดิม `RUSTYFILES_*`)

### ไอคอนใหม่

ตั้งแต่ 1.2.2 ไอคอนเป็นตัว R สีเขียวบนแผ่นสีดำ แทนโฟลเดอร์สีเข้มกับสายฟ้าสีส้ม หน้า splash, About, การ์ด Speed test และแถบความคืบหน้าก็เปลี่ยนเป็นสีเขียวให้เข้ากัน
Windows เก็บไอคอนที่เคยแสดงไว้ในแคช หลังอัปเดตแล้วปุ่มที่ปักหมุดบน taskbar ไทล์ใน Start หรือ shortcut บนเดสก์ท็อปจึงอาจยังแสดงโฟลเดอร์แบบเดิม
ให้เลิกปักหมุดแล้วปักหมุดใหม่ หรือรัน `ie4uinit.exe -show` (ไม่ต้องใช้สิทธิ์ผู้ดูแลระบบ) แล้ว sign out และ sign in ใหม่

ต้นฉบับของไอคอนอยู่ที่ `crates/rf-app/assets/rusty-explorer.svg` และ `rusty-explorer-small.svg` สำหรับขนาด 16 ถึง 24 px (แผ่นเรียบและตัว R ใหญ่ขึ้น เพื่อให้อ่านออกบน taskbar)
เมื่อแก้ไฟล์ใดไฟล์หนึ่ง ให้รัน `python tools/make_icon.py` เพื่อสร้าง `.ico` และ `.png` ใหม่ และ `python tools/make_wordmark.py` สำหรับโลโก้คู่กับชื่อ

<a id="build-windows"></a>

## ติดตั้งบน macOS

ตั้งแต่ 1.2.5 ทุก release มีแอป Mac สำหรับ macOS 26 ขึ้นไป ไฟล์เดียวใช้ได้ทั้ง Apple silicon และ Intel ดาวน์โหลด `rusty-explorer-vX.Y.Z-mac-universal.dmg` แล้วลากแอปไปไว้ใน Applications หรือใช้ไฟล์ `.zip` ที่เป็นแอปตัวเดียวกัน แอปเซ็นแบบ ad-hoc และไม่ได้ notarize ครั้งแรก macOS จะไม่ยอมเปิด ให้คลิกขวาที่แอปแล้วเลือก **Open** หรืออนุญาตที่ System Settings › Privacy & Security › **Open Anyway** แอปไม่อัปเดตตัวเอง ปุ่ม **Check for updates** ใน Settings › About ดู Releases ของ repo นี้ตาม **Update channel** ที่เลือกไว้ แล้วเปิดหน้าของรุ่นใหม่ให้ดาวน์โหลดแบบเดียวกัน

## ติดตั้งบน Linux

ตั้งแต่ 1.3.0-beta.1 ทุก release มีแอป Linux สำหรับ x86_64 และ aarch64 ต้องใช้ glibc 2.39 ขึ้นไป (เท่ากับ Ubuntu 24.04) เป็นรุ่นแรก ๆ ที่ลองแล้วบน Ubuntu 24.04 กับ GNOME และ KDE Plasma

- **AppImage** `rusty-explorer-vX.Y.Z-linux-x86_64.AppImage`: ทำให้รันได้ด้วย `chmod +x` แล้วเปิด ปุ่ม **Check for updates** ใน Settings › About ดาวน์โหลดรุ่นใหม่ ตรวจลายเซ็น แล้วแทนที่ไฟล์เดิมให้
- **`.deb`** (ตั้งแต่ release ถัดจาก 1.3.0-beta.2) สำหรับ Ubuntu 24.04, Debian 13 ขึ้นไป: `sudo apt install ./rusty-explorer-vX.Y.Z-linux-x86_64.deb` จะติดตั้งแอปพร้อมสิ่งที่ต้องใช้และใส่ในเมนูแอปให้ แบบนี้บอกเมื่อมีรุ่นใหม่ แล้วติดตั้งรุ่นใหม่ด้วยวิธีเดียวกัน
- **`.tar.gz`**: แตกไฟล์แล้วรัน `rusty-explorer` แบบนี้บอกเมื่อมีรุ่นใหม่แต่ไม่อัปเดตตัวเอง ถ้าต้องการให้อยู่ในเมนูแอป ให้รันคำสั่งนี้ในโฟลเดอร์ที่แตกออกมา (และรันอีกครั้งถ้าย้ายโฟลเดอร์)

```sh
mkdir -p ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
cp rusty-explorer.png ~/.local/share/icons/hicolor/256x256/apps/
sed "s|^Exec=rusty-explorer|Exec=\"$PWD/rusty-explorer\"|" rusty-explorer.desktop > ~/.local/share/applications/rusty-explorer.desktop
```

บางความสามารถใช้โปรแกรมที่ติดตั้งในเครื่อง: PDF ใช้ `poppler-utils` แปลงวิดีโอใช้ `ffmpeg` ภาพย่อของวิดีโอใช้ `ffmpegthumbnailer` และโฟลเดอร์แชร์ของ Windows ใช้ gvfs (`gio`) นอก KDE โปรแกรมตั้งปุ่มลัดทั้งเครื่องเองไม่ได้ ถ้าต้องการเปิด HyperSearch ด้วยปุ่มลัด ให้เพิ่มในหน้าตั้งค่าแป้นพิมพ์ของ desktop ให้รัน `rusty-explorer --quick-search`

แผนและสถานะอยู่ใน [docs/linux-plan.th.md](docs/linux-plan.th.md)

## Build จากซอร์สบน Windows

หากต้องการ build เอง ให้ใช้ Windows 11 x64, [Rust](https://rustup.rs) 1.95 ขึ้นไป, Visual Studio Build Tools ที่ติดตั้ง **Desktop development with C++** และ Windows SDK

```powershell
git clone --branch develop https://github.com/Vatthanachai/rusty-explorer.git
cd rusty-explorer
cargo build --release --locked -p rf-app -p rf-dialog -p rf-shellguard -p rf-elevate --features rf-app/no-app-updates
.\target\release\rusty-explorer.exe
```

ตัวเลือก `no-app-updates` ตัดตัวอัปเดตของ Velopack ออก จึงไม่มีการดาวน์โหลดหรือติดตั้งอัปเดตเบื้องหลัง หน้า About ยังมีปุ่ม **Check for updates** ซึ่งถาม Releases ของ repo นี้เฉพาะตอนกด (หรือตอนเปิดแอป ถ้าเปิดตัวเลือกนั้นไว้)
หากต้องการย้ายชุดโปรแกรมไปยังโฟลเดอร์อื่น ให้คัดลอกไฟล์ต่อไปนี้จาก `target/release/` ไว้ด้วยกัน

- `rusty-explorer.exe`
- `directlook.exe`
- `rusty-explorer-shellguard.exe`
- `rusty-explorer-elevated.exe`
- `rusty_explorer_dialog.dll`

ไฟล์ที่ build ในเครื่องชุดนี้ไม่มีลายเซ็นดิจิทัล ดูรายละเอียดการเชื่อมต่อเครือข่ายของแอปได้ใน [นโยบายความเป็นส่วนตัว](PRIVACY.md)

## เผยแพร่ Release ของ fork

Push commit ที่มี workflow ขึ้น GitHub ก่อน จากนั้นสร้างและ push tag ที่ตรงกับเวอร์ชันใน `Cargo.toml` ตัวอย่างสำหรับเวอร์ชัน `1.2.0`

```powershell
git tag v1.2.0
git push origin v1.2.0
```

Workflow **Release** จะเผยแพร่ตัวติดตั้ง x64 และ ARM64 ที่ไม่มีลายเซ็น แอป Mac (Apple silicon และ Intel เป็น `.dmg` และ `.zip`) ที่เซ็นแบบ ad-hoc และแอป Linux (x86_64 และ aarch64 เป็น AppImage และ `.tar.gz`) พร้อมไฟล์ SHA-256 ลายเซ็น และ attestation ของแต่ละไฟล์บนหน้า Releases ของ fork
ถ้า tag ตรงกับเวอร์ชันทดลอง เช่น `v1.2.0-beta.1` ระบบจะเผยแพร่เป็น GitHub prerelease

## แจ้งปัญหาและร่วมพัฒนา

แจ้งปัญหาหรือเสนอการเปลี่ยนแปลงของ fork นี้ได้ที่ [Vatthanachai/rusty-explorer Issues](https://github.com/Vatthanachai/rusty-explorer/issues)
แนวทางการร่วมพัฒนาอยู่ใน [CONTRIBUTING.md](CONTRIBUTING.md) ส่วนชุมชนของโปรเจกต์ต้นทางอยู่ที่ [rustyfiles.com](https://rustyfiles.com) และ [Discord](https://discord.gg/K2banZ36zJ)

## เครดิตและสัญญาอนุญาต

ขอบคุณ gelenmedya และผู้ร่วมพัฒนา Rusty Explorer สำหรับโปรเจกต์ต้นทาง และทีม [GPUI](https://gpui.rs) กับ [gpui-kit](https://github.com/longbridge/gpui-kit) สำหรับส่วนติดต่อผู้ใช้บน Windows
Rusty Explorer ใช้สัญญาอนุญาต MIT ตามไฟล์ [LICENSE](LICENSE)
