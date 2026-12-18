//! The PC's local time, for the dates the program shows.
//!
//! WHY this module: chrono is no longer maintained (RUSTSEC-2026-0543, docs/hardening-plan.th.md item 13) and dates are now
//! jiff's. jiff's own local zone on Windows is the IANA zone Windows' zone name maps to, with rules that ship inside the program;
//! Explorer uses Windows' own rules, which follow Windows Update and the "Adjust for daylight saving time automatically" switch.
//! So on Windows the offset comes from Windows, the way chrono asked for it (`GetTimeZoneInformationForYear` for the year of the
//! UTC time, applied by `SystemTimeToTzSpecificLocalTime`), and a file's date stays the one Explorer shows. Elsewhere (macOS)
//! it is jiff's system zone: TZ, else /etc/localtime.

use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, Zoned};

/// Now, in milliseconds since 1970 (UTC).
pub fn now_ms() -> i64 {
    Timestamp::now().as_millisecond()
}

/// `ms` (milliseconds since 1970, UTC) as a local date and time; `None` when the PC's zone cannot be read for it or the time
/// is outside the years jiff holds (-9999 to 9999).
pub fn local(ms: i64) -> Option<Zoned> {
    let t = Timestamp::from_millisecond(ms).ok()?;
    let offset = Offset::from_seconds(offset_seconds(ms)?).ok()?;
    Some(t.to_zoned(TimeZone::fixed(offset)))
}

/// How far the local clock is ahead of UTC at `ms`, in seconds.
#[cfg(windows)]
pub fn offset_seconds(ms: i64) -> Option<i32> {
    win::offset_seconds(ms, None)
}

/// How far the local clock is ahead of UTC at `ms`, in seconds.
#[cfg(not(windows))]
pub fn offset_seconds(ms: i64) -> Option<i32> {
    let t = Timestamp::from_millisecond(ms).ok()?;
    Some(TimeZone::system().to_offset(t).seconds())
}

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{
        DYNAMIC_TIME_ZONE_INFORMATION, FileTimeToSystemTime, GetTimeZoneInformationForYear, SystemTimeToFileTime,
        SystemTimeToTzSpecificLocalTime, TIME_ZONE_INFORMATION,
    };

    /// Milliseconds between 1601-01-01 (FILETIME's start) and 1970-01-01.
    const EPOCH_DIFF_MS: i64 = 11_644_473_600_000;

    /// The offset of `zone` (`None`: the PC's own, as set in Windows) at `ms`. The rules are those of the UTC time's year, as
    /// `SystemTimeToTzSpecificLocalTime` documents and chrono did. (About 3 µs for the PC's own zone, as chrono's was; a
    /// named zone is read from the registry, about 2 ms, which only the tests do.)
    pub(super) fn offset_seconds(ms: i64, zone: Option<&DYNAMIC_TIME_ZONE_INFORMATION>) -> Option<i32> {
        offset_with(ms, |year| rules(year, zone))
    }

    /// `zone`'s rules for `year`.
    fn rules(year: u16, zone: Option<&DYNAMIC_TIME_ZONE_INFORMATION>) -> Option<TIME_ZONE_INFORMATION> {
        let mut tzi = TIME_ZONE_INFORMATION::default();
        // SAFETY: `tzi` is a local the call writes, alive for the call; `zone`, when given, is a borrowed, fully initialised
        // struct that the call only reads.
        unsafe { GetTimeZoneInformationForYear(year, zone.map(|z| z as *const _), &mut tzi).ok()? };
        Some(tzi)
    }

    /// The offset at `ms` under the rules `rules_for` gives for the UTC time's year.
    fn offset_with(ms: i64, rules_for: impl FnOnce(u16) -> Option<TIME_ZONE_INFORMATION>) -> Option<i32> {
        let ticks = u64::try_from(ms.checked_add(EPOCH_DIFF_MS)?).ok()?.checked_mul(10_000)?;
        let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        let mut utc = SYSTEMTIME::default();
        let mut local = SYSTEMTIME::default();
        let mut local_ft = FILETIME::default();
        // SAFETY: every pointer is to a local of the type the call reads or writes, alive for the call.
        unsafe { FileTimeToSystemTime(&ft, &mut utc).ok()? };
        let tzi = rules_for(utc.wYear)?;
        // SAFETY: as above; `tzi` is fully initialised by `rules_for`.
        unsafe {
            SystemTimeToTzSpecificLocalTime(Some(&tzi), &utc, &mut local).ok()?;
            SystemTimeToFileTime(&local, &mut local_ft).ok()?;
        }
        let local_ticks = (u64::from(local_ft.dwHighDateTime) << 32) | u64::from(local_ft.dwLowDateTime);
        // (both are whole milliseconds of the same instant, so the difference is whole seconds of offset)
        i32::try_from((local_ticks as i64 - ticks as i64) / 10_000_000).ok()
    }

    #[cfg(test)]
    mod tests {
        use windows::Win32::System::Time::DYNAMIC_TIME_ZONE_INFORMATION;

        fn zone(key: &str) -> DYNAMIC_TIME_ZONE_INFORMATION {
            let mut z = DYNAMIC_TIME_ZONE_INFORMATION::default();
            for (slot, unit) in z.TimeZoneKeyName.iter_mut().zip(key.encode_utf16()) {
                *slot = unit;
            }
            z
        }

        /// Windows' rules for a zone with daylight saving time agree with the IANA zone (jiff's database, in the test only)
        /// over years of hours, the changes included: the arithmetic around the Windows calls is right, whatever zone this PC
        /// is in (a PC in a zone without DST tests nothing of it with its own zone).
        #[test]
        fn windows_rules_agree_with_the_iana_zone_where_both_have_dst() {
            for (key, iana) in [("Pacific Standard Time", "America/Los_Angeles"), ("GMT Standard Time", "Europe/London"), ("AUS Eastern Standard Time", "Australia/Sydney")] {
                let z = zone(key);
                // (each year's rules read once: a named zone comes from the registry, about 2 ms a read)
                let mut years = std::collections::HashMap::new();
                let tz = jiff::tz::TimeZone::get(iana).unwrap();
                // 2015..2026, every 7 hours and 13 minutes (the hours of a change come round)
                let (start, end) = (1_420_070_400_000i64, 1_798_761_600_000i64);
                let mut ms = start;
                let mut checked = 0;
                while ms < end {
                    let want = tz.to_offset(jiff::Timestamp::from_millisecond(ms).unwrap()).seconds();
                    let got = super::offset_with(ms, |y| *years.entry(y).or_insert_with(|| super::rules(y, Some(&z))));
                    assert_eq!(got, Some(want), "{key} at {ms}");
                    ms += (7 * 60 + 13) * 60_000;
                    checked += 1;
                }
                assert!(checked > 10_000);
            }
        }

        #[test]
        fn times_outside_windows_range_are_none_not_a_panic() {
            for ms in [i64::MIN, -11_644_473_600_001, i64::MAX] {
                assert_eq!(super::offset_seconds(ms, None), None, "{ms}");
            }
            assert!(super::offset_seconds(0, None).is_some());
        }
    }
}
