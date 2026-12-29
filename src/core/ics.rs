//! Reads an iCalendar feed (what Google Calendar's "secret address" serves) into plain events.
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub title: String,
    pub place: String,
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    pub all_day: bool,
    /// Its page on the web, if the source gave one.
    pub link: String,
}

impl Event {
    pub fn on(&self, d: NaiveDate) -> bool {
        // An end at midnight belongs to the day before.
        let last = if self.end > self.start { self.end - Duration::seconds(1) } else { self.end };
        self.start.date() <= d && d <= last.date()
    }
}

/// A date as written in the feed: a whole day, a wall time in a zone, or a wall time with no zone.
#[derive(Clone, Copy)]
enum When {
    Day(NaiveDate),
    At(DateTime<Utc>, Option<chrono_tz::Tz>),
    Floating(NaiveDateTime),
}

#[derive(Default)]
struct Raw {
    uid: String,
    title: String,
    place: String,
    start: Option<When>,
    end: Option<When>,
    span: Option<Duration>,
    rules: Vec<String>,
    skip: Vec<When>,
    also: Vec<When>,
    replaces: Option<When>,
    cancelled: bool,
}

/// Events that touch `from..to`, in the clock `local` gives, soonest first. `None` if this isn't a calendar.
pub fn parse(text: &str, from: NaiveDateTime, to: NaiveDateTime, local: impl Fn(DateTime<Utc>) -> NaiveDateTime) -> Option<Vec<Event>> {
    if !text.trim_start_matches('\u{feff}').trim_start().starts_with("BEGIN:VCALENDAR") {
        return None;
    }
    let all = read(text);
    let key = |w: &When| match *w {
        When::Day(d) => d.and_hms_opt(0, 0, 0).unwrap(),
        When::At(t, _) => t.naive_utc(),
        When::Floating(t) => t,
    };
    // One moved or cancelled occurrence of a series arrives as its own entry.
    let mut replaced: HashMap<&str, HashSet<NaiveDateTime>> = HashMap::new();
    for r in &all {
        if let Some(w) = &r.replaces {
            replaced.entry(&r.uid).or_default().insert(key(w));
        }
    }
    let wall = |w: &When| match *w {
        When::Day(d) => d.and_hms_opt(0, 0, 0).unwrap(),
        When::At(t, _) => local(t),
        When::Floating(t) => t,
    };
    let mut out = vec![];
    for r in all.iter().filter(|r| !r.cancelled) {
        let Some(start) = &r.start else { continue };
        let all_day = matches!(start, When::Day(_));
        let span = r.span.or_else(|| r.end.as_ref().map(|e| key(e) - key(start))).unwrap_or(if all_day { Duration::days(1) } else { Duration::zero() }).max(Duration::zero());
        let mut starts = vec![*start];
        if r.replaces.is_none() {
            if !r.rules.is_empty() {
                starts = series(start, &r.rules, from - span - Duration::days(2), to + Duration::days(2));
            }
            starts.extend(&r.also);
            let gone: HashSet<_> = r.skip.iter().map(key).collect();
            let moved = replaced.get(r.uid.as_str());
            let mut seen = HashSet::new();
            starts.retain(|s| !gone.contains(&key(s)) && !moved.is_some_and(|m| m.contains(&key(s))) && seen.insert(key(s)));
        }
        for s in &starts {
            let a = wall(s);
            let b = match s {
                When::At(t, _) => local(*t + span),
                _ => a + span,
            };
            if a < to && b.max(a + Duration::seconds(1)) > from {
                out.push(Event { title: if r.title.is_empty() { "(Không tên)".into() } else { r.title.clone() }, place: r.place.clone(), start: a, end: b, all_day, link: String::new() });
            }
        }
    }
    out.sort_by(|a, b| (a.start, !a.all_day, &a.title).cmp(&(b.start, !b.all_day, &b.title)));
    Some(out)
}

fn series(start: &When, rules: &[String], from: NaiveDateTime, to: NaiveDateTime) -> Vec<When> {
    // Whole days and zoneless times are counted in UTC and turned back afterwards.
    let (first, zone) = match *start {
        When::Day(d) => (d.and_hms_opt(0, 0, 0).unwrap(), chrono_tz::UTC),
        When::Floating(t) => (t, chrono_tz::UTC),
        When::At(t, z) => {
            let z = z.unwrap_or(chrono_tz::UTC);
            (t.with_timezone(&z).naive_local(), z)
        }
    };
    let mut src = if zone == chrono_tz::UTC { format!("DTSTART:{}Z\n", first.format("%Y%m%dT%H%M%S")) } else { format!("DTSTART;TZID={zone}:{}\n", first.format("%Y%m%dT%H%M%S")) };
    for r in rules {
        let parts: Vec<String> = r.split(';').filter(|p| !p.is_empty()).map(|p| match p.strip_prefix("UNTIL=") {
            Some(u) if u.len() == 8 => format!("UNTIL={u}T235959Z"),
            Some(u) if !u.ends_with('Z') => format!("UNTIL={u}Z"),
            _ => p.to_string(),
        }).collect();
        src += &format!("RRULE:{}\n", parts.join(";"));
    }
    let Ok(set) = src.trim().parse::<rrule::RRuleSet>() else { return vec![*start] };
    let bound = |t: NaiveDateTime| rrule::Tz::UTC.from_utc_datetime(&t);
    set.after(bound(from)).before(bound(to)).all(2000).dates.into_iter().map(|d| {
        let utc = d.with_timezone(&Utc);
        match start {
            When::Day(_) => When::Day(utc.date_naive()),
            When::Floating(_) => When::Floating(utc.naive_utc()),
            When::At(_, z) => When::At(utc, *z),
        }
    }).collect()
}

fn read(text: &str) -> Vec<Raw> {
    // Long lines continue on the next one, which then starts with a space.
    let mut lines: Vec<String> = vec![];
    for l in text.split('\n').map(|l| l.trim_end_matches('\r')) {
        match (l.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(prev)) => prev.push_str(rest),
            _ => lines.push(l.to_string()),
        }
    }
    let mut out = vec![];
    let mut cur: Option<Raw> = None;
    let mut inner = 0;
    for l in &lines {
        let Some((head, value)) = split(l) else { continue };
        let mut parts = head.split(';');
        let name = parts.next().unwrap_or("").to_ascii_uppercase();
        let zone = parts.find_map(|p| p.strip_prefix("TZID=")).map(|z| z.trim_matches('"').to_string());
        match (name.as_str(), &mut cur) {
            ("BEGIN", None) if value == "VEVENT" => cur = Some(Raw::default()),
            // Alarms nest inside events and have fields of the same names.
            ("BEGIN", Some(_)) => inner += 1,
            ("END", Some(_)) if inner > 0 => inner -= 1,
            ("END", Some(_)) => out.extend(cur.take()),
            (_, Some(r)) if inner == 0 => {
                let many = || value.split(',').filter_map(|v| when(v, zone.as_deref()));
                match name.as_str() {
                    "UID" => r.uid = value.into(),
                    "SUMMARY" => r.title = plain(value),
                    "LOCATION" => r.place = plain(value),
                    "DTSTART" => r.start = when(value, zone.as_deref()),
                    "DTEND" => r.end = when(value, zone.as_deref()),
                    "DURATION" => r.span = duration(value),
                    "RRULE" => r.rules.push(value.into()),
                    "EXDATE" => r.skip.extend(many()),
                    "RDATE" => r.also.extend(many()),
                    "RECURRENCE-ID" => r.replaces = when(value, zone.as_deref()),
                    "STATUS" => r.cancelled = value == "CANCELLED",
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

/// Splits at the first colon outside quotes.
fn split(l: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    let i = l.char_indices().find(|&(_, c)| {
        quoted ^= c == '"';
        c == ':' && !quoted
    })?.0;
    Some((&l[..i], &l[i + 1..]))
}

fn when(v: &str, zone: Option<&str>) -> Option<When> {
    let v = v.trim();
    if v.len() == 8 {
        return NaiveDate::parse_from_str(v, "%Y%m%d").ok().map(When::Day);
    }
    let t = NaiveDateTime::parse_from_str(v.trim_end_matches('Z'), "%Y%m%dT%H%M%S").ok()?;
    if v.ends_with('Z') {
        return Some(When::At(t.and_utc(), None));
    }
    match zone.and_then(|z| z.parse::<chrono_tz::Tz>().ok()) {
        // A wall time skipped by a clock change means the moment an hour on.
        Some(z) => z.from_local_datetime(&t).earliest().or_else(|| z.from_local_datetime(&(t + Duration::hours(1))).earliest()).map(|d| When::At(d.with_timezone(&Utc), Some(z))),
        None => Some(When::Floating(t)),
    }
}

fn duration(v: &str) -> Option<Duration> {
    let (mut total, mut n) = (0i64, 0i64);
    for c in v.trim_start_matches('+').strip_prefix('P')?.chars() {
        let unit = match c {
            '0'..='9' => {
                n = n.checked_mul(10)?.checked_add(c as i64 - 48)?;
                continue;
            }
            'T' => 0,
            'W' => 604_800,
            'D' => 86_400,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(unit)?)?;
        n = 0;
    }
    Duration::try_seconds(total)
}

fn plain(v: &str) -> String {
    let mut out = String::new();
    let mut it = v.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() {
                Some('n' | 'N') => out.push(' '),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }
    /// Reads in Vietnam time and lists "start title".
    fn list(body: &str, from: &str, to: &str) -> Vec<String> {
        let text = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{}\r\nEND:VCALENDAR\r\n", body.trim().replace('\n', "\r\n"));
        parse(&text, at(from), at(to), |t| (t + Duration::hours(7)).naive_utc()).unwrap().iter().map(|e| format!("{} {}{}", e.start.format("%m-%d %H:%M"), e.title, if e.all_day { " (ngày)" } else { "" })).collect()
    }
    #[test]
    fn single_events() {
        let got = list(
            "BEGIN:VEVENT\nUID:a\nDTSTART:20270104T020000Z\nDTEND:20270104T030000Z\nSUMMARY:Họp\\, tuần\n  này\nBEGIN:VALARM\nSUMMARY:sai\nEND:VALARM\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nDTSTART;VALUE=DATE:20270105\nDTEND;VALUE=DATE:20270106\nSUMMARY:Nghỉ\nEND:VEVENT\nBEGIN:VEVENT\nUID:c\nSTATUS:CANCELLED\nDTSTART:20270104T020000Z\nSUMMARY:Hủy\nEND:VEVENT\nBEGIN:VEVENT\nUID:d\nDTSTART;TZID=\"Asia/Ho_Chi_Minh\":20270104T080000\nDURATION:PT1H30M\nSUMMARY:Sáng\nEND:VEVENT",
            "2027-01-01 00:00", "2027-02-01 00:00");
        assert_eq!(got, ["01-04 08:00 Sáng", "01-04 09:00 Họp, tuần này", "01-05 00:00 Nghỉ (ngày)"]);
    }
    #[test]
    fn repeats_with_exceptions() {
        let ev = "BEGIN:VEVENT\nUID:w\nDTSTART;TZID=Asia/Ho_Chi_Minh:20261207T090000\nDTEND;TZID=Asia/Ho_Chi_Minh:20261207T100000\nRRULE:FREQ=WEEKLY;UNTIL=20270201T165959Z;BYDAY=MO\nEXDATE;TZID=Asia/Ho_Chi_Minh:20270111T090000\nSUMMARY:Giao ban\nEND:VEVENT\nBEGIN:VEVENT\nUID:w\nRECURRENCE-ID;TZID=Asia/Ho_Chi_Minh:20270118T090000\nDTSTART;TZID=Asia/Ho_Chi_Minh:20270119T140000\nDTEND;TZID=Asia/Ho_Chi_Minh:20270119T150000\nSUMMARY:Giao ban dời\nEND:VEVENT";
        assert_eq!(list(ev, "2027-01-01 00:00", "2027-03-01 00:00"), ["01-04 09:00 Giao ban", "01-19 14:00 Giao ban dời", "01-25 09:00 Giao ban", "02-01 09:00 Giao ban"]);
    }
    #[test]
    fn repeats_follow_the_zone_they_were_made_in() {
        // 9:00 in New York is 21:00 in Vietnam in winter and 20:00 in summer time.
        let ev = "BEGIN:VEVENT\nUID:n\nDTSTART;TZID=America/New_York:20270308T090000\nRRULE:FREQ=WEEKLY;COUNT=2\nSUMMARY:Call\nEND:VEVENT";
        assert_eq!(list(ev, "2027-03-01 00:00", "2027-04-01 00:00"), ["03-08 21:00 Call", "03-15 20:00 Call"]);
    }
    #[test]
    fn yearly_whole_days() {
        let ev = "BEGIN:VEVENT\nUID:y\nDTSTART;VALUE=DATE:20000214\nRRULE:FREQ=YEARLY;UNTIL=20280101\nSUMMARY:Sinh nhật\nEND:VEVENT";
        assert_eq!(list(ev, "2027-01-01 00:00", "2029-01-01 00:00"), ["02-14 00:00 Sinh nhật (ngày)"]);
    }
    #[test]
    fn spans_and_junk() {
        let e = Event { title: "".into(), place: "".into(), start: at("2027-01-01 00:00"), end: at("2027-01-03 00:00"), all_day: true, link: String::new() };
        assert!(e.on(at("2027-01-02 00:00").date()) && !e.on(at("2027-01-03 00:00").date()));
        assert!(parse("<html>login</html>", at("2027-01-01 00:00"), at("2027-01-02 00:00"), |t| t.naive_utc()).is_none());
        assert!(list("BEGIN:VEVENT\nDTSTART:rác\nRRULE:gì đó\nEND:VEVENT\nBEGIN:VEVENT\nDURATION:P99999999999999999999D", "2027-01-01 00:00", "2027-02-01 00:00").is_empty());
    }
}
