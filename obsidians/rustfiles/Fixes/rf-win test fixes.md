---
tags: [rustyfiles, fix, tests, rf-win]
status: partly-merged
updated: 2026-12-10
---
# rf-win test fixes

> 2026-12-10 รอบสอง: #1818 และ #1820 merged เข้า upstream แล้ว (branch ลบแล้วทุกที่); #1819 ปิดเอง (ไม่รอ upstream) โค้ดรวมเข้า `develop` ของเราแล้ว — แก้ตาม review ใน `99a5c6c0` (เรียนตัวคูณแล้วเรนเดอร์ใหม่, เศษ 1–2 px ตัด/เติมขาวแทนการย่อ, +test `a_page_a_pixel_off_is_cut_or_padded_in_white_not_resampled`) โปรเซส test ที่ค้างหายแล้ว

พบตอนรัน `cargo test -p rf-app -p rf-win -p rf-core` ระหว่างทำ [[Shared thumbnail cache]] เครื่องนี้ตั้ง display scale **150 %** (AppliedDPI 144) แยกเป็น 3 branch จาก upstream `main` (`daa67609`) ตามกฎ PR เดียวต่อหนึ่งการเปลี่ยนแปลง push ขึ้น fork แล้ว **ยังไม่เปิด PR** — 2026-12-10 rebase ทั้งสามบน upstream `836cf5ff` (ไม่มี conflict) test ผ่าน เปลี่ยนชื่อ repo เป็น `Vatthanachai/rusty-explorer` แล้วสร้าง fork จริงชื่อ `Vatthanachai/rustyfiles` เปิด PR [#1818](https://github.com/gelenmedya/rustyfiles/pull/1818) (statepipe), [#1819](https://github.com/gelenmedya/rustyfiles/pull/1819) (pdf), [#1820](https://github.com/gelenmedya/rustyfiles/pull/1820) (island); `fix/pdf-render-width` แก้ test ใหม่ของ upstream `convert_documents::our_pdf_is_drawn_by_windows_and_split_into_page_pictures` ด้วย (ผ่าน `Pdf::render` เดียวกัน)

| ปัญหา | สาเหตุ | แก้ | branch |
|---|---|---|---|
| `statepipe::an_answer_goes_through` ค้าง + โปรแกรม test ไม่ปิด | `ask` อ่าน pipe จนจบ → รอตลอดถ้าอีกฝั่งต่ออยู่แต่ไม่เขียน/ไม่ปิด (สภาพที่โปรเซสกำลังปิดตัวทิ้งไว้) โปรเซสที่ติดแบบนี้ปิดไม่ได้และทิ้ง pipe แบบเดียวกันต่อให้รอบถัดไป test ยังใช้ชื่อ pipe จริงของผู้ใช้ | อ่านเฉพาะที่รออยู่ (`PeekNamedPipe`) เลิกรอหลัง 5 s (แอปตอบใน 2 s); test ใช้ pipe ของตัวเอง; +2 tests | `fix/statepipe-test-hang` `2f6f6b40` |
| `look::pdf::renders_a_page` (ได้ 560×280 แทน 400×200) | Windows.Data.Pdf คูณ `DestinationWidth` ตาม display scale (×1.4 ที่ 150 %) ไม่ว่า thread DPI แบบไหน → **บั๊กจริง**: viewer PDF และ thumbnail `.ai` ได้ภาพใหญ่กว่าที่ขอ ~2× พิกเซล | `ENGINE_SCALE` เรียนตัวคูณ ขอความกว้างหักล่วงหน้า (`width_to_ask`) ถ้าไม่ตรงก็ย่อ; +1 test | `fix/pdf-render-width` `dde917d3` |
| `dock::island::a_popup_made_from_a_framed_window_has_no_frame_left` (×1.5) | โปรแกรม test ไม่ DPI-aware แต่แอป aware; `DWMWA_EXTENDED_FRAME_BOUNDS` ไม่ถูก virtualize | สร้างหน้าต่างใน thread per-monitor-aware v2 (test only) | `fix/island-test-dpi` `248a0560` |
| `desktop::the_gate_lets_one_job_in...` ไม่ผ่านตอนเครื่องหนัก | shell thread (`sta`) ใช้ร่วมทั้ง crate | upstream แก้แล้ว `ebf181b5` — ไม่ทำซ้ำ | — |

รวมสามตัวบน upstream `main`: rf-win **2625 ผ่าน 0 ไม่ผ่าน** สองรอบ โปรแกรมปิดตัวปกติใน ~15 s

## ข้อควรรู้
- มีโปรเซส test ค้าง 3 ตัว (`rf_win-306e2fe1ad1eb062.exe` PID 20164, 33728, 47704) `taskkill /F` ไม่ได้ ต้อง reboot ระหว่างนี้ `rustyfiles --state` ของตัวจริงอาจค้าง
- ต้นเหตุของการค้างครั้งแรกสุดพิสูจน์ไม่ได้ (ไม่มี debugger) สงสัยว่ามาจากรอบ test ที่ถูกหยุดเพราะหน่วยความจำเหลือน้อย
- PDF fix ตรวจที่ 150 % เท่านั้น ยังไม่ได้เปิด viewer จริง / scale 100 % / Windows 10
- ทั้งสาม branch conflict กับ `develop` ของ fork ที่ `README.md` (README ของ fork) ไม่ใช่จากการแก้
