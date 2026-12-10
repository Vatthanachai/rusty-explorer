---
tags: [rustyfiles, plan, done, memory]
branch: feature/shared-thumb-cache
source: docs/shared-thumb-cache-plan.th.md
status: done
upstream: "#1342"
updated: 2026-12-10
---
# Shared thumbnail cache

หัวข้อ 2 ของ [[Windows development plan]] อ้างอิง upstream issue #1342 — **เสร็จ รวมเข้า `develop` แล้ว** (merge `8844a249`, commits `bf80109d` trace + `73eb0f03` เพดานรวม)

## ผลลัพธ์
สวิตช์ใหม่ **Settings → Önbellek → "Sınır tüm pencereler için ortak"** (`thumb_cache_shared`, ปิดโดยค่าเริ่มต้น) ทำให้เพดาน `thumb_cache_mb` เป็นเพดานเดียวของทุกหน้าต่าง

| 5 หน้าต่าง บน 4 โฟลเดอร์ | ก่อน | เปิดสวิตช์ |
|---|---|---|
| ภาพ thumbnail ไม่ซ้ำ | 314 MB | 63 MB |
| private bytes | 862 MB | 282 MB |

ปิดสวิตช์ = ผลเท่ารุ่นเดิม วิธีวัดอยู่ที่ [[Measuring the thumbnail cache]]

## สิ่งที่พบจากโค้ดและการวัด
- `ImageCache` แต่ละตัวมีงบ **64 MiB** และ LRU แยกกัน → 5 หน้าต่างบนโฟลเดอร์ต่างกัน = ~314 MB
- `SHARED_THUMBS` (48 MiB) ใช้ `Arc<RenderImage>` ร่วม → ยอด charged นับซ้ำ ไม่ใช่หน่วยความจำจริง
- **โฟลเดอร์เดียวกันสองหน้าต่างก็ซ้ำได้** (126 MB): หน้าต่างแรกคืนภาพตามเพดานตัวเองแล้ว หน้าต่างที่สองสร้างภาพเดิมใหม่เป็นอีกสำเนา
- private bytes ลดมากกว่ายอดภาพ เพราะการคืนภาพเรียก `drop_image` ซึ่งคืน tile ใน GPU atlas ของทุกหน้าต่าง

## การออกแบบ
- **นับ** ภาพเดียวกัน (`Arc` เดียวกัน) ที่หลายหน้าต่างหรือ `SHARED_THUMBS` ถือ นับครั้งเดียว และถูกเอาออกจากทุกที่ (ไม่อย่างนั้นหน่วยความจำไม่ถูกคืน)
- **เลือก** `rf_core::thumbcache::shared_victims`: ภาพที่ไม่มีหน้าต่างถือไปก่อน แล้ว LRU ตามนาฬิกาเดียว `USE_CLOCK` (หน้าต่างเบื้องหลังไม่วาด จึงตกท้ายเองโดยไม่ต้องติดตาม focus) คืนจนเหลือ 90 %
- **กันวนคืนภาพ** `protected_bytes`: ภาพล่าสุดของแต่ละหน้าต่าง 16 MiB แต่ไม่เกินส่วนแบ่ง ถ้ารวมกันเกินเพดาน ยอดจะเกินอยู่ (ตั้งใจ)
- **เมื่อไร** หลัง cache ได้ภาพใหม่ (flag `grew` ตรวจใน `release_evicted`) และเมื่อ settings เปลี่ยน → `schedule_shared_limit` → `cx.defer` ครั้งเดียวต่อ update → `enforce_shared_limit` มีตรวจแบบถูกก่อน (charged + shared ≤ เพดาน ก็จบ)
- **หน้า Settings** เมื่อเปิดสวิตช์ "Önbellekte şu an" แสดงยอดไม่ซ้ำ (`unique_held`)
- ระหว่างวัด เพดานทำงาน 47 ครั้ง ครั้งละ ~25 ภาพ มีแค่ 2 ครั้งที่ห่างกัน < 50 ms → ไม่ thrash

## โค้ด
- `crates/rf-core/src/thumbcache.rs` — `SharedPicture`, `shared_victims`, `protected_bytes` + 6 tests
- `crates/rf-app/src/image_cache.rs` — `USE_CLOCK`, `grew`, `ready_pictures`, `drop_pictures`, `shared_thumbs_entries`, `forget_shared_thumbs`, `shared_thumbs_stats`, `unique_ready_bytes`
- `crates/rf-app/src/thumb_cache.rs` — `shared`, `schedule_shared_limit`, `enforce_shared_limit`, `unique_held`, การ์ด Settings, trace `thumb-stats` / `thumb-shared-limit`
- `crates/rf-app/src/settings.rs` — `thumb_cache_shared: bool`
- `crates/rf-app/src/i18n_en.rs` — ข้อความภาษาอังกฤษ (ข้อความตุรกีเขียนเอง ควรให้คนรู้ภาษาตุรกีตรวจ)

## Tests
- rf-core 511 ผ่าน, rf-app 1445 ผ่าน
- rf-win มีปัญหาที่ไม่เกี่ยวกับงานนี้ → [[rf-win test fixes]]

## ข้อจำกัด / ยังไม่ได้ทำ
- ยังไม่ได้วัดเวลาจนภาพกลับมาแสดง (หลังปิดหน้าต่างอื่น หน้าต่างแรกเหลือ 40/225 ภาพ ต้องสร้างใหม่ตอนเลื่อนกลับ)
- ยังไม่ได้ลอง Windows 10 / หน้าจอ 4K / เปิดสวิตช์จากหน้า Settings จริง (ที่วัดตั้งผ่าน settings.toml)
- private bytes ที่เหลือ (282 MB / 5 หน้าต่าง) เป็นหน่วยความจำส่วนอื่นของหน้าต่าง
