//! rf-win's `datefmt`: dates and times the way the user's region writes them. Windows says it through its regional format; on Linux
//! the region is the locale's (`LC_ALL`, `LC_TIME`, `LANG`), and the usual short forms of its region are written here (glibc's
//! own tables are not linked): month first in the United States, year first in East Asia and Sweden, dots in much of Europe, and
//! day/month/year elsewhere.

use jiff::Zoned;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    /// 11/17/2026 9:30 AM
    Us,
    /// 2026/11/17 09:30
    YearSlash,
    /// 2026-11-17 09:30
    Iso,
    /// 17.11.2026 09:30
    Dots,
    /// 17/11/2026 09:30
    DaySlash,
}

fn style_for(locale: &str) -> Style {
    let base = locale.split(['.', '@']).next().unwrap_or("");
    let (lang, region) = base.split_once('_').unwrap_or((base, ""));
    match (lang, region) {
        ("en", "US") | ("en", "PH") => Style::Us,
        ("ja" | "zh" | "ko", _) => Style::YearSlash,
        ("sv" | "lt", _) | ("en", "CA") | ("C" | "POSIX" | "", _) => Style::Iso,
        ("de" | "ru" | "tr" | "pl" | "cs" | "sk" | "fi" | "nb" | "nn" | "no" | "da" | "uk" | "ro" | "hu" | "et" | "lv" | "be" | "bg" | "hr" | "sl" | "sr" | "az" | "kk", _) => Style::Dots,
        _ => Style::DaySlash,
    }
}

fn style() -> Style {
    let l = ["LC_ALL", "LC_TIME", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|s| !s.is_empty()).unwrap_or_default();
    style_for(&l)
}

fn date_in(dt: &Zoned, s: Style) -> String {
    let (y, m, d) = (dt.year(), dt.month(), dt.day());
    match s {
        Style::Us => format!("{m}/{d}/{y}"),
        Style::YearSlash => format!("{y}/{m:02}/{d:02}"),
        Style::Iso => format!("{y}-{m:02}-{d:02}"),
        Style::Dots => format!("{d:02}.{m:02}.{y}"),
        Style::DaySlash => format!("{d:02}/{m:02}/{y}"),
    }
}

fn time_in(dt: &Zoned, s: Style) -> String {
    let (h, min) = (dt.hour(), dt.minute());
    if s == Style::Us {
        let (h12, half) = match h {
            0 => (12, "AM"),
            1..=11 => (h, "AM"),
            12 => (12, "PM"),
            _ => (h - 12, "PM"),
        };
        format!("{h12}:{min:02} {half}")
    } else {
        format!("{h:02}:{min:02}")
    }
}

pub fn short_date_time(dt: &Zoned) -> Option<String> {
    let s = style();
    Some(format!("{} {}", date_in(dt, s), time_in(dt, s)))
}

pub fn short_date(dt: &Zoned) -> Option<String> {
    Some(date_in(dt, style()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(h: i8) -> Zoned {
        jiff::civil::date(2026, 11, 7).at(h, 5, 0, 0).to_zoned(jiff::tz::TimeZone::UTC).unwrap()
    }

    #[test]
    fn each_region_writes_its_own_way() {
        let w = |l: &str, h: i8| format!("{} {}", date_in(&at(h), style_for(l)), time_in(&at(h), style_for(l)));
        assert_eq!(w("en_US.UTF-8", 9), "11/7/2026 9:05 AM");
        assert_eq!(w("en_US.UTF-8", 0), "11/7/2026 12:05 AM");
        assert_eq!(w("en_US.UTF-8", 21), "11/7/2026 9:05 PM");
        assert_eq!(w("th_TH.UTF-8", 21), "07/11/2026 21:05");
        assert_eq!(w("de_DE.UTF-8", 9), "07.11.2026 09:05");
        assert_eq!(w("ja_JP.UTF-8", 9), "2026/11/07 09:05");
        assert_eq!(w("sv_SE.UTF-8", 9), "2026-11-07 09:05");
        assert_eq!(w("C", 9), "2026-11-07 09:05");
        // the date alone is what the full text begins with
        let full = short_date_time(&at(9)).unwrap();
        assert!(full.starts_with(&short_date(&at(9)).unwrap()));
    }
}
