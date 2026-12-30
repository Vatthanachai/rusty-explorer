# แผน hardening Rusty Explorer

ข้อเสนอ ณ วันที่ 14 ธันวาคม 2026 ขอบเขตตาม [SECURITY.md](../SECURITY.md) ได้แก่ไฟล์และโฟลเดอร์ที่มาจากที่อื่น (archive, Git repo, ไฟล์ที่ preview) การนำเข้า settings, dialog Open/Save ที่ทำงานอยู่ในโปรแกรมอื่น, Ferry ในเครือข่าย, ตัวช่วยสิทธิ์ผู้ดูแล, การอัปเดต และ add-on แต่ละงานแยกเป็น PR ของตัวเองบน `develop` ก่อนเริ่มแต่ละงานให้อ่านโค้ดใน `develop` ล่าสุดอีกครั้ง เพราะจุดที่ระบุด้านล่างอาจถูกแก้ไปแล้ว

## สถานะและงานคงเหลือ (อัปเดต 27 ธันวาคม 2026 หลังออก 1.3.0)

เสร็จแล้ว 13 จาก 16 ข้อ (1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 13, 14 และ 15) รวมคอมเมนต์ `SAFETY` ครบทั้ง rf-elevate และ rf-dialog ข้อ 15 และ 16 เพิ่มจากการทบทวนรอบ 1.2.4 (ข้อ 12) รายละเอียดและผลวัดอยู่ใต้แต่ละข้อด้านล่าง

| ข้อ | งานที่เหลือ | ใครทำ / เมื่อไร |
|---|---|---|
| 10 | Authenticode ของ installer และ exe | **พักไว้ก่อน** (เจ้าของโปรเจกต์ตัดสินใจ 14 ธันวาคม 2026: โปรเจกต์ยังไม่มีรายได้) |
| 12 | ทบทวนแผนนี้ทุกรอบ release | งานต่อเนื่อง ทบทวนรอบ 1.3.0 แล้ว รอบถัดไปตอนออก release ถัดไป |
| 16 | release ไม่เคยถูกส่งไปสแกนที่ VirusTotal เพราะ `fork-release.yml` ไม่ได้เรียก `virustotal.yml` | **พักไว้ก่อน** (เจ้าของโปรเจกต์ตัดสินใจ 16 ธันวาคม 2026) |

สิ่งที่ต้องทำเองก่อนเปิดใช้ส่วนที่เกี่ยวข้อง:

- **add-on** (ปิดอยู่ใน build นี้) ผู้ถือกุญแจส่วนตัวของ release ต้องลงลายเซ็น `addons.json` เป็น `addons.json.sig` ทุกครั้งที่แก้ (ข้อ 8)
- **ทุก release** ตรวจไฟล์ที่ปล่อยด้วย checksum, ลายเซ็นของ `.sha256` และ attestation ตามคำสั่งใน SECURITY.md (ข้อ 9 และ 12)

## สิ่งที่มีอยู่แล้ว (ไม่ต้องทำซ้ำ)

สำรวจจากโค้ดวันที่ 14 ธันวาคม 2026 งานในแผนนี้จึงเน้นการพิสูจน์ด้วย test และการปิดช่องที่ยังเหลือ ไม่ได้รื้อของที่ทำไว้

- **Archive** ปฏิเสธชื่อที่ออกนอกปลายทาง (zip-slip) และ alternate data stream ส่วน symlink กับ reparse point ใน archive จะไม่ถูกสร้างตาม และการ preview มีเพดานขนาด (`max_bytes`) [lib.rs](../crates/rf-archive/src/lib.rs) (`sanitize`, `REPARSE_POINT`)
- **Git** รันด้วย `core.fsmonitor=false`, `protocol.allow=never` และปิด submodule พร้อม test ที่ใช้ repo ซึ่งตั้ง fsmonitor เป็นคำสั่งจริง [git.rs](../crates/rf-win/src/git.rs) (commit `7443968a`)
- **Ferry** ใช้ QUIC กับ TLS 1.3 และใบรับรองทั้งสองฝั่ง จับคู่ด้วยรหัส 6 หลัก ส่วนชื่อไฟล์ที่รับเข้ามาผ่าน `safe_parts` [proto.rs](../crates/rf-nearby/src/proto.rs) · [โปรโตคอล](nearby-protocol.md)
- **ตัวช่วยสิทธิ์ผู้ดูแล** ติดตั้งสำเนาใน Program Files รับเฉพาะคำขอที่มีชื่อและตรวจด้วย `Request::parse` ใช้ pipe แบบ `FIRST_PIPE_INSTANCE` และ `REJECT_REMOTE_CLIENTS` ส่วนแอปตรวจว่าปลายทางเป็นสำเนาใน Program Files [rf-elevate](../crates/rf-elevate/src/lib.rs)
- **ตรวจหาอัปเดต** release ลงลายเซ็น Ed25519 ที่ไฟล์ `.sha256` แอปตรวจลายเซ็นก่อน และล็อกไฟล์ไว้ระหว่าง hash กับการรัน [release_check.rs](../crates/rf-app/src/release_check.rs) ส่วน build ของ fork ปิด updater ของ Velopack ไว้ (`no-app-updates`)
- **Add-on** ตรวจ SHA-256 ของไฟล์ที่ดาวน์โหลดเทียบกับ manifest [addons.rs](../crates/rf-app/src/addons.rs)
- **Dialog DLL** มี test ว่าข้อมูลเสียที่มาทาง pipe เป็น error และไม่ทำให้ panic [proto.rs](../crates/rf-dialog/src/proto.rs)
- **Settings** ที่นำเข้าจะไม่พาโปรแกรมที่ต้องรันเข้ามาเงียบ ๆ (`changed_programs`) และ export ไม่พารหัสผ่าน FTP ออกไป [settings_transfer.rs](../crates/rf-app/src/settings_transfer.rs)
- **CI** pin action ด้วย commit ทุกตัว (อัปเดตเป็น Node 24 แล้วใน `da892d1f`) checkout ไม่ทิ้ง token ไว้ และ token ของ workflow อ่านได้อย่างเดียว

## งาน

ลำดับตามผลต่อผู้ใช้เทียบกับแรงที่ใช้ ข้อ P1 ควรทำก่อน

### P1 · ด่านที่ยังไม่มีเลย

- [x] **1. ตรวจ dependency ใน CI** ยังไม่มี `cargo audit` หรือ `cargo deny` และไม่มี Dependabot
  - เพิ่ม job ใน `ci.yml` ที่รัน `cargo deny check advisories bans sources` (หรือ `cargo audit`) โดย pin เวอร์ชันของเครื่องมือ
  - เพิ่ม `deny.toml` ที่ยอมรับเฉพาะ registry ของ crates.io และ git ที่ใช้อยู่จริง (`vendor/` และ git dependency) ส่วน advisory ที่ยังแก้ไม่ได้ให้ระบุเหตุผลทีละรายการ
  - เพิ่ม `.github/dependabot.yml` สำหรับ `github-actions` เท่านั้น เพื่อให้ commit SHA ที่ pin ไว้ได้รับการอัปเดต ส่วน Cargo ยังไม่เปิดเพราะ `Cargo.lock` ต้องคุมเอง
  - **เกณฑ์รับงาน** job ผ่านบน `develop` ปัจจุบัน และใส่ advisory ปลอมใน branch ทดลองแล้ว job ต้อง fail
  - ข้อนี้ต้องถามก่อน เพราะเป็นเครื่องมือใหม่ใน CI (AGENTS.md: ไม่เพิ่ม dependency โดยไม่ถาม)
  - **ผล (14 ธันวาคม 2026)** job `dependencies` ใน `ci.yml` รัน `cargo-deny` 0.22.3 ที่ตรวจ SHA-256 แล้ว และ `deny.toml` อนุญาตเฉพาะ crates.io กับ git 2 repo ที่ใช้อยู่จริง ผ่านบน CI แล้ว ส่วนการตรวจว่าล้มได้จริง ใช้วิธีเอา repo หนึ่งออกจากรายการที่อนุญาตแทนการใส่ advisory ปลอม ผลพบ crate ที่เลิกดูแลแล้ว 2 ตัว ดูข้อ 13 และเพิ่ม Dependabot สำหรับ action เข้า `develop` แล้ว

- [x] **2. Fuzz parser ที่รับข้อมูลจากภายนอก** ยังไม่มีโฟลเดอร์ `fuzz/` เลย ขณะที่ commit `7497c6a9` (ไฟล์ notebook ที่สร้างมาโดยเจตนาทำให้แอปปิด) แสดงว่า parser ของ preview ยังพังได้
  - เป้าหมายแรกที่เป็น Rust ล้วนและไม่ต้องใช้หน้าต่าง: `rf-nearby::proto` (ข้อความจากเครื่องอื่น), `rf-dialog::proto` (ข้อความใน pipe), `rf-elevate::wire` (`Request::parse`), `rf-archive::sanitize` / `names::entry_name`, ตัวอ่านเอกสารของ `rf-convert` (`doc_read`, `table`, `pdf`)
  - ใช้ `cargo-fuzz` บน nightly (รันได้เฉพาะในเครื่องหรือ workflow แยกที่สั่งเอง ไม่เข้า CI หลัก) ส่วน input ที่ทำให้พังจะเก็บเป็น regression test ธรรมดาใน crate นั้น
  - **เกณฑ์รับงาน** แต่ละ target รันได้อย่างน้อย 1 ชั่วโมงโดยไม่ panic ไม่ใช้หน่วยความจำเกินเพดาน และไม่ค้างเกิน 1 วินาทีต่อ input ถ้าเจอปัญหาให้แก้เป็น PR แยกและแนบ test
  - **เปลี่ยนวิธี (14 ธันวาคม 2026)** ใช้ fuzz loop แบบ seed คงที่ใน test ปกติ ตามแบบ `fuzz_never_panics` ของ `rf-win::tray_wire` แทน `cargo-fuzz` เพราะไม่ต้องใช้ nightly ไม่เพิ่ม dependency และรันใน CI ทุก push ส่วนที่ได้น้อยกว่าคือไม่มี coverage guidance ถ้าต้องการรันนานเป็นชั่วโมงค่อยเพิ่ม `cargo-fuzz` ทีหลังโดยใช้ property เดียวกัน
  - **ผล** แต่ละ loop ตรวจ property ไม่ใช่แค่ไม่ panic
    - [x] `rf-archive` ชื่อใน archive (`sanitize`, `entry_name`) ต้องอยู่ในปลายทางและไม่เป็นชื่อ device ไม่พบปัญหา
    - [x] `rf-nearby` path จากอีกเครื่อง (`safe_parts`, `local_name`) และ frame `Hello` **พบว่า** `COM¹`, `LPT³`, `NUL .txt`, `CONIN$` และ `CONOUT$` ถูกเขียนลง device แก้แล้วใน `fix/ferry-device-names`
    - [x] `rf-win::mft` boot sector, record, run list และทั้ง volume **พบว่า** offset ยาว 8 byte ทำให้ shift overflow แก้แล้วใน `fix/mft-run-offset`
    - [x] มีอยู่แล้วก่อนแผนนี้: `rf-elevate::wire` (`random_bytes_never_panic_or_allocate_wildly`), `rf-dialog::proto` (`garbage_on_the_pipe_is_an_error_not_a_panic`), `rf-win::tray_wire`
    - [x] ตัวอ่านของ `rf-linux` (26 ธันวาคม 2026, `crates/rf-linux/src/fuzz.rs`): สิ่งที่ GNOME จำ (`gvfs_meta`), ไฟล์ล่าสุด, `.desktop`, `.directory`, `.thumbnailer`, ภาพย่อของ desktop, `.lnk`, บันทึกของถังขยะ, clipboard, คำตอบของ FTP, `gio`, `ffprobe`, `pdfinfo` และ `pactl`, รายการ mount กับ route และการหมุนรูป ลองเองเพิ่ม 40 เท่า (การหมุนรูปหลังแก้ 10 เท่า, `.desktop` กับ `.thumbnailer` 20 เท่า) **พบว่า** ฐานข้อมูลของ GNOME ที่ชี้ที่เดิมซ้ำทำให้อ่านนานเป็นชั่วโมง และ GIF เล็กที่บอกว่าตัวเองหรือเฟรมใหญ่มหึมาทำให้การหมุนรูปจองหน่วยความจำเกินเพดาน แก้แล้วทั้งสองอย่าง ส่วนรายการไฟล์ล่าสุดที่ซ้อนลึกจน stack ล้น แก้แล้วพร้อมกับเอกสารของ Office: `roxmltree` 0.20 อ่าน element ที่ซ้อนกันแบบเรียกตัวเอง ไฟล์ Word, Excel หรือ PowerPoint เล็ก ๆ ที่ซ้อนหลายพันชั้นจึงปิดแอปได้ 0.21 อ่านแบบวนรอบ และการไล่ชั้นห่อของ Word ในโค้ดเราหยุดที่ 64 ชั้น (`a23726b2`)
    - [x] ตัวอ่านเอกสาร ทำพร้อมข้อ 3 แล้ว preview ใช้ `rf_win::docs` ไม่ได้ใช้ `doc_read`, `table`, `pdf` ของ `rf-convert` (ตัวนั้นทำงานใน helper process ตอนแปลงไฟล์) ดูผลในข้อ 3

- [x] **3. Preview ไฟล์ที่ไม่น่าไว้ใจต้องไม่ทำให้แอปปิด** (เสร็จ 16 ธันวาคม 2026: ตัวอ่าน PDF, ฟอนต์ และรูปของ Windows ย้ายไป helper process ตาม T0–T7 ใน [look-helper-progress.th.md](look-helper-progress.th.md) ช่องที่ยอมรับไว้: helper ที่ล้ม 3 ครั้งติดกันถูกปิดใช้และรูปใน preview pane กลับไปอ่านในแอป, icon handler และ overlay handler ของ Windows เองยังทำงานในแอปเหมือนใน Explorer (icon handler ของโปรแกรมอื่นย้ายไป helper แล้ว 17 ธันวาคม 2026))
  - ไล่ดูตัว preview ทุกชนิดใน `crates/rf-app/src/look/viewers/` และ `preview.rs` ว่าทุกจุดที่ parse ไฟล์รันใน background executor และมี `catch_unwind` ครอบ (ดูแนวเดียวกับที่ทำใน `7497c6a9`)
  - ใส่เพดานขนาด input และเวลา สำหรับรูปแบบที่ขยายตัวได้ เช่นรูปขนาดมหึมาที่ไฟล์เล็ก (decompression bomb), SVG ที่ซ้อนกันลึก หรือ markdown ที่ซ้อนกันลึก
  - **เกณฑ์รับงาน** ชุดไฟล์ทดสอบที่สร้างขึ้นเอง (ไม่ใช้ไฟล์จริงของผู้ใช้) เปิด preview ได้ครบโดยแอปไม่ปิด และหน้าต่างยังตอบสนอง
  - **สิ่งที่ต้องรู้ก่อน** `catch_unwind` ช่วยได้แค่ panic ส่วน stack overflow และการจองหน่วยความจำไม่สำเร็จจะปิดโปรเซสเสมอ อีกเรื่องคือ panic ที่ถูกจับได้ก็ยังผ่าน panic hook ของแอป ซึ่ง hook ใน `rf-win/src/dock/system.rs` และ `taskbar_hide.rs` จะถอด appbar ของ Dock และคืน taskbar ทุกครั้ง การใช้ `catch_unwind` เพื่อลองว่าไฟล์จะพังหรือไม่จึงมีผลข้างเคียง (ดูข้อ 14)
  - [x] **Markdown (14 ธันวาคม 2026)** toolkit อ่าน Markdown ด้วย `markdown::to_mdast` ใน background task ของหน้าต่างโดยไม่จับ panic เมื่อวัดกับ markdown 1.0.0 บน stack 2 MB พบว่า `"- ```\n1."` ทำให้ panic ส่วน `>` 30,000 ตัว หรือ `1. ` 10,000 ตัวติดกัน (ไฟล์ 30 KB) ทำให้ stack overflow และ list ที่ซ้อน 3,000 ชั้นใช้เวลาอ่านเกิน 20 วินาที preview pane ส่งไฟล์ README ที่แค่คลิกเลือกเข้าไปที่ view นี้ **แก้แล้ว** ด้วย `rf_convert::md_guard` ซึ่งตรวจความลึกของการซ้อน (ไม่เกิน 100) และอ่านหนึ่งรอบใน thread ของตัวเองก่อน ถ้าไม่ผ่านจะแสดงเป็น code block ใช้ทั้งใน preview pane, DirectLook (ย้ายการอ่านไป background แล้ว เพราะไฟล์ 2 MB ใช้เวลาตรวจราว 2 วินาที) และ document viewer ส่วน email escape ทุกเครื่องหมายอยู่แล้ว มี test ยืนยัน **ยังไม่ได้ลองบนหน้าต่างจริง**
  - ตัว viewer อื่น (ตรวจ 14 ธันวาคม 2026)
    - [x] `archive.rs` fuzz ด้วย zip, 7z, tar, tar.gz และ tar.zst ที่ถูกแก้ byte (เน้นส่วน header ทั้งสองปลาย) หรือถูกตัด รูปแบบละ 1,000 ครั้ง แล้วแสดงรายการ ไม่พบ panic (`fuzz_a_changed_archive_lists_without_a_panic`) ต่อมาเพิ่ม RAR 4 และ RAR 5 จาก `tests/data` และ image ISO 9660 (Joliet, Rock Ridge) กับ UDF ที่สร้างด้วย writer ของ hadris อย่างละ 500 ครั้ง (ลองเองไฟล์ละ 5,000 ครั้ง) ไม่พบ panic (`fuzz_a_changed_rar_or_image_lists_without_a_panic`)
    - [x] `csv.rs` **พบว่า** จำนวนคอลัมน์ไม่มีเพดาน ไฟล์ comma ล้วนขนาด 16 MB ได้ 16.7 ล้านคอลัมน์ (parse ใช้ 250 ms) และแต่ละแถวที่เห็นจะวาด cell ทุกคอลัมน์ ทำให้หน้าต่างค้าง **แก้แล้ว** เก็บไม่เกิน 500 คอลัมน์ ที่เหลือแสดงเป็นจำนวน ยังไม่ได้ลองบนหน้าต่างจริง
    - [x] `csv.rs` อ่านและ parse ไฟล์ได้ถึง 16 MB บน UI thread ใน `prepare` **ย้ายไป background แล้ว** แบบ document viewer แสดง "Açılıyor…" ระหว่างรอ ยังไม่ได้ลองบนหน้าต่างจริง
    - [x] `image.rs` ถอดรหัสผ่าน WIC พร้อม scaler (`MAX_SIDE` 8192) จึงไม่ถอดรูปใหญ่เต็มขนาด และ SVG มี `catch_unwind` อยู่แล้ว (อ่านโค้ด ไม่ได้ fuzz) ส่วนบั๊กใน codec ของ WIC เป็นของ Windows
    - [x] `video.rs` การถอดเฟรมของ rf-player ทำใน thread ของตัวเอง (`player-video`, `player-clock`) แต่การเปิดไฟล์ (`open_media`) ทำใน background task ของ GPUI ซึ่ง panic จะปิดแอป
      - FilmCraft: fuzz ไฟล์ MP4, MKV, MOV 2 ไฟล์ และ MP3 จาก test data ของ rf-player เปิด อ่านเฟรมแรก และอ่านเสียง ไฟล์ละ 300 ครั้งใน CI (ลองเองรวม 15,000 ครั้งใน debug) ไม่พบ panic
      - rustdecoder (`rd_video::probe` ถูกเรียกเมื่อ FilmCraft เปิดไม่ได้ แม้ไม่ได้เปิดใช้ rustdecoder): fuzz index ของ MP4, MOV และ Matroska ไฟล์ละ 3,000 ครั้ง ไม่พบ panic แต่ **พบว่า** `read_sample` จองบัฟเฟอร์ตามขนาดที่ตาราง `stsz` บอกก่อนอ่าน ไฟล์ MOV 25 KB ที่แก้ขนาดเป็น 0xFFFFFFFF ทำให้จอง 4 GB ทุกครั้งที่อ่านเฟรมนั้น ถ้าหน่วยความจำไม่พอโปรเซสจะจบ **แก้แล้ว** จองไม่เกิน 64 MB แล้วขยายตาม byte ที่มีจริง
      - test ของ rustdecoder ที่ใช้ ffmpeg (dnx, mxf, prores, gpu_mpeg2 รวม 8 ตัว) ล้มบนเครื่องนี้ทั้งก่อนและหลังแก้ เพราะ ffmpeg ไม่รับชื่อไฟล์ชั่วคราวที่มี `ThreadId(n)` ไม่เกี่ยวกับงานนี้
    - [x] `font.rs` fuzz การอ่านชื่อด้วยฟอนต์ของ Windows (Arial, Segoe UI, Cambria แบบ collection) ไฟล์ละ 3,000 ครั้ง (ลองเอง 60,000) **พบว่า** ttf-parser 0.25 เดินตาราง table directory ด้วย index 16 bit ที่เกินตัวสุดท้าย ฟอนต์ที่บอกว่ามี 65,535 table panic ใน debug build (release วนกลับแล้วหยุด) **แก้แล้ว** ไม่อ่านฟอนต์แบบนั้น และย้ายการอ่านไฟล์ (สูงสุด 256 MB) ไป background ส่วน `add_fonts` (DirectWrite) ยังอยู่บน UI thread เพราะต้องใช้ `cx` และเป็นโค้ดของ Windows
    - [x] `email.rs` `mail_parser` อ่าน email ขนาด 31 MB ใช้ 434 ms บน UI thread **ย้ายไป background แล้ว** ยังไม่ได้ fuzz `mail_parser` (crate ภายนอก)
    - [x] `info.rs` (ทำงานใน background อยู่แล้ว)
      - package แอป (`apppkg`): **พบว่า** string pool ใน manifest ของ APK ให้ทุก entry ชี้ string ยาวตัวเดียวกันได้ pool 320 KB สร้างสำเนา 2 GB ใน 7 วินาที **แก้แล้ว** ด้วยงบไม่เกิน 3 เท่าของขนาด pool และ fuzz manifest, vector icon, resource table, binary plist และ XML plist 5,000 ครั้ง (ลองเอง 30,000) **พบว่า** binary plist บวก offset จากไฟล์โดยไม่ตรวจ **แก้แล้ว**
      - ELF: fuzz 20,000 ครั้ง **พบ** การบวก offset จากไฟล์ 4 จุดที่ overflow **แก้แล้ว**
      - PE อ่านแค่ offset 32 bit (ไม่ overflow บน 64 bit) ส่วนข้อมูล version และ certificate ใช้ API ของ Windows
    - [x] ตัวอ่านเอกสาร `rf_win::docs` (ตัวที่ preview ใช้): fuzz SQLite, crash dump, prefetch, RTF และ sheet ของ Excel อย่างละ 2,000 ครั้ง (ลองเอง 20,000) ไม่พบ panic แต่จากการอ่านโค้ด **พบว่า** การแปลงชื่อ cell ของ Excel เป็นเลขคอลัมน์ overflow ได้เมื่อชื่อยาว 14 ตัวอักษรขึ้นไป **แก้แล้ว**
    - [x] `pdf.rs` ใช้เครื่องมือ PDF ของ Windows ใน worker thread ไม่ใช่โค้ดของเรา **ย้ายไป helper แล้ว** (T2 viewer, T3 thumbnail)
    - ส่วนที่ทำไม่ได้ด้วย fuzz ใน test: DirectWrite (ฟอนต์), WIC (รูป) และ Windows.Data.Pdf ทำงานในโปรเซสหลัก ถ้าต้องกันบั๊กของ Windows เองต้องย้ายไป helper process ซึ่งเป็นงานใหญ่
      - **แบ่งเป็น task แล้ว (16 ธันวาคม 2026)** แผนและสถานะอยู่ใน [look-helper-progress.th.md](look-helper-progress.th.md)
  - [x] **ลองบนหน้าต่างจริง (14 ธันวาคม 2026, Windows 11 26300, release build, จอ 150%)** เปิดไฟล์ทดสอบ 11 ไฟล์ที่สร้างเอง (Markdown ที่ซ้อนลึกและที่ทำให้ panic, CSV ที่เป็น comma ล้วน 4 MB, APK ที่ string pool ชี้ซ้ำ, MOV ที่ขนาดเฟรมเป็น 0xFFFFFFFF, ฟอนต์ที่บอกว่ามี 65,535 table, xlsx ที่ชื่อ cell ยาว, ELF ที่ offset ล้น, email 31 MB และ PDF 3 หน้า) ทีละไฟล์ทั้งใน preview pane (`/select,`) และ DirectLook (`--look`) ด้วยโปรไฟล์และ instance ของ DirectLook ที่แยกจากของผู้ใช้ ทุกไฟล์เปิดได้ แอปไม่ปิด และหน้าต่างวาดผลภายใน 8 วินาที หน่วยความจำสูงสุดของ DirectLook อยู่ที่ 81 ถึง 155 MB ยกเว้น email
    - [x] **พบว่า** email 31 MB ทำให้ DirectLook ใช้หน่วยความจำสูงสุด 1,221 MB (ไฟล์อื่นไม่เกิน 155 MB) ส่วน preview pane แสดงแค่ไอคอนของ email จึงไม่เป็นปัญหา **สาเหตุ** เนื้อความทั้งหมดถูกส่งให้ selectable text ของ toolkit ซึ่งจัดวางทั้งก้อนในครั้งเดียว และยังคัดลอก 31 MB ทุกครั้งที่วาด **แก้แล้ว** วาดแค่ 256 KB แรก (ตัดที่ท้ายบรรทัด) เก็บเป็น `SharedString` และบอกว่าเหลืออีกเท่าไร วัดใหม่ได้สูงสุด 145 MB ยังไม่ได้เลื่อนลงไปดูข้อความท้ายเนื้อความบนหน้าต่างจริง
    - PDF ใน preview pane ใช้ preview handler ที่ Windows ให้มาสำหรับ `.pdf` บนเครื่องที่ลองคือของ Nitro PDF Pro 14 (Windows คืนตัวนี้ทั้งเมื่อถามด้วยนามสกุลและเมื่อถามจากตัวไฟล์แบบที่ shell ถาม) ซึ่งแสดงหน้าแรกเต็มความกว้าง เห็นแค่ส่วนบนของหน้า มีแถบเครื่องมือของตัวเองด้านล่าง และมีแถบสีเทาอ่อนกว้าง 16 px ทางขวาที่เป็น scrollbar ของมันเอง เมื่อเปิด handler ตัวเดียวกันใน host เปล่าที่เขียนแยก (หน้าต่างธรรมดา สร้าง handler นอกโปรเซสแบบเดียวกับ Explorer) ได้ภาพเหมือนกัน ตำแหน่งและขนาดหน้าต่างของ handler ตรงกับกรอบของ pane และ DPI ของทุกหน้าต่างตรงกัน (144) จึงไม่ใช่การวางหรือ DPI ของเรา

### P2 · ลดความเสียหายเมื่อมีบางอย่างหลุด

- [x] **4. ตัวเลือกป้องกันในไฟล์ exe และ DLL**
  - วัดก่อนด้วย `dumpbin /headers /loadconfig` บน release build ของ x64 และ ARM64 ว่าแต่ละไฟล์มี ASLR (high entropy), DEP, CFG และ CET shadow stack หรือไม่ บันทึกผลลงในแผนนี้
  - ถ้ายังไม่มี ให้ลองเพิ่ม `-C control-flow-guard` และ `/CETCOMPAT` (ใช้เฉพาะ x64 ผ่าน `cfg` ของ target) ใน `.cargo/config.toml` แล้ววัดขนาดไฟล์และเวลาเปิดโปรแกรมเทียบกับก่อนเพิ่ม
  - `rusty_explorer_dialog.dll` ถูกโหลดเข้าโปรแกรมที่เปิด CFG หรือ CET อยู่แล้ว จึงต้องลองเปิด Open/Save จากโปรแกรมเหล่านั้นด้วย
  - **เกณฑ์รับงาน** มีตารางผลวัดก่อนและหลัง release build ของทั้งสอง architecture ผ่าน CI และลองรันบนหน้าต่างจริงแล้ว
  - **ผล (14 ธันวาคม 2026, x64, Windows 11, Intel Core รุ่นที่ 13)** เพิ่ม `-C control-flow-guard` ให้ทั้ง x64 และ ARM64 และ `/CETCOMPAT` ให้ x64 ใน `.cargo/config.toml` วัดด้วย `dumpbin /headers /loadconfig`

    | ไฟล์ | ก่อน: ASLR (high entropy) / DEP / CFG / CET | หลัง | ขนาดก่อน → หลัง (KB) |
    |---|---|---|---|
    | rusty-explorer.exe | มี / มี / ไม่มี / ไม่มี | มีครบ | 107,218 → 107,749 (+0.5%) |
    | directlook.exe | มี / มี / ไม่มี / ไม่มี | มีครบ | 60,428 → 60,529 (+0.2%) |
    | rusty-explorer-elevated.exe | มี / มี / ไม่มี / ไม่มี | มีครบ | 485 → 489 |
    | rusty-explorer-launcher.exe | มี / มี / ไม่มี / ไม่มี | มีครบ | 686 → 688 |
    | rusty-explorer-shellguard.exe | มี / มี / ไม่มี / ไม่มี | มีครบ | 612 → 618 |
    | rusty_explorer_dialog.dll | มี / มี / ไม่มี / ไม่มี | มีครบ | 492 → 588 (ไฟล์ก่อนอาจมาจาก build ที่เก่ากว่า จึงเทียบขนาดตรง ๆ ไม่ได้) |

    - `Get-ProcessMitigation` ของ rusty-explorer ที่รันอยู่: ก่อนแก้ shadow stack และ CFG เป็น OFF ทั้งคู่ หลังแก้เป็น ON ทั้งคู่
    - เวลาจนหน้าต่างแรกขึ้น (สลับรันตัวก่อนกับตัวหลังอย่างละ 7 ครั้ง): median 141 ms เท่ากัน
    - ไฟล์เสีย 10 ไฟล์ของข้อ 3 เปิดได้ทั้งใน preview pane และ DirectLook รวม `panic.md` ที่ panic แล้วถูกจับ จึงยืนยันว่า unwind ทำงานกับ shadow stack ได้ เมนูคลิกขวาที่สร้างในโปรเซสที่เปิด CET ได้ 114 บรรทัดเท่าเดิมทุกบรรทัด รวม shell extension ของบุคคลที่สาม (ซึ่งไม่ได้ CETCOMPAT จึงรันในโหมด compatibility ของ Windows)
    - rusty_explorer_dialog.dll ใน `examples/probe` ที่เปิดทั้ง CFG และ CET: Open, Save, Folder และ event sink ทั้งแบบ JetBrains และแบบธรรมดาตอบถูกหมด รวมตาราง vtable ที่ DLL คัดลอกเอง (`query_without_inspectable` ถูกเรียกผ่านการตรวจ CFG ของโปรแกรมเจ้าบ้าน)
    - standard library มาแบบ build ไว้แล้วโดยไม่มี CFG การเรียกผ่าน pointer ภายใน std จึงไม่ถูกตรวจ ส่วนของเราและ C runtime ถูกตรวจ
    - **ยังไม่ได้ลอง** ARM64 จริง (CI แค่ build), Windows 10, CPU ที่ไม่มี CET และโปรแกรมจริงที่เปิด Open/Save ด้วย DLL ที่ลงทะเบียนแล้ว

- [x] **5. ลำดับการค้นหา DLL ของโปรแกรมหลัก** ตอนนี้มีแค่ `build.rs` ที่ใช้ `LOAD_LIBRARY_SEARCH_SYSTEM32` ส่วนตัวโปรแกรมยังไม่เรียก `SetDefaultDllDirectories`
  - เรียก `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)` ตั้งแต่ต้น `main` ของ `rusty-explorer`, `rf-launcher`, `rf-shellguard` และ `rf-elevate` (ตัว DLL ของ dialog ห้ามเรียก เพราะเป็นของโปรแกรมเจ้าบ้าน)
  - ไล่ดูทุกจุดที่ `LoadLibrary` ด้วยชื่ออย่างเดียว
  - **เกณฑ์รับงาน** วาง DLL ทดสอบชื่อเดียวกับ DLL ของระบบไว้ใน working directory แล้วต้องไม่ถูกโหลด และ shell extension ในเมนูคลิกขวายังทำงาน
  - **ผล (14 ธันวาคม 2026)** เพิ่ม `rf_win::dll_search::limit` (`SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)`) เรียกเป็นอย่างแรกใน `main` ของ rusty-explorer และ directlook ส่วน rusty-explorer-elevated, -launcher และ -shellguard ซึ่งไม่ได้ link rf-win เรียก API ตัวเดียวกันตรง ๆ ส่วน rf-dialog ไม่ได้เรียก
    - ลำดับเดิมของ Windows ค้นโฟลเดอร์ปัจจุบันและ PATH หลัง System32 จึงอันตรายกับ DLL ที่ Windows ไม่มี ไม่ใช่กับชื่อที่ซ้ำกับ DLL ของระบบ test (`rf-win/tests/dll_search.rs` ในโปรเซสของตัวเอง) จึงคัดลอก `version.dll` เป็นชื่อที่ Windows ไม่มีไว้ในโฟลเดอร์ปัจจุบัน **วัดได้ว่า** ก่อนเรียกโหลดได้ หลังเรียกโหลดไม่ได้ และ DLL ของระบบที่ไม่ใช่ KnownDLL (mpr, mfplat, powrprof, uxtheme) ยังโหลดด้วยชื่อได้
    - จุดที่ `LoadLibraryW` ด้วยชื่ออย่างเดียวในโค้ดเป็น DLL ของ Windows ทั้งหมด ไม่มีจุดไหนพึ่งโฟลเดอร์ปัจจุบันหรือ PATH
    - เมนูคลิกขวาของ PDF, CSV, โฟลเดอร์ และไฟล์ .py สร้างผ่าน `examples/menu_rows` ทั้งแบบมีและไม่มี limit ได้ 114 บรรทัดเท่ากันทุกบรรทัด รวม shell extension ของ 7-Zip, NanaZip, Git Extensions, Nitro และ Defender แต่ยังไม่ได้กดเลือกรายการของ extension จริง
    - preview pane (PDF และวิดีโอ), DirectLook และ `shellguard --check` ทำงานปกติ ส่วนตัว elevated และ launcher ยังไม่ได้รันจริง เพราะตัวแรกต้องใช้สิทธิ์ผู้ดูแล และตัวหลังจะไปเริ่ม Update.exe

- [x] **6. ทบทวน unsafe ในโค้ดที่รันในโปรแกรมอื่นหรือรันด้วยสิทธิ์สูง** มี `unsafe` ใน `rf-dialog` ประมาณ 134 จุด, `rf-shellguard` 67 และ `rf-elevate` 34 (นับคร่าว ๆ ด้วย grep)
  - ใน `rf-dialog` ทุกฟังก์ชันที่ Windows หรือ COM เรียกเข้ามาต้องไม่ให้ panic หลุดออกไป เพราะ panic ที่ข้าม FFI จะปิดโปรแกรมของผู้ใช้
  - ทุก `unsafe` block ต้องมีคอมเมนต์บอกว่าทำไมปลอดภัย (`// SAFETY:`)
  - **เกณฑ์รับงาน** รายการจุดที่ตรวจแล้วพร้อมผล ส่วนจุดที่ต้องแก้ให้แยกเป็น PR
  - **ผลตรวจ (14 ธันวาคม 2026, อ่านโค้ดทั้งสาม crate ยังไม่ได้ fuzz หรือรันกับโปรแกรมจริง)** นับใหม่ได้บรรทัดที่มี `unsafe` และคอมเมนต์ `SAFETY` ดังนี้ rf-dialog 134 กับ 2, rf-elevate 35 กับ 2, rf-shellguard 68 กับ 63

    | จุด | ผล | ทำอะไรต่อ |
    |---|---|---|
    | rf-dialog: method COM ทั้งหมด (~70 ตัวใน `Dialog`, `Relay`, `Factory`) และ `DllGetClassObject` | ไม่มี `catch_unwind` เลย panic ใดก็ตามจะข้าม FFI แล้ว Rust (1.81+) ปิดโปรแกรมเจ้าบ้านทันที | **ควรแก้ (PR แยก)** ครอบ `Show`, `CreateInstance` และ `DllGetClassObject` ด้วย `catch_unwind` แล้วคืน `E_FAIL` หรือ dialog ของ Windows ส่วน method ที่เหลือเป็นแค่การส่งต่อให้ dialog จริง |
    | rf-dialog: `RefCell<State>` (`borrow` 22 จุด, `borrow_mut` 21 จุด) | ทุกจุดคืน borrow ก่อนเรียก Shell, sink ของแอป หรือ `ipc::pick` ที่ pump message (แก้ไปแล้วใน issue 1126) ส่วน `x = shell_call()` ใน `SetDefaultFolder`/`SetFolder` ปลอดภัยเพราะ Rust ประเมินด้านขวาก่อน | ไม่ต้องแก้ แต่ถ้ามีจุดใหม่ที่ถือ borrow ข้ามการเรียกออกไป จะ panic ในโปรแกรมเจ้าบ้าน |
    | rf-dialog: `resp.paths[0]` ใน `Show` | ตรวจ `is_empty()` ก่อนแล้ว | ไม่ต้องแก้ |
    | rf-dialog: `slice::from_raw_parts(specs, n)` และ `wstr` | เชื่อ pointer กับจำนวนที่แอปส่งมา ตามสัญญาเดียวกับ dialog ของ Windows | ไม่ต้องแก้ |
    | rf-dialog: ตาราง vtable ที่คัดลอกใน `make` และ `query_without_inspectable` | อ่าน slot ตามจำนวนที่ได้จาก `size_of` ของ vtable ของ windows-rs และตาราง copy ถูก leak ไว้ตลอดอายุโปรเซส จึงไม่ชี้ไปหน่วยความจำที่คืนแล้ว | ไม่ต้องแก้ แต่ต้องตรวจซ้ำเมื่อ CFG ถูกเปิด (ข้อ 4) เพราะเป็นการเรียกผ่าน pointer ที่เราเขียนเอง |
    | rf-dialog: `ipc.rs` | ขนาดคำตอบถูกจำกัด 16 MB, `buf[..n]` ใช้ค่าที่ Windows คืนซึ่งไม่เกินขนาด buffer, I/O ที่ค้างถูกยกเลิกและรอจบก่อนคืน buffer (`abandon`), ตรวจว่าปลายท่อเป็น rusty-explorer | ไม่ต้องแก้ |
    | rf-dialog: `proto.rs` (`glob`, `matches`, `folder_label_from`) | index ทุกจุดตรวจขอบเขตก่อน | ไม่ต้องแก้ |
    | rf-elevate: `serve` เธรดจับเวลาว่าง `started.elapsed() - last` | `last` ถูกเขียนจากอีกเธรดหลังเธรดนี้อ่านเวลาได้ ค่าจึงลบเกินศูนย์ได้ release build ไม่ตรวจ overflow ผลลัพธ์จึงวนเป็นค่ามหาศาล ตัวช่วยจะปิดตัวเองกลางคำขอ `version` ส่วน debug build จะ panic ในเธรดนั้นแล้วไม่ปิดตัวเมื่อว่างอีก หน้าต่างเวลาสั้นมาก แต่เกิดได้จริง | **แก้ (PR แยก)** ใช้ `saturating_sub` |
    | rf-elevate: `user_sid` อ่าน `TOKEN_USER` จาก `Vec<u8>` | `Vec<u8>` ขอ alignment 1 แต่ `TOKEN_USER` ต้องการ 8 การสร้าง reference ที่ไม่ตรง alignment เป็น UB ตามกฎของ Rust แม้ heap ของ Windows จะคืน 16 byte ในทางปฏิบัติ | **แก้ (PR แยก)** ใช้ buffer ที่เป็น `u64` |
    | rf-elevate: `read_line`, `PipeIo`, `server_image`, `program_files`, `is_fixed_ntfs` | อ่านไม่เกินขนาด buffer และไม่เกิน 4 KB ต่อบรรทัด ส่วน `mft` ถูกครอบด้วย `catch_unwind` แล้ว | ไม่ต้องแก้ |
    | rf-elevate: client ที่ต่อท่อแล้วไม่ส่งอะไร | `ReadFile` แบบ synchronous จะค้าง ตัวช่วยตอบคำขออื่นไม่ได้ แต่เธรดจับเวลาว่างยังปิดโปรเซสภายใน 1 นาที (ยกเว้นตอนอ่าน `mft`) ผู้เรียกต้องเป็นโปรแกรมของผู้ใช้คนเดียวกันอยู่แล้ว (ข้อ 7) | ไม่ต้องแก้ |
    | rf-shellguard: callback ทั้ง 5 ตัว (`hook_proc`, `hung_cb`, `on_ctrl`, `collect_cb`, `monitor_cb`) | มีคอมเมนต์ `SAFETY` ครบ ไม่มีจุดที่ panic ได้ `GetClassNameW` คืนไม่เกินขนาด buffer | ไม่ต้องแก้ |
    | คอมเมนต์ `SAFETY` | rf-shellguard มีเกือบครบ ส่วน rf-dialog และ rf-elevate แทบไม่มี | **PR แยก** เพิ่มคอมเมนต์อย่างเดียว ไม่เปลี่ยนโค้ด ทีละ crate |

    - **ทำแล้ว (14 ธันวาคม 2026)** คอมเมนต์ `SAFETY` ครบทุก `unsafe` block นอก test ของ rf-elevate (31 จุด) และ rf-dialog (`lib.rs` และ `ipc.rs` รวม ~100 จุด) เปลี่ยนแค่คอมเมนต์ ส่วน method ที่ส่งต่อให้ dialog ของ Windows ตรง ๆ ใช้ข้อความเดียวกันว่าส่งต่อด้วย argument ของแอปภายใต้สัญญาเดียวกัน

- [x] **7. Threat model ของตัวช่วยสิทธิ์ผู้ดูแลเมื่อถูกเรียกจากโปรแกรมอื่นของผู้ใช้** ฝั่งแอปตรวจว่าปลายทางเป็นตัวช่วยจริง แต่ฝั่งตัวช่วยไม่ได้ตรวจว่าผู้เรียกคือใคร เมื่อเปิดสวิตช์แล้ว โปรแกรมใดก็ได้ของผู้ใช้คนเดียวกันจึงส่งคำขอได้
  - ไล่ดูคำขอทุกชนิดใน `Request::parse` ว่าถ้าโปรแกรมที่ไม่น่าไว้ใจในบัญชีผู้ใช้ส่งมา จะได้อะไรที่ปกติต้องใช้สิทธิ์ผู้ดูแล เช่น `mft <letter>` จะเปิดเผยชื่อไฟล์ของผู้ใช้อื่นหรือไม่
  - ถ้ามีคำขอที่ให้มากเกินไป ทางเลือกคือจำกัดผลลัพธ์ หรือตรวจ image path ของ client ผ่าน `GetNamedPipeClientProcessId` (ช่วยได้บางส่วน เพราะโปรแกรมของผู้ใช้ inject เข้าแอปได้อยู่แล้ว ต้องเขียนข้อจำกัดนี้ไว้)
  - **เกณฑ์รับงาน** มีตารางคำขอ × สิ่งที่ผู้เรียกได้ × ความเห็น เพิ่มไว้ในเอกสารของ `rf-elevate` และ test ของ `Request::parse` สำหรับ input ที่ไม่ถูกต้อง
  - **ผลตรวจ (14 ธันวาคม 2026, อ่านโค้ด ยังไม่ได้ลองบนเครื่อง)**

    | คำขอหรือช่องทาง | ผู้เรียกที่ไม่น่าไว้ใจได้อะไร | ความเห็น |
    |---|---|---|
    | `version` | เวอร์ชันของตัวช่วย และรู้ว่ามีสิทธิ์ผู้ดูแลจริงหรือไม่ | ไม่มีผลเสีย |
    | `mft <ไดรฟ์>` | ชื่อ ขนาด และโฟลเดอร์ของทุกไฟล์บนไดรฟ์ NTFS ภายในเครื่อง รวมโฟลเดอร์ที่ผู้ใช้เปิดเองไม่ได้ เช่น โปรไฟล์ของผู้ใช้อื่น | เป็นความตั้งใจของ Disk usage ได้แค่ชื่อและขนาด อ่านเนื้อไฟล์ไม่ได้ ผู้เรียกต้องเป็นโปรแกรมของผู้ใช้คนเดียวกันในระดับ medium และ UAC ไม่ใช่ security boundary ตามที่ Microsoft กำหนด จึงยอมรับความเสี่ยงนี้ ถ้าจะตรวจ client ด้วย `GetNamedPipeClientProcessId` ก็ช่วยได้น้อย เพราะโปรแกรมของผู้ใช้ inject เข้า rusty-explorer.exe ได้อยู่แล้ว |
    | ตัว pipe | label `ME` ทำให้โปรเซส low integrity และ AppContainer เขียนไม่ได้ `REJECT_REMOTE_CLIENTS` กันผู้เรียกจากเครื่องอื่น และบรรทัดคำขอจำกัดที่ 4096 byte | ปลอดภัย |
    | การจับ pipe ค้างไว้ | ตัวช่วยรับได้ทีละ client และอ่านแบบไม่มี timeout ถ้ามีใครเชื่อมต่อแล้วไม่ส่งอะไร ตัวช่วยจะค้าง | กู้คืนเองเพราะตัวช่วยปิดตัวเมื่อว่าง 60 วินาที (`IDLE_EXIT_MS`) แล้วแอปเรียก task ขึ้นมาใหม่ ผลจึงเป็นแค่ฟีเจอร์ช้าลง โดยผู้ใช้คนเดียวกันเป็นคนทำ |
    | NTFS ที่ถูกดัดแปลง | `mft` อ่านทุกไดรฟ์ที่เป็น `DRIVE_FIXED` และ NTFS ซึ่งรวม HDD หรือ SSD แบบ USB บางรุ่นด้วย ตัว parse (`crates/rf-win/src/mft.rs`) ไม่มี `unsafe` และตรวจขอบเขตทุกจุด แต่ขนาดหน่วยความจำที่จองมาจากค่าบนดิสก์ตรง ๆ คือ `total = mft.size / record_size` แล้วจอง `vec![Entry; total]` และใน `Table::add` ค่า `base` ของ extension record สั่ง `resize` ได้ถึง `u32::MAX` | **ต้องแก้** ดิสก์ที่ดัดแปลงทำให้ตัวช่วยจองหน่วยความจำมหาศาลแล้วปิดตัว (abort) ได้ เป็น DoS ไม่ใช่การรันโค้ด เพราะ Rust ส่วนนี้ไม่มี `unsafe` **แก้แล้ว** (`fix/mft-allocation`) ด้วยวิธีที่ไม่ต้องใช้ขนาดของ volume คือตารางจะมี entry เฉพาะ record ที่อ่านจากดิสก์ได้จริง ถ้า extension record ชี้ไปหา base ที่ไม่ได้อ่านจะถูกข้าม และ piece แบบ sparse ในตาราง MFT ถือเป็นจุดจบ หน่วยความจำจึงเพิ่มตามจำนวน byte ที่อ่านจริง ส่วนนี้ยังไม่ได้ลองกับไดรฟ์จริง |

    test ของ `Request::parse` ที่มีอยู่ครอบคลุม input ที่ไม่ถูกต้องครบแล้ว (`a_request_is_taken_only_when_known_exactly`, `the_file_table_request_takes_one_capital_drive_letter_and_nothing_else`) จึงไม่ต้องเพิ่ม

### P3 · ห่วงโซ่การส่งมอบ

- [x] **8. ลงลายเซ็น manifest ของ add-on** `addons.json` ดึงจาก `raw.githubusercontent.com` ของ `main` โดยไม่มีลายเซ็น ใครที่แก้ไฟล์นี้ได้ก็เปลี่ยนทั้ง URL และ SHA-256 ได้ และ URL ของไฟล์ยังรับ `http://`
  - ลงลายเซ็น Ed25519 ให้ manifest ด้วยกุญแจเดียวกับ release หรือกุญแจแยก แล้วตรวจแบบเดียวกับ `release_check.rs` และปฏิเสธ `http://`
  - **เกณฑ์รับงาน** test ที่แก้ manifest 1 byte แล้วต้องถูกปฏิเสธ add-on ที่ติดตั้งอยู่แล้วยังทำงาน
  - **ผล (14 ธันวาคม 2026)** `fetch_manifest` อ่าน `addons.json.sig` คู่กับรายการ แล้วตรวจด้วย `parse_signed` โดยใช้กุญแจ release (`assets/release-key.der`) จึงไม่ต้องดูแลกุญแจใหม่ รายการที่ลายเซ็นไม่ผ่านจะไม่ถูกอ่าน และทุก URL ในรายการต้องขึ้นต้นด้วย `https://` (ปฏิเสธ `http://`, path ในเครื่อง, share และ `file://` ด้วย เพราะ `download` อ่าน path ตรง ๆ)
    - test: แก้รายการทีละ byte ครบทุกตำแหน่งแล้วถูกปฏิเสธทั้งหมด รวมถึงลายเซ็นที่ถูกแก้ ไม่มีลายเซ็น และกุญแจอื่น ส่วนรายการที่ลงลายเซ็นถูกต้องแต่มี URL ที่ไม่ใช่ https ก็ถูกปฏิเสธ
    - add-on ที่ติดตั้งแล้วไม่ได้อ่านรายการ (`installed`, `program` อ่านแค่ `installed.json`) จึงไม่กระทบ
    - **ยังค้าง** add-on ปิดอยู่ในรุ่นนี้ (`ENABLED = false`) และ `addons.json` ยังว่าง ถ้าจะเปิดใช้ ผู้ถือกุญแจส่วนตัวต้องลงลายเซ็นรายการทุกครั้งที่แก้ (`openssl pkeyutl -sign -inkey <key> -rawin -in addons.json -out addons.json.sig`) ทางทดสอบใช้ `RUSTY_EXPLORER_ADDONS_KEY` ชี้กุญแจสาธารณะของตัวเองได้ ยังไม่ได้ลองดึงรายการจริงผ่านเครือข่าย เพราะ add-on ปิดอยู่

- [x] **9. หลักฐานว่า workflow เป็นผู้ build ไฟล์ที่ลงลายเซ็น** release_check.rs เขียนไว้เองว่ายังพิสูจน์ส่วนนี้ไม่ได้
  - เพิ่ม `actions/attest-build-provenance` (pin SHA) ให้ Setup.exe ใน `fork-release.yml` และเขียนวิธีตรวจด้วย `gh attestation verify` ไว้ใน SECURITY.md
  - **เกณฑ์รับงาน** release ทดลองบน tag ทดสอบมี attestation และตรวจผ่าน
  - **ทำแล้ว (14 ธันวาคม 2026)** job `build` ของ `fork-release.yml` มีขั้น `actions/attest-build-provenance` (pin ที่ v4.2.2, `4d101475`) ให้ Setup.exe และ Portable.zip ของทั้งสอง architecture โดยให้สิทธิ์ `id-token: write` และ `attestations: write` เฉพาะ job นี้ ส่วน SECURITY.md มีหัวข้อ "Checking a download" (ทั้ง `gh attestation verify` และการตรวจลายเซ็นด้วย openssl) และ release note บอกวิธีตรวจ
    - **ลองด้วย workflow ชั่วคราว** branch ทดสอบที่มี workflow เล็ก ๆ ใช้ action ตัวเดียวกัน (pin เดียวกัน) และสิทธิ์เดียวกัน กับไฟล์ชื่อแบบ Setup.exe สร้าง attestation ได้ (บันทึกใน Rekor) แล้ว `gh attestation verify` ผ่านทั้งใน job และบนเครื่องนี้ โดยระบุ workflow, branch, commit และ runner ของ GitHub ส่วนไฟล์ที่ถูกแก้ 1 byte ไม่มี attestation จึงไม่ผ่าน ลบ branch ทดสอบแล้ว (record ของ attestation ยังอยู่ใน repo แต่ไม่ผ่านเมื่อระบุ workflow ของ release)
    - **พบระหว่างลอง** ถ้าไม่ใส่ `--signer-workflow` ไฟล์ที่ workflow ใดก็ได้ใน repo สร้าง attestation ไว้ก็ผ่าน (ไฟล์ทดสอบผ่าน) เมื่อระบุ `fork-release.yml` ไฟล์ทดสอบไม่ผ่าน คำสั่งใน SECURITY.md, release note และคอมเมนต์ใน workflow จึงใส่ `--signer-workflow` ด้วย
    - **ยังไม่ได้ตรวจกับ release จริง** `fork-release.yml` รันเฉพาะ tag ที่ตรงกับเวอร์ชันของ rf-app จึงยังไม่ติ๊ก จนกว่า Setup.exe ของ release ถัดไปจะตรวจผ่านด้วยคำสั่งใน SECURITY.md
  - **ตรวจกับ release จริงแล้ว (16 ธันวาคม 2026)** ดาวน์โหลดไฟล์ทั้ง 12 ไฟล์ของ v1.2.4 จาก GitHub แล้ว Setup.exe และ Portable.zip ทั้ง x64 และ ARM64 ผ่าน `gh attestation verify <file> --repo Vatthanachai/rusty-explorer --signer-workflow Vatthanachai/rusty-explorer/.github/workflows/fork-release.yml` ครบทั้ง 4 ไฟล์ และตรงกับ `.sha256` ของตัวเอง ส่วน `.sha256` ทุกไฟล์ผ่านการตรวจลายเซ็นด้วย `crates/rf-app/assets/release-key.der` ส่วน `.sha256` ที่ถูกแก้ 1 ตัวอักษรไม่ผ่าน exe ใน Portable.zip ของ x64 เป็นเวอร์ชัน 1.2.4 ทุกตัว ยกเว้น `Update.exe` ซึ่งเป็นของ Velopack (1.2.161) ยังไม่ได้ติดตั้ง Setup.exe จริง

- [ ] **10. Authenticode** installer และ exe ยังไม่ได้ลงลายเซ็น จึงเจอ SmartScreen และ Windows ใช้ชื่อผู้เผยแพร่ตัดสินไม่ได้
  - เป็นการตัดสินใจเรื่องค่าใช้จ่ายของเจ้าของโปรเจกต์ (Azure Trusted Signing, ใบรับรอง OV หรือ SignPath สำหรับโอเพนซอร์ส) จึงยังไม่ใช่งานเขียนโค้ด ให้ตัดสินใจก่อนแล้วค่อยเพิ่มขั้นตอนใน `fork-release.yml`
  - **พักไว้ก่อน (14 ธันวาคม 2026)** เจ้าของโปรเจกต์ตัดสินใจยังไม่ลงลายเซ็น Authenticode เพราะโปรเจกต์ยังไม่มีรายได้ ระหว่างนี้ผู้ใช้ตรวจไฟล์ได้ด้วยลายเซ็น Ed25519 ของ `.sha256` และ attestation (ข้อ 9, SECURITY.md) ให้กลับมาพิจารณาเมื่อมีรายได้หรือได้ทางเลือกที่ไม่มีค่าใช้จ่ายสำหรับโอเพนซอร์ส

### งานต่อเนื่อง

- [x] **11. รายการตรวจสำหรับ PR ที่แตะ attack surface** เพิ่มหัวข้อสั้น ๆ ใน CONTRIBUTING.md ว่า PR ที่รับข้อมูลจากภายนอก (ไฟล์, เครือข่าย, pipe, settings) ต้องมี test ของ input ที่เสีย และห้าม `unwrap` กับข้อมูลนั้น
  - **ผล (14 ธันวาคม 2026)** เพิ่มหัวข้อ "Changes that read data from outside" ใน CONTRIBUTING.md (test ของ input ที่เสียพร้อมตัวอย่าง fuzz loop, ห้าม `unwrap`/`expect` และ index ที่ไม่ตรวจ, จำกัดขนาดก่อนจองหน่วยความจำ, ทำนอก UI thread) และบรรทัดชี้ไปหัวข้อนั้นใน AGENTS.md
- [ ] **12. ทบทวนแผนนี้ทุกรอบ release** อัปเดตสถานะของแต่ละข้อ และเพิ่มข้อใหม่จากรายงานทาง security advisory
  - **รอบ 1.2.4 (16 ธันวาคม 2026)** ไม่มี security advisory ของ repo และ `cargo deny check advisories` ผ่าน (รายการใน `ignore` ยังเป็นแค่ 2 crate ของข้อ 13) ไฟล์ของ release ตรวจผ่านครบ (ข้อ 9) ข้อ 3, 10 และ 13 สถานะเดิม พบงานใหม่ 2 ข้อคือข้อ 15 (CodeQL) และข้อ 16 (VirusTotal) ส่วน Dependabot alerts ปิดอยู่ใน repo จึงไม่มีข้อมูลจากทางนั้น
  - **รอบ 1.2.5 (18 ธันวาคม 2026)** ไม่มี security advisory ของ repo และไม่มี alert ของ CodeQL ที่เปิดอยู่ `cargo deny check advisories sources` ผ่านโดย `ignore` ว่างแล้ว (ข้อ 13 เสร็จ) release นี้มีแอป Mac (Apple silicon และ Intel ในไฟล์เดียว เป็น `.dmg` และ `.zip`) จาก job ใหม่ใน `fork-release.yml` ด้วย ดาวน์โหลดไฟล์ทั้ง 18 ไฟล์ของ v1.2.5 จาก GitHub แล้ว ไฟล์ทั้ง 6 (Setup.exe และ Portable.zip ของ x64 และ ARM64, `.dmg` และ `.zip` ของ Mac) ผ่าน `gh attestation verify` ที่ระบุ `--signer-workflow` และตรงกับ `.sha256` ของตัวเอง ส่วน `.sha256` ทั้ง 6 ไฟล์ผ่านการตรวจลายเซ็นด้วย `crates/rf-app/assets/release-key.der` แอปใน `.zip` ของ Mac เป็นเวอร์ชัน 1.2.5 สำหรับ macOS 26 ขึ้นไป และมีทั้ง arm64 และ x86_64 แอป Mac เซ็นแบบ ad-hoc ไม่ได้ notarize (ต้องมีบัญชี Apple Developer แบบเสียเงิน เหตุผลเดียวกับข้อ 10) ยังไม่ได้ติดตั้งไฟล์ใดบนเครื่องจริง ไม่มีงานใหม่จากรอบนี้ ส่วน Dependabot alerts ยังปิดอยู่
  - **รอบ 1.3.0-beta.1 (26 ธันวาคม 2026)** ไม่มี security advisory ของ repo และไม่มี alert ที่เปิดอยู่ของ Dependabot, CodeQL และ secret scanning แต่ CodeQL สแกนเฉพาะ `main` ซึ่งยังเป็น 1.2.5 โค้ด Linux จึงจะถูกสแกนเมื่อรุ่นนี้เข้า `main` พบว่า `deny.toml` ตรวจเฉพาะ crate ของ Windows และ CI ไม่ได้ตรวจ `crates/rf-mac/Cargo.lock` เมื่อตรวจครบทั้งสามระบบ Windows และ Linux ผ่าน ส่วนแอป Mac ใช้ `serde_json` 1.0.154 ที่มี RUSTSEC-2026-0649, 0650 และ 0659 (มีใน v1.2.5 ด้วย) แก้เป็น 1.0.157 เท่ากับ workspace หลักแล้ว และ CI ตรวจทั้งสามระบบกับ lockfile ทั้งสองไฟล์ ใน `rf-linux` ไล่ดูตัวอ่านข้อมูลจากภายนอก 10 module (เช่น metadata ของ GVfs, ไฟล์ล่าสุด, `.directory`, `.desktop`, PDF และโปรแกรมทำภาพย่อ) ด้วยการค้นคำ: ไม่มี `unwrap`, `expect` หรือ `panic!` นอกเทสต์ และ `unsafe` ทุกจุดใน crate มีคอมเมนต์ `SAFETY` ตัวอ่านของ Linux fuzz แล้วหลังออก (ดูข้อ 2) หลังออก: ไฟล์ทั้ง 10 (Setup.exe และ Portable.zip ของ x64 และ ARM64, `.dmg` และ `.zip` ของ Mac, AppImage และ `.tar.gz` ของ x86_64 และ aarch64) ตรงกับ `.sha256`, ลายเซ็นของ `.sha256` ผ่าน และผ่าน `gh attestation verify` ที่ระบุ `--signer-workflow` กับ tag ลองเปิดไฟล์ที่ปล่อยแล้ว: Portable.zip ของ Windows x64 และ AppImage กับ `.tar.gz` ของ x86_64 ใน VM Ubuntu ยังไม่ได้ลอง Setup.exe, ARM64, aarch64 และ Mac CodeQL ของ `main` แจ้งใหม่ 3 รายการในโค้ด Linux: รหัสผ่านตายตัวใน `smb.rs` อยู่ในเทสต์ และ log 2 จุดใน `single_instance.rs` เขียน path ของไฟล์ lock เจ้าของโปรเจกต์ให้ปิดทั้ง 3 รายการ (26 ธันวาคม 2026)
  - **รอบ 1.3.0-beta.2 (27 ธันวาคม 2026)** ไม่มี security advisory ของ repo และไม่มี alert ที่เปิดอยู่ของ Dependabot, CodeQL (สแกน `main` หลังออกแล้ว) และ secret scanning หลังออก: ไฟล์ทั้ง 10 ตรงกับ `.sha256`, ลายเซ็นของ `.sha256` ผ่าน และผ่าน `gh attestation verify` ที่ระบุ `--signer-workflow`, tag และ commit ลิงก์ดาวน์โหลดทั้ง 30 ลิงก์ตอบ 200 การอัปเดตจาก beta.1 ลองแล้วตามแผนช่องทางอัปเดต ยังไม่ได้ลอง Setup.exe, ARM64, aarch64 และ Mac
  - **รอบ 1.3.0 (27 ธันวาคม 2026)** ก่อนออก: ไม่มี security advisory ของ repo และไม่มี alert ที่เปิดอยู่ของ Dependabot, CodeQL และ secret scanning แต่ `cargo deny` พบ RUSTSEC-2026-0724 ใน `zbus` 5.19 (ข้อความ D-Bus ที่มี header field ที่ไม่รู้จักทำให้การเชื่อมต่อหลุด) ซึ่งยังไม่มีรุ่น 5.x ที่แก้ จึงใช้สำเนาใน `vendor/zbus` ที่ใส่ตัวแก้แล้ว แทนการใส่ `ignore` และมีเทสต์ใน `rf-linux` เพราะเป็นสำเนา `cargo deny` จะไม่แจ้ง advisory ของ `zbus` อีก ทุกรอบ release จึงต้องดู https://rustsec.org/packages/zbus.html เอง และเลิกใช้สำเนาเมื่อทำได้ตาม `vendor/zbus/VENDORED.md` (มี [แผนย้ายไป fork](zbus-fork-plan.th.md) ไว้ทำทีหลัง) หลังออก: ไฟล์ทั้ง 12 (เพิ่ม `.deb` ของ x86_64 และ aarch64) ตรงกับ `.sha256`, ลายเซ็นของ `.sha256` ผ่าน และผ่าน `gh attestation verify` ที่ระบุ `--signer-workflow` กับ tag ลิงก์ดาวน์โหลดทั้ง 36 ลิงก์ตอบ 200 ลองเปิดไฟล์ที่ปล่อยแล้ว: Portable.zip ของ Windows x64 (ไทยและฮีบรู) และใน VM Ubuntu 24.04 `.deb` ของ x86_64 (ติดตั้ง เปิด และถอน) กับ AppImage ที่อัปเดตตัวเองจาก beta.2 เป็น 1.3.0 ได้ ยังไม่ได้ลอง Setup.exe, ARM64, aarch64 และ Mac CodeQL ของ `main` แจ้งใหม่ 1 รายการ (38, `rust/access-invalid-pointer`) ใน `vendor/zbus/src/connection/socket/unix.rs` ซึ่งไฟล์นี้เหมือนต้นฉบับทุก byte pointer มาจาก `getpwuid_r` และตรวจ null ก่อนอ่าน จึงเป็นการแจ้งผิด เจ้าของโปรเจกต์ให้ปิดแล้ว (27 ธันวาคม 2026)
- [x] **13. เปลี่ยน crate ที่เลิกดูแลแล้ว** พบจากข้อ 1 (`cargo deny` วันที่ 14 ธันวาคม 2026) ตอนนี้ใส่ไว้ใน `ignore` ของ `deny.toml` พร้อมเหตุผล ทั้งสองตัวไม่มีช่องโหว่ที่รู้จัก ถ้าภายหลังมีช่องโหว่ advisory ใหม่จะทำให้ CI ไม่ผ่านเอง
  - `chrono` (RUSTSEC-2026-0543) ใช้ใน `rf-core`, `rf-win`, `rf-archive` และ `rf-app` ทางเลือกคือ `jiff` หรือ `time` แยกทำทีละ crate
  - `ttf-parser` (RUSTSEC-2026-0192) ใช้อ่านชื่อฟอนต์ใน `rf-app` และ `rf-convert` ทางเลือกคือ `skrifa`
  - ข้อนี้เพิ่ม dependency ใหม่ จึงต้องถามก่อน และเมื่อเปลี่ยนแล้วให้ลบรายการนั้นออกจาก `ignore`
  - **ผล `ttf-parser` (18 ธันวาคม 2026)** เจ้าของโปรเจกต์อนุมัติแล้ว `rf-app` (ชื่อฟอนต์ใน preview) และ `rf-convert` (ฟอนต์ใน PDF) เปลี่ยนมาใช้ `skrifa` 0.44 ซึ่งอยู่ใน `Cargo.lock` อยู่แล้ว (gpui ฝั่ง Linux ใช้) แต่ไม่เคยถูก build บน Windows และเอา RUSTSEC-2026-0192 ออกจาก `ignore` แล้ว ไฟล์ PDF จากเอกสารทดสอบที่สร้างด้วยโค้ดเดิมกับโค้ดใหม่ตรงกันทุก byte และ `skrifa` ไม่ panic กับฟอนต์ที่บอกว่ามี 65 535 table จึงเอาการตรวจที่เคยเขียนเพิ่มไว้ใน `font.rs` ออกได้ (fuzz test ยังผ่าน) ส่วน `ttf-parser` ยังอยู่ในไฟล์ที่ build ออกมา เพราะ gpui และ usvg ใช้อยู่ แต่ไม่ใช่ dependency ของโค้ดเราแล้ว
  - **ผล `chrono` ใน `rf-archive` (18 ธันวาคม 2026)** บน Windows ไม่ได้ใช้ `chrono` อยู่แล้ว (เวลา DOS ของ ZIP ผ่าน API ของ Windows) ใช้เฉพาะใน `mod portable` ของ macOS จึงเปลี่ยนเป็น `jiff` (เพิ่มใน `[workspace.dependencies]` แบบไม่เปิด feature เขตเวลา ให้แต่ละ crate เปิดเอง) เฉพาะ `cfg(not(windows))` ตรวจด้วยโปรเจกต์ทดลองที่เทียบกับโค้ด `chrono` เดิม 200 000 เวลา ไม่ต่างเลย และเวลาที่ซ้ำตอนปรับเวลาฤดูร้อนได้เวลาแรก ส่วนเวลาที่ถูกข้ามเป็น none เหมือนเดิม (เทียบด้วยเขตเวลา America/New_York) ยังไม่ได้ build บน Mac จริง และ `crates/rf-mac/Cargo.lock` ล้าสมัยอยู่ก่อนแล้ว (ยังเป็น 1.1.6) จึงไม่ได้แก้ในงานนี้ เหลือ `rf-core`, `rf-win` และ `rf-app`
  - **ผล `chrono` ใน `rf-core` และ `rf-win` (18 ธันวาคม 2026)** เจ้าของโปรเจกต์เลือกให้วันที่บน Windows ยังใช้กฎเขตเวลาของ Windows เอง (ตรงกับ Explorer และตามสวิตช์ "Adjust for daylight saving time automatically" กับ Windows Update) ไม่ใช่ tzdb ที่ฝังมากับ `jiff` จึงเพิ่ม `rf_core::localtime` ที่บน Windows ถาม offset จาก `GetTimeZoneInformationForYear` และ `SystemTimeToTzSpecificLocalTime` แบบเดียวกับที่ `chrono` ทำ (ราว 3 µs ต่อครั้งเท่าเดิม) ส่วน macOS ใช้เขตเวลาของ `jiff` ชนิดวันที่ใน `ical`, `format`, `organize`, `propcols` และ `rename` เปลี่ยนเป็นของ `jiff` พร้อมจุดที่เรียกใช้ใน `rf-win` (`datefmt.rs` ซึ่งเป็นที่เดียวที่ `rf-win` ใช้ `chrono` จึงเอาออกจาก `rf-win` ได้เลย) และปฏิทินใน Dock ของ `rf-app` ตรวจด้วย test ที่เทียบกฎของ Windows กับ IANA ของ 3 เขตเวลาที่มีเวลาฤดูร้อน (Pacific, GMT, AUS Eastern) ตลอดปี 2015–2026 ตรงกันทั้งหมด และโปรแกรมทดลองที่เทียบตัวอ่านวันที่ของ iCalendar ใหม่กับ `parse_from_str` ของ `chrono` 2 ล้านครั้ง ข้อความที่เขียนถูกรูปแบบ (8 หรือ 15 หลัก) อ่านได้ตรงกันทุกครั้ง ส่วนข้อความเสีย เช่นมีช่องว่างหรือหลักขาด ตอนนี้ไม่อ่านแล้ว ส่วนการบวกวันใน `ical` ใช้แบบ checked แทนแบบที่ panic ได้ ยังไม่ได้ลองบนหน้าต่างจริงและบน Mac จริง (`rf-core` ผ่าน `cargo check` สำหรับ `aarch64-apple-darwin`) เหลือ `rf-app`
  - **ผล `chrono` ใน `rf-app` (18 ธันวาคม 2026) ข้อ 13 เสร็จ** การจัดกลุ่มตามวัน สัปดาห์ เดือน และปีใน `folder_view.rs`, เวลาในชื่อไฟล์ที่วางจาก clipboard (`ops.rs`), เวลาใน `crash.log`, วันที่ build ในหน้า About และเวลาปัจจุบันของส่วนอื่นเปลี่ยนมาใช้ `rf_core::localtime` กับชนิดของ `jiff` การเทียบสัปดาห์ ISO เขียนเองเป็นคู่ (ปีของสัปดาห์, เลขสัปดาห์) และเพิ่ม test ช่วงข้ามปี (1 มกราคม 2027 อยู่ในสัปดาห์ที่ 53 ของ 2026) เอา `chrono` ออกจาก `[workspace.dependencies]` และเอา RUSTSEC-2026-0543 ออกจาก `ignore` แล้ว `cargo deny check advisories sources` ผ่าน เพราะ `chrono` ยังอยู่ในไฟล์ที่ build ออกมาผ่าน gpui, velopack และ syntect เท่านั้น ไม่ใช่ dependency ของโค้ดเรา (`unmaintained = "workspace"`) ยังไม่ได้ดูกลุ่มวันที่บนหน้าต่างจริง
- [x] **14. panic ที่ถูกจับได้ไม่ควรถอด Dock และคืน taskbar** พบระหว่างทำข้อ 3 panic hook ของ `rf-win/src/dock/system.rs` (`remove_registered_bar`) และ `taskbar_hide.rs` (`sweep_show_all`) ทำงานกับทุก panic รวมถึงตัวที่ `catch_unwind` จับได้ เช่นใน thumbnail store หรือตัวแปลงรูป หรือ thread ตรวจ Markdown ในข้อ 3 ผลคือไฟล์เสียไฟล์เดียวทำให้ Dock หลุดจาก appbar ได้ทั้งที่แอปยังทำงานอยู่ ควรทำแค่ตอนโปรเซสกำลังจะจบจริง เช่นตรวจว่าเป็น thread หลัก หรือย้ายไปไว้ใน handler ตอนปิดโปรแกรม ต้องวัดก่อนว่าเกิดจริงบนเครื่อง

  - **ผล (14 ธันวาคม 2026)** Dock ทำงานในโปรเซสของตัวเอง (`rustyfiles --dock`) และ hook ทั้งสองตัวติดตั้งเมื่อ Dock หรือการซ่อน taskbar เริ่มเท่านั้น panic จาก preview ของไฟล์ในหน้าต่างหลักจึงไม่ถึง hook นี้ ที่ถึงได้คือ panic ที่ถูกจับในโปรเซสของ Dock เอง เช่น thumbnail cache, SVG ของไอคอน, glass และตัวซ่อน taskbar test ที่ลงทะเบียน band ปลอมแล้วจับ panic ด้วย `catch_unwind` **ยืนยันว่า** band ถูกคืนให้ Explorer ทั้งที่ Dock ยังทำงานอยู่ **แก้แล้ว** ด้วย `rf_win::panic_net::catch_unwind` ซึ่งทำเครื่องหมาย thread ไว้ระหว่างที่รัน และ hook ทั้งสองข้ามการเก็บกวาดเมื่อ panic ถูกจับไว้ จุดที่ใช้ `catch_unwind` ใน rf-win และ `video_thumb_helper` เปลี่ยนมาใช้ตัวนี้ทั้งหมด panic ที่ไม่มีใครจับยังคืน band และ taskbar เหมือนเดิม (มี test) ยังไม่ได้ลองกับ Dock จริงบนหน้าจอ เพราะจะไปจอง band บนเดสก์ท็อปของผู้ใช้ และ panic ใน thread ที่ถูกรอด้วย `join` (เช่นตัวตรวจ Markdown) ยังไม่นับว่าถูกจับ แต่ตัวนั้นทำงานในหน้าต่างหลัก ไม่ใช่ใน Dock
- [x] **15. คัดแยก alert ของ CodeQL** พบจากข้อ 12 รอบ 1.2.4 CodeQL default setup เริ่มสแกน `main` วันที่ 15 ธันวาคม 2026 และเปิด alert ไว้ 34 รายการ ทั้งหมดอยู่ใน `rf-win`
  - `rust/cleartext-logging` 15 รายการ (`tray_wire/dump.rs` 11, `weather_location.rs` 2, `dock/startuser.rs` 1, `examples/weather_location_probe.rs` 1)
  - `rust/access-invalid-pointer` 11 รายการ (`sysstatus/wifi.rs` 5, `signature.rs` 2, `security.rs` 2, `credentials.rs` 1, `bench.rs` 1)
  - `rust/hard-coded-cryptographic-value` 8 รายการ ทั้งหมดอยู่ใน `sysstatus/wifi.rs`
  - **ผล (16 ธันวาคม 2026)** ดูครบทั้ง 34 รายการแล้ว ไม่มีรายการไหนต้องแก้โค้ด จึง dismiss บน GitHub พร้อมเหตุผลทุกรายการ
    - **used in tests (23 รายการ)** รหัสผ่านใน `wifi.rs` เป็นค่าใน test ของ `profile_xml` (`#[cfg(test)]`) ที่ `dump.rs` และ `weather_location.rs` เป็นข้อความของ `assert!` ใน test ที่ `dock/startuser.rs:207` เป็น `eprintln!` ใน `#[test]` ซึ่งพิมพ์แค่ขนาดรูปบัญชี และ `examples/weather_location_probe.rs` เป็นโปรแกรมตัวอย่างที่พิมพ์พิกัดที่เขียนไว้ในโค้ด ไม่ได้อยู่ในแอป
    - **false positive (11 รายการ)** CodeQL เห็น pointer ที่เริ่มเป็น `null_mut()` แต่ไม่รู้ว่า Windows API เขียนค่าให้ ทุกจุดตรวจผลของ API และตรวจ null ก่อนอ่าน แล้วคืนหน่วยความจำหลังใช้ ได้แก่ `wifi.rs` 5 จุด (จำนวนรายการมาจาก header ที่ Windows เขียน และ SSID กับ phy type ถูกจำกัดไม่ให้เกินขนาด array), `credentials.rs`, `security.rs` (ACE จาก `GetAce` อ่าน mask และ SID เฉพาะชนิด allow/deny ซึ่งมี layout แบบนี้แน่นอน), `signature.rs` (`decode_alloc` คืนเฉพาะ pointer ที่ไม่เป็น null) และ `bench.rs` (`bits` มาจาก `CreateDIBSection` ที่สำเร็จ และ bitmap อยู่ใน `Self` ตลอดอายุการใช้งาน)
    - alert ใหม่ที่ CodeQL เปิดหลังจากนี้ ให้ดูในการทบทวนแต่ละรอบ (ข้อ 12)
  - **เกณฑ์รับงาน** แต่ละรายการถูกแก้ หรือถูก dismiss บน GitHub พร้อมเหตุผล (false positive / used in tests) ไม่ปิดทั้งหมดในครั้งเดียวโดยไม่ได้ดู
- [ ] **16. สแกน release ที่ VirusTotal** พบจากข้อ 12 รอบ 1.2.4 `virustotal.yml` ไม่เคยรันเลย เพราะตัวที่เคยเรียกคือ `release.yml` เดิม ซึ่งถูกลบไปแล้ว ส่วน `fork-release.yml` ไม่ได้เรียก ตอนนี้ secret `VT_API_KEY` มีแล้ว (ตั้งเมื่อ 11 ธันวาคม 2026)
  - ให้ `fork-release.yml` เรียก `./.github/workflows/virustotal.yml` พร้อม `tag` หลัง publish
  - ลิงก์ Deployments หาไฟล์ที่ลงท้าย `win-Setup.exe` แต่ชื่อไฟล์จริงเป็น `…-win-x64-Setup.exe` จึงไปได้ไฟล์แรกแทน
  - เมื่อสแกนจริงแล้ว ให้ใส่ประโยคเรื่องผลสแกนกลับเข้า README
  - **เกณฑ์รับงาน** สั่งรันเองกับ `v1.2.4` แล้ว release note มีลิงก์ผลสแกนของทั้ง 4 ไฟล์
  - **พักไว้ก่อน (16 ธันวาคม 2026)** เจ้าของโปรเจกต์ตัดสินใจยังไม่เปิดใช้การสแกน VirusTotal ให้กลับมาทำเมื่อเจ้าของโปรเจกต์ยกขึ้นมาเอง
## วิธีทำงาน

- หนึ่งข้อต่อหนึ่ง branch (`fix/...` หรือ `feature/...`) และหนึ่ง PR ห้ามรวมการจัดรูปแบบโค้ด
- ลองบนหน้าต่างจริงด้วยโปรไฟล์แยก `RUSTY_EXPLORER_CONFIG_DIR=<โฟลเดอร์ว่าง>` และ `RUSTY_EXPLORER_MULTI_INSTANCE=1` ห้ามปิด `explorer.exe` และห้ามทดสอบด้วยสิทธิ์ผู้ดูแล ยกเว้นข้อ 7 ซึ่งต้องเปิดสวิตช์ผู้ดูแลในเครื่องทดสอบหรือ VM เท่านั้น
- ช่องโหว่จริงที่เจอระหว่างทำแผนนี้ ให้เปิด private security advisory ของ repo ก่อน ไม่เปิด issue สาธารณะ และแก้ใน branch ที่ยังไม่ push จนกว่าจะพร้อมออก release
- ใน PR ให้บอกว่ายังไม่ได้ลองอะไร เช่น Windows 10 หรือ ARM64 จริง
