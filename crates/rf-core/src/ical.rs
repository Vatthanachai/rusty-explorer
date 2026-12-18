//! Reading a published calendar (iCalendar, RFC 5545: the "secret address in iCal format" of Google Calendar, Outlook's and Apple's
//! published links) for the Dock's calendar: what happens on which day (a Discord request, 2026-12-05: "Rustyfiles calendar sync with
//! Google calendar", read-only, no sign-in). Pure: the text in, the events and their days out; fetching is the caller's.
//!
//! What is read: VEVENTs with SUMMARY, LOCATION, DTSTART / DTEND (or DURATION in whole days), all-day or timed; RRULE with FREQ
//! DAILY / WEEKLY / MONTHLY / YEARLY, INTERVAL, COUNT, UNTIL and (weekly) BYDAY; EXDATE; a RECURRENCE-ID that moves or changes one
//! occurrence; STATUS:CANCELLED. Not read (yet): time zones by name (a TZID time is taken as the PC's own local time, which is right
//! for most people's own calendars), BYDAY of a month ("the second Monday"), BYMONTHDAY, BYSETPOS.

// (jiff's civil types, not chrono's: chrono is no longer maintained, RUSTSEC-2026-0543, plan item 13. Day arithmetic is checked:
// a date past jiff's years, -9999 to 9999, is no date rather than a panic.)
use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::{SignedDuration, Span};

/// When an event starts (or ends).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// A whole day (`VALUE=DATE`).
    Day(Date),
    /// A time of the PC's own clock (a floating time, or one with a TZID: see the module's notes).
    Local(DateTime),
    /// A UTC time (`...Z`).
    Utc(DateTime),
}

impl When {
    /// The local date and time, with `offset_minutes` the PC's offset from UTC; `None` for the time of a whole day.
    fn local(self, offset_minutes: i32) -> (Date, Option<Time>) {
        match self {
            When::Day(d) => (d, None),
            When::Local(t) => (t.date(), Some(t.time())),
            When::Utc(t) => {
                // (a UTC time at the very edge of the years keeps its own clock)
                let l = t.checked_add(SignedDuration::from_mins(i64::from(offset_minutes))).unwrap_or(t);
                (l.date(), Some(l.time()))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub freq: Freq,
    pub interval: u32,
    pub count: Option<u32>,
    /// The last day an occurrence may fall on (UNTIL, as a date).
    pub until: Option<Date>,
    /// WEEKLY: the days of the week (empty: the start's own).
    pub by_day: Vec<Weekday>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub uid: String,
    pub summary: String,
    pub location: String,
    pub start: When,
    /// For a whole-day event: the day after its last (as DTEND says it); `None`: one day, or a timed event's own day.
    pub end_day: Option<Date>,
    pub rule: Option<Rule>,
    /// Days whose occurrence is left out (EXDATE, and the days a RECURRENCE-ID moved away).
    pub except: Vec<Date>,
}

/// One day of an event in a range ([`occurrences`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    pub day: Date,
    /// The local start time; `None` for a whole-day event.
    pub time: Option<Time>,
    pub summary: String,
    pub location: String,
}

/// The longest stretch a whole-day event is shown over (a broken DTEND must not fill years).
const MAX_SPAN_DAYS: i64 = 366;
/// The most steps a rule is followed for (a daily rule from 1990 still reaches today; a broken rule cannot run for ever).
const MAX_STEPS: u32 = 50_000;

/// The events of an iCalendar text. Lines that can't be read are skipped; an event without a start is left out.
pub fn parse(text: &str) -> Vec<Event> {
    let mut events = Vec::new();
    let mut moved: Vec<(String, Date)> = Vec::new();
    let mut cur: Option<Draft> = None;
    for line in unfold(text) {
        let Some((name, params, value)) = split_property(&line) else { continue };
        match (name.as_str(), &mut cur) {
            ("BEGIN", None) if value.eq_ignore_ascii_case("VEVENT") => cur = Some(Draft::default()),
            ("END", Some(_)) if value.eq_ignore_ascii_case("VEVENT") => {
                let d = cur.take().unwrap_or_default();
                if d.cancelled {
                    // a cancelled occurrence of a series: that day goes
                    if let Some(day) = d.recurrence_id {
                        moved.push((d.uid.clone(), day));
                    }
                    continue;
                }
                if let Some(day) = d.recurrence_id {
                    moved.push((d.uid.clone(), day));
                }
                if let Some(start) = d.start {
                    events.push(Event {
                        uid: d.uid,
                        summary: d.summary,
                        location: d.location,
                        start,
                        end_day: d.end_day,
                        // (an override is one occurrence, never a series of its own)
                        rule: if d.recurrence_id.is_some() { None } else { d.rule },
                        except: d.except,
                    });
                }
            }
            (_, Some(d)) => d.take(&name, &params, &value),
            _ => {}
        }
    }
    // the occurrences a RECURRENCE-ID replaced (or cancelled) leave their series
    for e in events.iter_mut().filter(|e| e.rule.is_some()) {
        for (uid, day) in &moved {
            if *uid == e.uid && !e.except.contains(day) {
                e.except.push(*day);
            }
        }
    }
    events
}

#[derive(Default)]
struct Draft {
    uid: String,
    summary: String,
    location: String,
    start: Option<When>,
    end_day: Option<Date>,
    duration_days: Option<i64>,
    rule: Option<Rule>,
    except: Vec<Date>,
    recurrence_id: Option<Date>,
    cancelled: bool,
}

impl Draft {
    fn take(&mut self, name: &str, params: &str, value: &str) {
        match name {
            "UID" => self.uid = value.to_string(),
            "SUMMARY" => self.summary = unescape(value),
            "LOCATION" => self.location = unescape(value),
            "STATUS" => self.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            "DTSTART" => {
                self.start = when(params, value);
                self.apply_duration();
            }
            "DTEND" => {
                if let Some(When::Day(d)) = when(params, value) {
                    self.end_day = Some(d);
                }
            }
            "DURATION" => {
                self.duration_days = whole_days(value);
                self.apply_duration();
            }
            "RRULE" => self.rule = rule(value),
            "EXDATE" => {
                for part in value.split(',') {
                    if let Some(w) = when(params, part) {
                        self.except.push(w.local(0).0);
                    }
                }
            }
            "RECURRENCE-ID" => self.recurrence_id = when(params, value).map(|w| w.local(0).0),
            _ => {}
        }
    }

    fn apply_duration(&mut self) {
        if let (Some(When::Day(d)), Some(n)) = (self.start, self.duration_days) {
            self.end_day = add_days(d, n);
        }
    }
}

/// The days in `from..=to` that the events fall on, in order of day and then time (whole-day events first). `offset_minutes`: the
/// PC's offset from UTC, for the times written in UTC.
pub fn occurrences(events: &[Event], from: Date, to: Date, offset_minutes: i32) -> Vec<Occurrence> {
    let mut out = Vec::new();
    for e in events {
        let (first_day, time) = e.start.local(offset_minutes);
        // how many days one occurrence covers (a whole-day event over several days)
        let span = match (e.start, e.end_day) {
            (When::Day(s), Some(end)) => s.until(end).map_or(1, |d| i64::from(d.get_days())).clamp(1, MAX_SPAN_DAYS),
            _ => 1,
        };
        let mut push = |start: Date| {
            for k in 0..span {
                let Some(day) = add_days(start, k) else { break };
                if day >= from && day <= to {
                    out.push(Occurrence { day, time, summary: e.summary.clone(), location: e.location.clone() });
                }
            }
        };
        match &e.rule {
            None => push(first_day),
            Some(r) => {
                for start in starts(first_day, r, to) {
                    if !e.except.contains(&start) && add_days(start, span - 1).is_some_and(|last| last >= from) {
                        push(start);
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| (a.day, a.time.is_some(), a.time).cmp(&(b.day, b.time.is_some(), b.time)));
    out
}

/// The starts of a rule's occurrences from `first`, up to `to` (or its UNTIL / COUNT).
fn starts(first: Date, r: &Rule, to: Date) -> Vec<Date> {
    let mut out = Vec::new();
    let interval = r.interval.max(1);
    let last = r.until.map_or(to, |u| u.min(to));
    let mut made = 0u32;
    let full = |made: u32| r.count.is_some_and(|c| made >= c);
    match r.freq {
        Freq::Weekly if !r.by_day.is_empty() => {
            // week by week from the start's own week (Monday first), each listed day in it
            let Some(week0) = add_days(first, -i64::from(first.weekday().to_monday_zero_offset())) else { return out };
            let mut days: Vec<i8> = r.by_day.iter().map(|d| d.to_monday_zero_offset()).collect();
            days.sort_unstable();
            days.dedup();
            for step in 0..MAX_STEPS {
                let Some(week) = add_days(week0, i64::from(step) * i64::from(interval) * 7) else { break };
                if week > last {
                    break;
                }
                for &d in &days {
                    let Some(day) = add_days(week, i64::from(d)) else { return out };
                    if day < first {
                        continue;
                    }
                    if day > last || full(made) {
                        return out;
                    }
                    made += 1;
                    out.push(day);
                }
            }
        }
        _ => {
            for step in 0..MAX_STEPS {
                let n = step * interval;
                let day = match r.freq {
                    Freq::Daily => add_days(first, i64::from(n)),
                    Freq::Weekly => add_days(first, i64::from(n) * 7),
                    Freq::Monthly => add_months(first, n),
                    Freq::Yearly => add_months(first, n * 12),
                };
                // (the 31st in a month without one, the 29th of February in a year without it: that month has no occurrence)
                let Some(day) = day else { continue };
                if day > last || full(made) {
                    break;
                }
                made += 1;
                out.push(day);
            }
        }
    }
    out
}

/// The same day of the month `n` months later; `None` when that month has no such day.
fn add_months(d: Date, n: u32) -> Option<Date> {
    let total = i32::from(d.year()) * 12 + i32::from(d.month()) - 1 + n as i32;
    Date::new(i16::try_from(total.div_euclid(12)).ok()?, total.rem_euclid(12) as i8 + 1, d.day()).ok()
}

/// `n` days after `d` (before, when negative); `None` past jiff's years.
fn add_days(d: Date, n: i64) -> Option<Date> {
    d.checked_add(Span::new().try_days(n).ok()?).ok()
}

/// The ASCII digits of `s` as a number, `None` when there is anything else (a sign, a space).
fn digits(s: &str) -> Option<i32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// `YYYYMMDD`, exactly (chrono's reader also took spaces and shorter fields; RFC 5545 writes eight digits).
fn date8(s: &str) -> Option<Date> {
    if s.len() != 8 {
        return None;
    }
    let (y, m, d) = (digits(s.get(..4)?)?, digits(s.get(4..6)?)?, digits(s.get(6..8)?)?);
    Date::new(i16::try_from(y).ok()?, i8::try_from(m).ok()?, i8::try_from(d).ok()?).ok()
}

/// `YYYYMMDDTHHMMSS`. A leap second (60) is read as 59, the minute it belongs to.
fn date_time15(s: &str) -> Option<DateTime> {
    if s.len() != 15 || s.as_bytes()[8] != b'T' {
        return None;
    }
    let (h, mi, sec) = (digits(s.get(9..11)?)?, digits(s.get(11..13)?)?, digits(s.get(13..15)?)?);
    let sec = if sec == 60 { 59 } else { sec };
    let time = Time::new(i8::try_from(h).ok()?, i8::try_from(mi).ok()?, i8::try_from(sec).ok()?, 0).ok()?;
    Some(date8(s.get(..8)?)?.to_datetime(time))
}

/// Lines joined where the text folded them (a line that begins with a space or a tab goes on the one before).
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        match line.strip_prefix([' ', '\t']) {
            Some(rest) if !out.is_empty() => out.last_mut().unwrap().push_str(rest),
            _ => out.push(line.to_string()),
        }
    }
    out
}

/// `NAME;PARAM=...;PARAM="a:b":VALUE` -> (name in upper case, the params, the value). The value starts at the first colon that is
/// not inside quotes.
fn split_property(line: &str) -> Option<(String, String, String)> {
    let mut quoted = false;
    let colon = line.char_indices().find(|&(_, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        c == ':' && !quoted
    })?;
    let (head, value) = (&line[..colon.0], &line[colon.0 + 1..]);
    let (name, params) = head.split_once(';').unwrap_or((head, ""));
    Some((name.trim().to_ascii_uppercase(), params.to_string(), value.trim().to_string()))
}

fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn when(params: &str, value: &str) -> Option<When> {
    let v = value.trim();
    let date_only = params.to_ascii_uppercase().contains("VALUE=DATE") && !params.to_ascii_uppercase().contains("VALUE=DATE-TIME");
    if date_only || v.len() == 8 {
        return v.get(..8).and_then(date8).map(When::Day);
    }
    let (body, utc) = match v.strip_suffix(['Z', 'z']) {
        Some(b) => (b, true),
        None => (v, false),
    };
    let t = date_time15(body)?;
    Some(if utc { When::Utc(t) } else { When::Local(t) })
}

/// A DURATION in whole days (`P3D`, `P1W`); `None` for one with hours (a timed event's: its own day is enough).
fn whole_days(v: &str) -> Option<i64> {
    let v = v.trim().trim_start_matches('+');
    let body = v.strip_prefix('P')?;
    if body.contains('T') {
        return None;
    }
    if let Some(w) = body.strip_suffix('W') {
        return w.parse::<i64>().ok().map(|w| w * 7);
    }
    body.strip_suffix('D')?.parse::<i64>().ok()
}

fn rule(v: &str) -> Option<Rule> {
    let mut freq = None;
    let (mut interval, mut count, mut until, mut by_day) = (1u32, None, None, Vec::new());
    for part in v.split(';') {
        let (k, val) = part.split_once('=')?;
        match k.trim().to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = match val.trim().to_ascii_uppercase().as_str() {
                    "DAILY" => Some(Freq::Daily),
                    "WEEKLY" => Some(Freq::Weekly),
                    "MONTHLY" => Some(Freq::Monthly),
                    "YEARLY" => Some(Freq::Yearly),
                    // (HOURLY and the like are not shown on a calendar of days)
                    _ => None,
                }
            }
            "INTERVAL" => interval = val.trim().parse().unwrap_or(1),
            "COUNT" => count = val.trim().parse().ok(),
            "UNTIL" => until = when("", val).map(|w| w.local(0).0),
            "BYDAY" => {
                by_day = val
                    .split(',')
                    // ("2MO", the second Monday, is a month's rule: not read, see the module's notes)
                    .filter(|d| d.trim().len() == 2)
                    .filter_map(|d| match d.trim().to_ascii_uppercase().as_str() {
                        "MO" => Some(Weekday::Monday),
                        "TU" => Some(Weekday::Tuesday),
                        "WE" => Some(Weekday::Wednesday),
                        "TH" => Some(Weekday::Thursday),
                        "FR" => Some(Weekday::Friday),
                        "SA" => Some(Weekday::Saturday),
                        "SU" => Some(Weekday::Sunday),
                        _ => None,
                    })
                    .collect()
            }
            _ => {}
        }
    }
    Some(Rule { freq: freq?, interval, count, until, by_day: if freq == Some(Freq::Weekly) { by_day } else { Vec::new() } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i16, m: i8, day: i8) -> Date {
        Date::new(y, m, day).unwrap()
    }

    fn days(occ: &[Occurrence]) -> Vec<Date> {
        occ.iter().map(|o| o.day).collect()
    }

    const CAL: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
BEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Dentist\\, Dr. Ay\r\nLOCATION:Erzincan\r\nDTSTART:20261207T090000Z\r\nDTEND:20261207T100000Z\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:b\r\nSUMMARY:Holiday trip that has a long\r\n  name folded\r\nDTSTART;VALUE=DATE:20261210\r\nDTEND;VALUE=DATE:20261213\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:c\r\nSUMMARY:Gym\r\nDTSTART;TZID=Europe/Istanbul:20261201T180000\r\nRRULE:FREQ=WEEKLY;BYDAY=TU,TH;UNTIL=20261231T000000Z\r\nEXDATE;TZID=Europe/Istanbul:20261208T180000\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:c\r\nSUMMARY:Gym (moved)\r\nRECURRENCE-ID;TZID=Europe/Istanbul:20261215T180000\r\nDTSTART;TZID=Europe/Istanbul:20261216T190000\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:d\r\nSUMMARY:Birthday\r\nDTSTART;VALUE=DATE:19920229\r\nRRULE:FREQ=YEARLY\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nUID:e\r\nSUMMARY:Called off\r\nSTATUS:CANCELLED\r\nDTSTART:20261209T120000\r\nEND:VEVENT\r\n\
END:VCALENDAR\r\n";

    #[test]
    fn a_published_calendar_is_read_into_its_days() {
        let events = parse(CAL);
        assert_eq!(events.len(), 5, "the cancelled one is left out");
        let dec = occurrences(&events, d(2026, 12, 1), d(2026, 12, 31), 180);
        let of = |name: &str| dec.iter().filter(|o| o.summary == name).map(|o| o.day).collect::<Vec<_>>();
        // UTC 09:00 is 12:00 at UTC+3, on the same day
        let dentist = dec.iter().find(|o| o.summary == "Dentist, Dr. Ay").unwrap();
        assert_eq!((dentist.day, dentist.time), (d(2026, 12, 7), Time::new(12, 0, 0, 0).ok()));
        assert_eq!(dentist.location, "Erzincan");
        // a whole-day event over three days (DTEND is the day after), its folded name joined
        assert_eq!(of("Holiday trip that has a long name folded"), [d(2026, 12, 10), d(2026, 12, 11), d(2026, 12, 12)]);
        // weekly on Tuesday and Thursday, the 8th left out, the 15th moved to the 16th
        assert_eq!(of("Gym"), [d(2026, 12, 1), d(2026, 12, 3), d(2026, 12, 10), d(2026, 12, 17), d(2026, 12, 22), d(2026, 12, 24), d(2026, 12, 29), d(2026, 12, 31)]);
        assert_eq!(of("Gym (moved)"), [d(2026, 12, 16)]);
        assert!(of("Birthday").is_empty(), "29 February: not in 2026");
        let feb = occurrences(&events, d(2028, 2, 1), d(2028, 2, 29), 180);
        assert_eq!(days(&feb.iter().filter(|o| o.summary == "Birthday").cloned().collect::<Vec<_>>()), [d(2028, 2, 29)]);
    }

    #[test]
    fn whole_day_events_come_first_and_counts_and_intervals_hold() {
        let text = "BEGIN:VEVENT\nSUMMARY:late\nDTSTART:20261205T200000\nEND:VEVENT\n\
BEGIN:VEVENT\nSUMMARY:all day\nDTSTART;VALUE=DATE:20261205\nEND:VEVENT\n\
BEGIN:VEVENT\nSUMMARY:early\nDTSTART:20261205T080000\nEND:VEVENT\n\
BEGIN:VEVENT\nSUMMARY:every other day, 3 times\nDTSTART;VALUE=DATE:20261201\nRRULE:FREQ=DAILY;INTERVAL=2;COUNT=3\nEND:VEVENT\n\
BEGIN:VEVENT\nSUMMARY:monthly on the 31st\nDTSTART;VALUE=DATE:20260131\nRRULE:FREQ=MONTHLY\nEND:VEVENT\n";
        let events = parse(text);
        let day = occurrences(&events, d(2026, 12, 5), d(2026, 12, 5), 0);
        let names: Vec<&str> = day.iter().map(|o| o.summary.as_str()).collect();
        assert_eq!(names, ["all day", "every other day, 3 times", "early", "late"]);
        let dec = occurrences(&events, d(2026, 12, 1), d(2026, 12, 31), 0);
        assert_eq!(dec.iter().filter(|o| o.summary.starts_with("every")).map(|o| o.day).collect::<Vec<_>>(), [d(2026, 12, 1), d(2026, 12, 3), d(2026, 12, 5)]);
        let year = occurrences(&events, d(2026, 1, 1), d(2026, 12, 31), 0);
        assert_eq!(year.iter().filter(|o| o.summary.starts_with("monthly")).count(), 7, "only the months with a 31st");
    }

    /// A real calendar file named by RF_ICS_FILE (a published calendar saved to disk): every event read, the days of its first year
    /// printed. `cargo test -p rf-core ical -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn a_real_feed_from_a_file() {
        let Ok(path) = std::env::var("RF_ICS_FILE") else { return };
        let text = std::fs::read_to_string(path).unwrap();
        let events = parse(&text);
        println!("{} events (VEVENTs in the file: {})", events.len(), text.matches("BEGIN:VEVENT").count());
        for o in occurrences(&events, d(2026, 12, 1), d(2027, 1, 31), 180) {
            println!("{} {:?} {}", o.day, o.time, o.summary);
        }
    }

    #[test]
    fn broken_text_never_panics() {
        for t in ["", "BEGIN:VEVENT", "BEGIN:VEVENT\nDTSTART:garbage\nEND:VEVENT", "BEGIN:VEVENT\nDTSTART;VALUE=DATE:2026\nRRULE:FREQ=DAILY;INTERVAL=0\nEND:VEVENT",
            "BEGIN:VEVENT\nDTSTART;VALUE=DATE:20260101\nDTEND;VALUE=DATE:29991231\nRRULE:FREQ=WEEKLY;BYDAY=XX,2MO\nEND:VEVENT", "END:VEVENT\nSUMMARY:x"] {
            let e = parse(t);
            let _ = occurrences(&e, d(2026, 1, 1), d(2026, 12, 31), 0);
        }
        // a whole-day event that runs to the year 2999 is shown for a year at most
        let e = parse("BEGIN:VEVENT\nDTSTART;VALUE=DATE:20260101\nDTEND;VALUE=DATE:29991231\nEND:VEVENT");
        assert_eq!(occurrences(&e, d(2026, 1, 1), d(2030, 12, 31), 0).len(), MAX_SPAN_DAYS as usize);
    }
}
