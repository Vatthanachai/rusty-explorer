# แผนรองรับ Linux

ร่างวันที่ 18 ธันวาคม 2026 เจ้าของโปรเจกต์อนุมัติแนวทางแล้ววันเดียวกัน แต่ละขั้นแยกเป็น PR ของตัวเองบน `develop` ก่อนเริ่มแต่ละขั้นให้อ่านโค้ดใน `develop` ล่าสุดอีกครั้ง เพราะตัวเลขด้านล่างวัดจากโค้ดวันนั้น

## สถานะและงานคงเหลือ

| ขั้น | งาน | สถานะ |
|---|---|---|
| 1 | job Linux ใน CI สำหรับ crate ที่ใช้ร่วมกัน | เสร็จ (18 ธันวาคม 2026) |
| 2 | ให้ `rf-app` compile บน Linux (`rf-linux` ในชื่อ `rf_win`) | กำลังทำ: `rf-player` build บน Linux แล้ว มี crate `rf-linux` แล้ว ปิดส่วนของ Windows ล้วนบน Linux ไปแล้วหกชุด และ `rf-linux` อ่านโฟลเดอร์ได้แล้ว (error ของ `rf-app` เหลือ 315 จุด) |
| 3 | `rf-linux` รุ่นแรกที่ใช้เป็น file manager ได้ | ยังไม่เริ่ม |
| 4 | เปิดแอปบน CI แล้วถ่ายภาพหน้าจอ | ยังไม่เริ่ม |
| 5 | ไฟล์ Linux ใน workflow Release | ยังไม่เริ่ม |
| 6 | ความสามารถที่เหลือ | ยังไม่เริ่ม |

## สิ่งที่เจ้าของโปรเจกต์ตัดสินแล้ว (18 ธันวาคม 2026)

- **ทาง** ใช้ `rf-app` (GPUI) ตัวเดียวกับ Windows ไม่ทำแอป GTK แยกแบบที่ Mac ทำ (แอป Mac ต้องเขียน Swift ราว 24 000 บรรทัด ถ้าทำแยกอีกตัวจะมี UI 3 ชุดที่ต้องดูแล)
- **ชั้น platform (เลือกแบบ B)** บน Linux crate ใหม่ `rf-linux` ใช้ชื่อ `rf_win` ใน `Cargo.toml` ของ `rf-app` ทำให้โค้ดของ `rf-app` ที่เรียก `rf_win::` ไม่ต้องแก้ ไม่ทำชั้น `platform/` ที่ต้องย้ายการเรียก 2 846 จุดทีละ module (แบบ A) เพราะแบบ A ใช้หลายสิบ PR ที่บน Windows ไม่มีอะไรเปลี่ยนและชนกับงานฝั่ง Windows ง่าย ข้อเสียคือชื่อ `rf_win` บน Linux อ่านแล้วสับสน จึงต้องมีคอมเมนต์ตรงที่ตั้งชื่อ และเปลี่ยนชื่อทีหลังได้
- **เป้าหมายแรก** Ubuntu 24.04 กับ GNOME บน Wayland ส่วน X11 และ KDE ตามมาทีหลัง
- **แพ็กเกจ** AppImage และ `.tar.gz` ก่อน ส่วน `.deb` และ Flatpak ทีหลัง
- **dependency ใหม่** ยังต้องถามทีละตัวตาม AGENTS.md ตอนถึงขั้นที่ต้องใช้

## โค้ดตอนนี้ (วัดวันที่ 18 ธันวาคม 2026)

- **GPUI รองรับ Linux อยู่แล้ว** `gpui-pre-platform` เลือก `gpui-pre-linux` (Wayland ผ่าน `wayland-client` และ X11 ผ่าน `x11rb` วาดด้วย `gpui-pre-wgpu`) อยู่ใน `Cargo.lock` แล้ว fork ของเรา (`gpui-pre-windows`) แก้เฉพาะฝั่ง Windows
- **`rf-app` ผูกกับ `rf-win` แน่น** `rf-win` เป็น dependency เฉพาะ `cfg(windows)` แต่ `rf-app` เรียก `rf_win::` 2 846 จุดใน 207 จาก 281 ไฟล์ ใช้ 153 module และ 799 ชื่อ มี `cfg(windows)` ใน `rf-app` แค่ 6 จุด และเรียก `gpui_windows::` ตรง ๆ อีก 59 จุด (`dnd_hint`, `hybrid`, `KEEP_ACTIVE_LOOK`) ตอนนี้ `rf-app` จึง compile บน Linux ไม่ได้
- **crate ที่ใช้ร่วมกัน** `rf-core`, `rf-archive` และ `rf-nearby` ผ่านเทสต์บน macOS ใน CI แล้ว `rf-convert` และ `rf-jxl` ไม่มีโค้ดเฉพาะ Windows library ของ `rustdecoder` build บน Linux ได้ แต่เทสต์และ example ยังใช้ Direct3D ส่วน `rf-player` ต้องแยกการวาดด้วย Direct3D 11, เสียงด้วย WASAPI และ PNG ด้วย WIC ออกก่อน (ทำแล้ว ดูขั้น 2)
- **dependency ฝั่ง Linux ที่อยู่ใน `Cargo.lock` แล้ว** (ผ่าน gpui) `notify`, `inotify`, `zbus`, `ashpd`, `open` และ `mime_guess` ส่วน crate ถังขยะและ icon theme ยังไม่มี

## module ของ `rf-win` ที่ `rf-app` ใช้ แบ่งเป็น 3 กลุ่ม

| กลุ่ม | module (จำนวนจุดที่เรียก) | บน Linux |
|---|---|---|
| ต้องมี | fileops (56), drives (55), thumbs (49), clipboard (38), dnd (33), recycle (29), fastcopy (24), git (20), foldersize (19), fileinfo (15), watch (14), openrules (12), props (11), known (8) | เขียนใน `rf-linux` ด้วย API ชุดเดียวกัน เช่นถังขยะตามสเปก freedesktop, mount จาก `/proc/self/mountinfo`, เปิดไฟล์ด้วย `.desktop` และ `mimeapps.list`, เฝ้าโฟลเดอร์ด้วย inotify |
| มีทางเลือกอื่น | shell (60), ctxmenu (45), indexer (20), search (4), thumbnail ของ Windows | ทำแบบง่ายก่อน: icon ตาม MIME และ icon theme, เมนูคลิกขวาของเราเอง, ค้นหาด้วยการเดินโฟลเดอร์ |
| ของ Windows ล้วน | dock (640), sta (110), window (97), glass (80), desktop (73), single_instance (57), snip, look, preview_host, switcher, default_fm, dialog_reg, inputlang, tray, trayhost, winkey, shell_switch, apppkg, toasts | ปิดทั้งก้อนด้วย `cfg` และไม่แสดงใน Settings บน Linux ส่วน single_instance ทำใหม่ด้วย Unix socket |

## ขั้นตอน

### 1. job Linux ใน CI

รันเทสต์ของ crate ที่ใช้ร่วมกันบน `ubuntu-latest` ไม่แตะ `rf-app` เป้าหมายคือรู้ว่า crate ไหนยังผูก Windows อยู่ และกันไม่ให้มีโค้ดใหม่ที่ผูกเพิ่ม crate ที่ล้มให้แก้เป็น PR ของตัวเอง

### 2. ให้ `rf-app` compile บน Linux

- crate ที่ `rf-app` ใช้ต้อง build บน Linux ก่อน การ `cargo check -p rf-app` บน Linux หยุดที่ `rf-player` crate เดียว แยกส่วนของ Windows ออกแล้ว (18 ธันวาคม 2026) และ job Linux ของ CI รันเทสต์ของ library นี้ด้วย
- หลังจากนั้น error ทั้งหมดอยู่ใน `rf-app` เอง 2 580 จุด ส่วนใหญ่เพราะไม่มี crate ของ Windows: `rf_win` (4 694 ครั้ง), `windows` (266), `gpui_windows` (112), `rf_elevate` (28), `windows_registry` (12) และ `velopack` (3)
- **ทำแล้ว (19 ธันวาคม 2026)** crate `rf-linux` มีแล้ว และ `rf-app` ใช้ในชื่อ `rf_win` เฉพาะบน Linux module ของ `rf-win` ที่ไม่เรียก Windows และมีความหมายเดียวกันบน Linux (`design`, `elf`, `hash`, `panic_net`, `tr`) ใช้ไฟล์เดียวกันผ่าน `#[path]` เทสต์ 11 ข้อผ่านทั้งบน Linux และ Windows ส่วน `ownfolder` ไม่เอามา เพราะแก้ปัญหาการ rename โฟลเดอร์ที่มีแค่บน Windows (เทสต์ของมันล้มบน Linux) จุดที่ `rf-app` เรียกจึงต้องปิดด้วย `cfg` error ของ `rf-app` บน Linux ลดจาก 2 580 เหลือ 2 567 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** Dock, desktop shell (`shell/`), snip และตัวอย่าง taskbar ไม่ถูก compile บน Linux ไฟล์ `dock/off.rs` และ `shell/off.rs` แทนที่ `mod.rs` โดยมีเฉพาะสิ่งที่ส่วนอื่นของแอปยังถาม หน้า Dock และ Desktop ไม่อยู่ในรายการของ Settings บน Linux ส่วนค่าในไฟล์ settings ยังอยู่ครบ ไฟล์คำนวณล้วนของ `rf-win/src/dock` (`layout`, `size`, `size_live`, `spring` และไฟล์ที่พวกมันใช้) `rf-linux` ใช้ร่วมกัน เทสต์ 164 ข้อผ่านบน Linux error ลดจาก 2 567 เหลือ 1 614 จุด เทสต์ของ `rf-app` เองยังไม่ได้ปิดส่วนที่อ้างหน้า Dock (ทำตอนที่ `rf-app` compile ได้แล้ว)
- **ทำแล้ว (20 ธันวาคม 2026)** HyperGlass, preview handler กับเครื่องเล่น Media Foundation และ icon ใน notification area: `rf-linux` มี `glass`, `preview_host` และ `tray` ตัวเล็กที่ตอบว่าไม่มี แล้ว `rf-app` ใช้ทางสำรองที่มีอยู่เดิม การตั้งเป็น file manager เริ่มต้น (`default_fm`) และหน้าต่าง Open/Save (`dialog_reg`) ปิดด้วย `cfg` ใน `rf-app` ส่วน Quick setup กับคำแนะนำใช้ `suggest/off.rs` แทน หน้า Windows integration และแถวที่พึ่งของเหล่านี้ไม่แสดงใน Settings บน Linux แอปปิดตัวเมื่อปิดหน้าต่างสุดท้าย เพราะยังไม่มี icon ให้เรียกกลับ error ลดจาก 1 614 เหลือ 1 408 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** ของจริงชุดแรกใน `rf-linux`: `listing` (รายการไฟล์ ขนาด เวลา ลิงก์ ไฟล์ซ่อน), `sta` (thread ทำงานตามลำดับแทน shell thread), `known` (โฟลเดอร์ของผู้ใช้ตาม xdg-user-dirs), `mounts` (อ่าน `/proc/self/mountinfo` ใช้บอกว่า path อยู่บนเครือข่ายไหม) และ `process_age_ms` ส่วน `watch`, `tree_watch`, `complete`, `accent`, `git`, `git_program` และ `foldersize` ใช้ไฟล์เดียวกับ `rf-win` (`git` บน Linux แยกตัวพิมพ์เล็กใหญ่ และถือว่า `\` เป็นส่วนหนึ่งของชื่อไฟล์) ส่วน `window` ตอบว่าไม่รู้ เพราะ Wayland ไม่ให้โปรแกรมจัดการหน้าต่างผ่าน handle ยังไม่อ่านธีมมืดและสีเน้นของระบบ (ต้องถาม portal ของ desktop) เทสต์ 248 ข้อผ่านบน Linux error ลดจาก 1 408 เหลือ 1 138 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** `drives`: ไดรฟ์บน Linux คือ `/` กับดิสก์และ network share ที่ผู้ใช้ mount (ไม่รวมโฟลเดอร์ของระบบ) ไม่มีตัวอักษร (`letter` เป็น `'\0'`) ชื่อมาจาก label ของดิสก์ ชื่อ share หรือชื่อโฟลเดอร์ ขนาดและพื้นที่ว่างอ่านด้วย `rustix` (`statvfs`) ชนิดดิสก์อ่านจาก `/sys` ส่วนที่ใช้ร่วมกับ Windows อยู่ใน `rf-win/src/drive_kinds.rs` การ์ดตั้งค่าที่อ้างตัวอักษร (ซ่อนไดรฟ์ ชนิดดิสก์ ไดรฟ์ในดัชนี) และปุ่มถอดไดรฟ์ยังปิดบน Linux error เหลือ 1 077 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** `fileops`, `fastcopy`, `fastdelete` และ `recycle`: คัดลอก ย้าย ลบ เปลี่ยนชื่อ และถังขยะ ตัว copy engine กับ journal ใช้ไฟล์เดียวกับ `rf-win` ส่วนที่คุยกับระบบอยู่ใน `rf-linux/src/copy_os.rs` (ลิงก์คัดลอกเป็นลิงก์ สิทธิ์ เวลา และ `user.*` attribute ตามมาด้วย การ rename ไม่เขียนทับของที่มีอยู่) ถังขยะทำตามสเปกของ freedesktop.org ไดรฟ์อื่นใช้ถังขยะบนไดรฟ์นั้นเอง ของที่ลงถังไม่ได้จะอยู่ที่เดิมและบอกเหตุผล ไม่ลบถาวรแทน การกู้คืนที่ชื่อเดิมถูกใช้แล้วจะได้ชื่อใหม่ ("a (2).txt") ไม่เขียนทับและไม่ถาม แอปถามเองก่อนล้างถัง เพราะระบบไม่ถามให้ ยังไม่มีการขอสิทธิ์ผู้ดูแล ตัดหรือลากของออกจากถัง (รอ `clipboard` และ `dnd`) เทสต์ 310 ข้อผ่านบน Linux ใน Docker ยังไม่ได้ลองกับ USB หรือ network share จริง error เหลือ 986 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** `thumbs`: ภาพย่อ ตัวอ่านภาพ (`look::decode`) ภาพในไฟล์กล้อง PSD SVG และ cache ของเราใช้ไฟล์เดียวกับ `rf-win` ส่วนที่ Windows ถาม shell อยู่ใน `rf-linux/src/thumb_os.rs`: ภาพทั่วไปอ่านด้วยตัวอ่านของเราเอง ชนิดที่อ่านเองไม่ได้ (เช่น PDF เอกสาร และวิดีโอที่ engine ของเราทำไม่ได้) ใช้ภาพย่อที่ desktop ทำไว้แล้วใน `~/.cache/thumbnails` ตามสเปก freedesktop.org ถ้าไม่มีก็แสดงสัญลักษณ์ของแอป เพิ่ม `resvg`, `kamadak-exif`, `psd` และ `fast_image_resize` ใน `rf-linux` (เวอร์ชันเดียวกับ `rf-win`) ยังไม่มี icon จาก icon theme ของระบบ ยังไม่เรียกโปรแกรมทำภาพย่อของ desktop เอง และ HEIC, AVIF กับ JPEG XL ยังอ่านไม่ได้ เทสต์ 363 ข้อผ่านบน Linux ใน Docker ยังไม่ได้ลองในหน้าต่างจริง error เหลือ 926 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** `clipboard`: คัดลอก ตัด และวางไฟล์ ข้อความ และภาพ แลกเปลี่ยนกับโปรแกรมอื่นด้วยรูปแบบที่ file manager บน Linux ใช้ร่วมกัน (`x-special/gnome-copied-files`, `text/uri-list` และ `application/x-kde-cutselection`) clipboard ของ GPUI ส่งได้แค่ข้อความกับภาพ และบน Wayland โปรแกรมเข้าถึง clipboard ได้ผ่าน connection ของหน้าต่างตัวเองเท่านั้น จึงเก็บ `gpui-pre-linux` ไว้ใน `vendor/` แล้วเพิ่มการอ่านและเขียนตามรูปแบบ (`vendor/gpui-pre-linux/VENDORED.md`) `rf-app` ส่งฟังก์ชันสี่ตัวนั้นให้ `rf-linux` ตอนเริ่มโปรแกรม ไม่มีไฟล์เสมือน (`vfiles`) บน Linux ลองกับหน้าต่าง GPUI ขนาดเล็กใน Docker บน X11 (Xvfb กับ `xclip`) และ Wayland (sway แบบ headless กับ `wl-clipboard`) โดย GTK4 อ่านรายการไฟล์ได้ทั้งสองระบบ ยังไม่ได้ลองใน desktop จริงหรือกับ Nautilus และ Dolphin บน Wayland ถ้าโปรแกรมคัดลอกเองโดยไม่มีการกดปุ่มหรือคลิกใหม่ compositor อาจไม่รับและไม่แจ้งกลับ เทสต์ 367 ข้อผ่าน error เหลือ 883 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** `dnd`: ลากไฟล์ออกไปโปรแกรมอื่น รับไฟล์ที่ลากเข้ามา และลากภายในแอป ทั้ง X11 และ Wayland กฎว่าจะคัดลอกหรือย้ายใช้ไฟล์เดียวกับ `rf-win` (`drop_rules.rs`) ไดรฟ์เดียวกันดูจาก mount ส่วนของหน้าจออยู่ใน `vendor/gpui-pre-linux` (`dnd_hint`, `raw_drag` และฝั่งต้นทางของ XDND ใน `x11/drag.rs`) ตอนจบเราบอกต้นทางว่า "คัดลอก" เสมอถ้าต้นทางอนุญาต เพราะเราย้ายไฟล์เองหลังวาง ต้นทางจะได้ไม่ลบไฟล์ก่อน บน Wayland แอปไม่เห็นปุ่ม Ctrl และ Shift ระหว่างลาก จึงอ่านจากสิ่งที่ compositor เลือก ถังขยะลากออกและตัดได้ (`recycle::cut`, `drag_out`, `drop_into`) ลองกับหน้าต่าง GPUI ขนาดเล็กใน Docker: X11 และ sway คู่กับ GTK4 และ mutter แบบ headless สำหรับ Ctrl กับ Shift ยังไม่ได้ลองใน desktop จริง การลากออกจากถังขยะยังไม่ได้ลองด้วยเมาส์ ยังไม่มีภาพไฟล์ตามเมาส์ และยังไม่รองรับการลากด้วยปุ่มขวา เทสต์ 372 ข้อผ่าน error เหลือ 812 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** `shell`: เปิดไฟล์ โฟลเดอร์ และที่อยู่เว็บด้วย `xdg-open` (ไม่มีก็ใช้ `gio open`) ไฟล์ที่ไม่มีโปรแกรมเปิดจะขึ้นหน้าต่าง "เปิดด้วย" ของ desktop portal ซึ่งเรียกผ่าน `gpui_linux::open_with` ใน `vendor/` เพราะตรงนั้นใช้ `ashpd` อยู่แล้ว จึงไม่ต้องเพิ่ม dependency โปรแกรมหรือสคริปต์ที่ดับเบิลคลิกจะถูกเปิดดู ไม่ถูกสั่งรัน เทอร์มินัลใช้ตัวที่เลือกใน Settings ไม่ได้เลือกก็ตาม `TERMINAL`, `xdg-terminal-exec` แล้วตัวของ desktop นั้น แบบผู้ดูแลระบบคือเปิดเทอร์มินัลที่รัน `sudo -s` Settings บน Linux แสดงเฉพาะเทอร์มินัลที่ติดตั้งไว้ และลิงก์ไปหน้าต่าง Properties ของ Windows ไม่แสดงบน Linux ลองจริงใน Docker: `xdg-open`, xterm และหน้าต่าง "เปิดด้วย" ของ GTK portal เทอร์มินัลอื่นทดสอบแค่คำสั่งที่ส่งไป ยังขาด: ไฟล์ที่ไม่มีโปรแกรมรู้จักเลย หน้าต่างของ portal จะว่างเปล่า, ไฟล์ที่ตัวดูในแอปเปิดยังไม่ลงรายการล่าสุดของ desktop และบน Wayland โปรแกรมที่เปิดอาจไม่ขึ้นมาข้างหน้า (ยังไม่ส่ง activation token) เทสต์ 377 ข้อผ่าน error เหลือ 765 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** `single_instance` และ `handover`: เปิดแอปซ้ำแล้วโฟลเดอร์ไปเปิดในหน้าต่างที่มีอยู่ ตัวแรกถือ lock ของไฟล์ (`flock` ซึ่งหลุดเองเมื่อ process จบ ไม่ว่าจบแบบไหน) และรับข้อความทาง Unix socket ทั้งสองอยู่ใน `$XDG_RUNTIME_DIR/rusty-explorer` ไม่มีก็ใช้โฟลเดอร์ใน `/tmp` ที่เข้าได้เฉพาะผู้ใช้คนนั้น กติกาการส่งต่อ (`handover.rs`) ใช้ไฟล์เดียวกับ Windows พร้อมเทสต์ชุดเดิม ส่วนที่เรียกระบบแยกเป็น `handover_os.rs` ของแต่ละระบบ ตัวที่เพิ่งได้เป็นตัวแรกจะวาง socket ของตัวเองแทนของเดิมทันที ยังขาด: บน Wayland หน้าต่างเดิมอาจไม่ขึ้นมาข้างหน้า (ยังไม่ส่ง activation token) และผู้ใช้คนเดียวที่เข้าสองจอพร้อมกันจะใช้ตัวเดียวกัน เทสต์ 403 ข้อผ่าน error เหลือ 715 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** `network` และ `ftp`: เปิด ดาวน์โหลด อัปโหลด เปลี่ยนชื่อ สร้างโฟลเดอร์ และลบบน FTP ได้ กติกา (`ftp.rs`) ใช้ไฟล์เดียวกับ Windows ส่วนการเชื่อมต่อแยกเป็น `ftp_os.rs` ของแต่ละระบบ ฝั่ง Linux เขียน protocol เองบน `std` ไม่เพิ่ม dependency ลองกับ vsftpd และ pyftpdlib จริงแล้ว ดาวน์โหลดที่ขาดกลางทางไม่ทับไฟล์เดิม และการลบโฟลเดอร์ไม่ตาม link ไปลบของปลายทาง `network` แสดง server ที่เปิดไว้ใน Files ของ GNOME (gvfs) และอ่านความเร็วของสายแลน ยังขาด: รายชื่อ share ของ server (บอกว่ายังไม่รองรับ), หน้าต่าง map/disconnect drive, ความเร็ว Wi-Fi ที่ driver ไม่บอก, link ไปโฟลเดอร์บน FTP แสดงเป็นไฟล์กับบาง server เทสต์ 423 ข้อผ่าน error เหลือ 646 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** `credentials`: รหัสผ่าน FTP เก็บใน keyring ของผู้ใช้ผ่าน Secret Service ด้วย `oo7` (เวอร์ชันและ feature เดียวกับที่ GPUI ใช้อยู่ จึงไม่มี crate ใหม่) ไม่เปิดหน้าต่างขอปลดล็อกและรอไม่เกิน 2 วินาที เพราะแอปถามตอนเริ่มและตอนบันทึก ถ้า keyring ล็อกอยู่ ไม่มี หรือไม่ตอบ รหัสผ่านใหม่จะอยู่ในไฟล์ตั้งค่าไปก่อน ส่วนที่เก็บไว้แล้วไม่หายแต่ต้องเปิดแอปใหม่หลังปลดล็อก ลองกับ GNOME Keyring จริงทั้งตอนเปิด ล็อก และไม่มี ยังไม่ได้ลอง KWallet เทสต์ 426 ข้อผ่าน error เหลือ 644 จุด
- **ทำแล้ว (20 ธันวาคม 2026)** `dialogs`: หน้าต่างเลือกไฟล์ เลือกโฟลเดอร์ และบันทึกเป็น ใช้ของ desktop portal ผ่าน `gpui_linux::file_chooser` ใน `vendor/` (ไม่เพิ่ม dependency) ตัวกรองไฟล์ไม่สนตัวพิมพ์เล็กใหญ่เหมือน Windows และตัวกรองที่มีแต่นามสกุลของโปรแกรม Windows จะถูกตัดออก เพราะโปรแกรมบน Linux ไม่มีนามสกุล ระหว่างที่หน้าต่างนี้หรือ "เปิดด้วย" เปิดค้าง งานอื่นในคิวเดินต่อได้ (`sta::aside`) การเปิดแอปตอนเข้าเครื่องเป็นไฟล์ใน `~/.config/autostart` ลองกับ GTK portal จริงใน Docker และเปิดไฟล์ autostart ด้วย `gio launch` ยังขาด: หน้าต่างไม่ผูกกับหน้าต่างของแอป จึงอาจถูกบังได้, GLib ไม่เปิด autostart ของโปรแกรมที่ path มี `%`, AppImage ต้องให้ `package::launch_path` คืน `$APPIMAGE` และยังไม่ได้ลอง portal ของ KDE กับ GNOME เทสต์ 431 ข้อผ่าน error เหลือ 616 จุด
- **ทำแล้ว (21 ธันวาคม 2026)** `package` และ `portable`: บน Linux ไม่มีสำเนาจาก Store และไม่มีสำเนา portable (ตั้งค่าอยู่ในโฟลเดอร์ config ของผู้ใช้) เมื่อแอปรันจาก AppImage `package::launch_path` คืนไฟล์ AppImage (`$APPIMAGE`) แทนโปรแกรมข้างใน เพราะโฟลเดอร์ที่ AppImage mount (`/tmp/.mount_...`) มีแค่รอบที่รันอยู่และเปลี่ยนชื่อทุกครั้ง การเปิดแอปตอนเข้าเครื่องจึงชี้ไปที่ที่หายไปแล้ว ใช้ `$APPIMAGE` เฉพาะเมื่อโปรแกรมอยู่ใน `$APPDIR` จริง เพราะ process ลูกได้ตัวแปรนี้ต่อมาจาก AppImage อื่น ยังไม่ได้ลองกับ AppImage จริง เทสต์ 435 ข้อผ่าน error เหลือ 601 จุด
- **ทำแล้ว (21 ธันวาคม 2026)** ปิดส่วนของ Windows ล้วนชุดที่สาม: module เล็กใน `rf-linux` ที่ตอบว่า "ไม่มี" ตามชื่อของ rf-win (`switcher::activate`, `jumplist`, `osver`, `scrollbars`, `press_activate`, `ui_watch`, `sysparams`, `menu_theme`, `memory`, `taskbar_progress`, `hotkey`, `statepipe`, `app_icon`, `tasklist`, `explorer_catch`, `toast_post`, `picker_uia`, `everything`, `overlays`, `signature`, `cert`, `dock::monitors`) `pe` อ่านสถาปัตยกรรมจาก header ได้เหมือน Windows แต่ไม่มีข้อความของ version resource `os_ext` ให้ `MetadataExt` และ `CommandExt` ชื่อเดียวกับของ Windows และลด priority ของ process ด้วย `nice` ฝั่ง `rf-app`: ล็อกไฟล์ตั้งค่าเป็น `flock` บนไฟล์ `.lock` ข้าง ๆ, ภาษาของ UI อ่านจาก `LANGUAGE`/`LC_ALL`/`LC_MESSAGES`/`LANG`, รอโปรแกรมเก่าจบด้วย `/proc/<pid>`, CPU ของ preview trace อ่านจาก `/proc/stat`, หน้าต่างใหม่ขึ้นหน้าด้วยการขอของ GPUI, ส่วนของ renderer แบบ hybrid, QuickLook, ตัวช่วยสิทธิ์ผู้ดูแล, WSL และการลงทะเบียน browser ของ HyperDownload ปิดบน Linux ยังขาด: shortcut ทั้งเครื่องของ quick search (Wayland ไม่ให้ ต้องใช้ portal GlobalShortcuts), ความคืบหน้าบนปุ่ม dock, การแจ้งเตือนของ Ferry, screen reader ของหน้าต่าง Open/Save (AT-SPI), Ctrl/Shift ตอน select on hover และ "Open file location", เวลา double click ของ desktop, socket แทน state pipe ยังไม่ได้ทำในชุดนี้: เมนูคลิกขวาของ Windows (`ctxmenu`), DirectLook (`look`), หน้าต่างวิดีโอของ `rustdecoder`, เมนูและ hover card ที่เป็นหน้าต่างลอย (`dock::panel`), Velopack (ต้องตัดสินใจว่าจะใช้บน Linux หรือไม่), `bench`, `program_launch` เทสต์ 449 ข้อผ่าน error เหลือ 417 จุด
- **ทำแล้ว (21 ธันวาคม 2026)** เมนูคลิกขวาของ Windows บน Linux: `ctxmenu` ใน `rf-linux` ให้เมนูของ shell เป็นรายการว่าง (เมนู Fluent ของ `rf-app` แสดงแค่แถวของตัวเอง) ส่วนเมนูแบบ classic, `show_simple` และ verb ของ shell ("paste", "print", "mount", "runas") ตอบเป็น error ที่ผู้เรียก log ไว้อยู่แล้ว `parse_label` คัดลอกมาเพราะไฟล์ของ rf-win เรียก Windows ทั้งไฟล์ `sendto` (ไม่มีโฟลเดอร์ Send to) และ `pkgverbs` (ไม่มีคำสั่งของแอปแบบ packaged) ตอบว่าไม่มี `keys` ของ rf-win มี `shift_down` และ `cursor_pos` เพิ่ม ให้ `ctx_menu`, `ops`, `shell_view` และ `folder_view` อ่าน Shift กับตำแหน่ง pointer ผ่านมันแทนการเรียก Windows ตรง ๆ บน Linux ตอบ "ไม่กด" และ (0, 0) เพราะ Wayland ไม่ให้ถามนอก event ยังขาด: Shift+คลิกขวาเพื่อดูคำสั่งทั้งหมด, เมนู classic, "ส่งไปที่", คำสั่งของ desktop (เช่น action ใน `.desktop` ของ Nautilus) และ `shifted_char` ของ layout บน Linux เทสต์ของ CI บน Linux 1121 ข้อผ่าน error เหลือ 360 จุด
- **ทำแล้ว (21 ธันวาคม 2026)** ส่วนของ Quick Look ที่ผูกกับ Windows บน Linux: `look::keys` ใช้ไฟล์ของ rf-win ร่วมกัน (ไม่เรียก Windows) `look::hook` และ `look::target` ไม่มีบน Linux เพราะ Wayland ไม่ให้โปรแกรมเห็นปุ่มและหน้าต่างของโปรแกรมอื่น จึงไม่มี DirectLook (กด Space บนไฟล์ในโปรแกรมจัดการไฟล์อื่น) `look::win` ไม่จัดตำแหน่ง ไม่ตรึงไว้บนสุด และไม่ซ่อนปุ่มบน taskbar ให้ compositor ตัดสินเอง พื้นที่จอที่ใช้คำนวณขนาด preview เป็น 1280×720 เพราะโปรแกรมถามขนาดจอไม่ได้ถ้าไม่ผ่าน toolkit `look::pdf` ยังไม่มีตัวเปิด PDF (Poppler หรือ PDFium เป็น dependency ใหม่ เจ้าของต้องตัดสินก่อน) preview จึงบอกว่าอ่าน PDF ไม่ได้ ยังขาด: DirectLook, ขนาด preview ตามจอจริง (อ่านจาก display ของ GPUI ใน `rf-app`), PDF, แถบบนรูปหายไปแม้ pointer ยังอยู่บนแถบ ถ้าไม่ขยับ เทสต์ของ CI บน Linux 1133 ข้อผ่าน error เหลือ 338 จุด
- **ทำแล้ว (21 ธันวาคม 2026)** Settings › Speed test ไม่แสดงบน Linux (เจ้าของเลือกวันที่ 21 ธันวาคม 2026): การทดสอบเปิดโปรแกรมจัดการไฟล์อื่นแล้วหาและถ่ายภาพหน้าต่างของมันด้วย Win32 ซึ่ง Wayland ไม่ให้ทำ `settings_nav` ซ่อนหน้าแบบเดียวกับ Dock `bench` ใน `rf-linux` มีชนิดข้อมูลของ rf-win (ผลที่บันทึกไว้ยังอ่านได้) และตอบว่าไม่มีโปรแกรมให้วัด ฝั่ง `rf-app` ไฟล์ "เสร็จแล้ว" ไม่ถูกซ่อน และไม่นับที่ว่างของดิสก์บน Linux ส่วนที่ยังขาด: speed test ของ Linux เอง (วัดแค่ของเรา หรือเทียบกับ `cp` และ Nautilus) เทสต์ของ CI บน Linux 1134 ข้อผ่าน error เหลือ 315 จุด
- เติม module และชื่อที่ `rf-app` เรียกใน `rf-linux` ทีละกลุ่ม ของที่ยังไม่ได้ทำจริงคืน error ที่บอกว่ายังไม่รองรับ
- ความสามารถของ Windows ล้วน และจุดที่เรียก `windows::`, `gpui_windows::`, `rf_elevate` หรือ `windows_registry` ตรง ๆ ปิดด้วย `cfg` ใน `rf-app` ตรงจุดที่สร้างความสามารถนั้น
- บน Windows พฤติกรรมต้องไม่เปลี่ยน เทสต์ทั้งหมดต้องผ่านเหมือนเดิม และห้ามมี refactor อื่นปน (AGENTS.md)
- ตรวจบนเครื่อง Windows ได้ด้วย Docker Desktop: image Ubuntu 24.04 ที่มี Rust และ library ของ GPUI สำหรับ X11, Wayland และ Vulkan แล้ว mount repo เข้าไปรัน `cargo check`

### 3. `rf-linux` รุ่นแรก

crate ใหม่ที่ใช้ API ชุดเดียวกับส่วนที่ `rf-app` ใช้ของ `rf-win` เกณฑ์รับงานคือ `cargo run` บน Ubuntu 24.04 GNOME แล้วทำสิ่งเหล่านี้ได้

- เปิดโฟลเดอร์ แท็บ และย้อนกลับ
- คัดลอก ย้าย และลบเข้าถังขยะ (กู้คืนได้จาก Files ของ GNOME)
- เปลี่ยนชื่อ สร้างโฟลเดอร์
- เปิดและสร้าง archive ค้นหาชื่อไฟล์
- preview รูปและข้อความ
- เปิดไฟล์ด้วยโปรแกรมเริ่มต้น
- แสดงไดรฟ์และ mount

### 4. เปิดแอปบน CI

เปิดแอปบน ubuntu ด้วย Xvfb และ Mesa (llvmpipe/lavapipe) แทน GPU รอให้หน้าต่างขึ้นแล้วถ่ายภาพหน้าจอเก็บเป็น artifact แบบเดียวกับ job Mac

### 5. ออกรุ่น

เพิ่ม job Linux ใน workflow Release (`fork-release.yml`) สำหรับ x86_64 (`ubuntu-latest`) และ aarch64 (`ubuntu-24.04-arm`) ออกเป็น AppImage และ `.tar.gz` พร้อม `.sha256` ลายเซ็น `.sig` และ attestation แบบ Windows และ Mac ยังไม่อัปเดตตัวเอง

### 6. ความสามารถที่เหลือ

thumbnail cache ตามสเปก freedesktop, เครือข่าย (SMB ผ่าน gvfs), เปิด terminal, Ferry (`rf-nearby` ใช้ร่วมได้แล้ว), อัปเดตตัวเองผ่าน AppImage (Velopack รองรับ), X11 และ KDE

## การทดสอบโดยไม่มีเครื่อง Linux

- **WSL2 กับ WSLg** บน Windows 11 รันแอป GUI ของ Linux ผ่าน Wayland ได้ ใช้ลองด้วยตัวเอง
- **runner ubuntu ของ GitHub** สำหรับ build เทสต์ และภาพหน้าจอ (คิวไม่แน่นแบบ runner Mac)

## ความเสี่ยง

- ขั้น 2 แตะไฟล์ของ `rf-app` หลายไฟล์ (เพื่อปิดความสามารถของ Windows ล้วน) ต้องเล็กและทีละกลุ่ม
- GPUI บน Linux ยังไม่เคยลองกับแอปนี้ อาจเจอปัญหาของ Wayland เช่นการลากไฟล์ออกนอกแอป, IME สำหรับภาษาไทย และ HiDPI
- `gpui-pre-windows` ของเราเป็น fork ส่วน `gpui-pre-linux` เป็นของต้นทางที่เก็บใน `vendor/` และเพิ่มเรื่อง clipboard (ต้องอัปเดตพร้อม GPUI) ถ้า fork เปลี่ยน API ที่ `rf-app` ใช้ ต้องดูว่าฝั่ง Linux มีของเทียบเท่า
