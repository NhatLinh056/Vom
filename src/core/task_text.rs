//! Pulls the time out of a typed line: "mai 9h nộp bài" is tomorrow at 09:00, "T5 14h-15h30 họp" has an end too.
use chrono::{Datelike, Days, Duration, NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, PartialEq)]
pub struct Typed {
    pub title: String,
    pub start: Option<NaiveDateTime>,
    /// Only when an end was written.
    pub end: Option<NaiveDateTime>,
}

/// `day` is the day picked in the calendar, used when the line names none.
pub fn parse(src: &str, now: NaiveDateTime, day: Option<NaiveDate>) -> Typed {
    let words: Vec<&str> = src.split_whitespace().collect();
    let none = || Typed { title: words.join(" "), start: None, end: None };
    let low: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let at = |i: usize| low.get(i).map(String::as_str).unwrap_or("");
    let Some(ti) = low.iter().position(|w| clock(w).is_some() || range(w).is_some()) else { return none() };
    // `a..b` grows to cover every word that belongs to the time.
    let (mut a, mut b) = (ti, ti + 1);
    let (from, mut to) = range(at(ti)).map_or_else(|| (clock(at(ti)).unwrap(), None), |(x, y)| (x, Some(y)));
    let mut part = part_of_day(at(b)).inspect(|_| b += 1);
    if to.is_none() && ["-", "–", "đến", "tới"].contains(&at(b)) {
        if let Some(t) = clock(at(b + 1)) {
            to = Some(t);
            b += 2;
            if let Some(p) = part_of_day(at(b)) {
                // "9h đến 10h tối" means both; "9h sáng đến 1h chiều" does not.
                b += 1;
                match part {
                    None => part = Some(p),
                    Some(_) => to = Some(p.apply(t)),
                }
            }
        }
    }
    if a > 0 && at(a - 1) == "lúc" {
        a -= 1;
    }
    let mut date = None;
    // Two rounds, for "tối thứ 5 8h" and "8h tối thứ 5".
    for _ in 0..2 {
        if part.is_none() && a > 0 {
            if let Some(p) = part_of_day(at(a - 1)) {
                part = Some(p);
                a -= 1;
            }
        }
        if date.is_none() {
            if let Some((d, n)) = day_before(&words, &low, a, now.date()) {
                date = Some(d);
                a -= n;
            } else if let Some((d, n)) = day_after(&words, &low, b, now.date()) {
                date = Some(d);
                b += n;
            }
        }
    }
    let title = [&words[..a], &words[b..]].concat().join(" ");
    if title.is_empty() {
        return none();
    }
    let fit = |t: (u32, u32)| part.as_ref().map_or(t, |p| p.apply(t));
    let time = |d: NaiveDate, t: (u32, u32)| d.and_hms_opt(t.0, t.1, 0).unwrap();
    let from = fit(from);
    let start = match date.or(day) {
        Some(d) => time(d, from),
        None if time(now.date(), from) <= now => time(now.date() + Days::new(1), from),
        None => time(now.date(), from),
    };
    let end = to.map(|t| {
        // A bare end after an afternoon start is in the afternoon too.
        let e = time(start.date(), if part.is_some() && t.0 < from.0 { fit(t) } else { t });
        if e > start { e } else { e + Duration::days(1) }
    });
    Typed { title, start: Some(start), end }
}

#[derive(Debug)]
enum Part {
    Morning,
    Noon,
    Afternoon,
    Evening,
}

impl Part {
    fn apply(&self, (h, m): (u32, u32)) -> (u32, u32) {
        let late = match self {
            Part::Morning => false,
            Part::Noon => h < 4,
            Part::Afternoon | Part::Evening => h < 12,
        };
        (if late { h + 12 } else { h }, m)
    }
}

fn part_of_day(w: &str) -> Option<Part> {
    Some(match w {
        "sáng" => Part::Morning,
        "trưa" => Part::Noon,
        "chiều" => Part::Afternoon,
        "tối" => Part::Evening,
        _ => return None,
    })
}

/// A day written as one word or two, and how many words it took.
fn day_at(words: &[&str], low: &[String], i: usize, len: usize, today: NaiveDate) -> Option<NaiveDate> {
    let w = low.get(i..i + len)?;
    let weekday = |s: &str| match s {
        "2" | "hai" => Some(0),
        "3" | "ba" => Some(1),
        "4" | "tư" => Some(2),
        "5" | "năm" => Some(3),
        "6" | "sáu" => Some(4),
        "7" | "bảy" => Some(5),
        _ => None,
    };
    let next = |n: u32| today + Days::new(((n + 7 - today.weekday().num_days_from_monday()) % 7) as u64);
    if len == 2 {
        return match (w[0].as_str(), w[1].as_str()) {
            ("hôm", "nay") => Some(today),
            ("ngày", "mai") => Some(today + Days::new(1)),
            ("ngày", x) if x.contains('/') => day_at(words, low, i + 1, 1, today),
            ("thứ", x) => weekday(x).map(next),
            ("chủ", "nhật") => Some(next(6)),
            _ => None,
        };
    }
    // A capital in the middle of the line makes it a name: "gọi Mai lúc 9h".
    let name = i > 0 && words[i].starts_with(char::is_uppercase);
    match w[0].as_str() {
        "nay" => Some(today),
        "mai" | "tomorrow" if !name => Some(today + Days::new(1)),
        "mốt" => Some(today + Days::new(2)),
        "cn" => Some(next(6)),
        x => {
            if let Some(n) = x.strip_prefix('t').and_then(weekday).filter(|_| x.len() == 2) {
                return Some(next(n));
            }
            let mut p = x.split('/').map(|s| s.parse::<u32>().ok());
            let (d, m, y) = (p.next()??, p.next()??, p.next());
            match y {
                Some(y) => NaiveDate::from_ymd_opt(y.filter(|y| (2000..3000).contains(y))? as i32, m, d),
                None => (0..5).filter_map(|n| NaiveDate::from_ymd_opt(today.year() + n, m, d)).find(|d| *d >= today),
            }
        }
    }
}

fn day_before(words: &[&str], low: &[String], a: usize, today: NaiveDate) -> Option<(NaiveDate, usize)> {
    [2, 1].into_iter().filter(|n| *n <= a).find_map(|n| day_at(words, low, a - n, n, today).map(|d| (d, n)))
}

fn day_after(words: &[&str], low: &[String], b: usize, today: NaiveDate) -> Option<(NaiveDate, usize)> {
    [2, 1].into_iter().find_map(|n| day_at(words, low, b, n, today).map(|d| (d, n)))
}

fn range(w: &str) -> Option<((u32, u32), (u32, u32))> {
    let (a, b) = w.split_once(['-', '–'])?;
    Some((clock(a)?, clock(b)?))
}

fn clock(w: &str) -> Option<(u32, u32)> {
    let (h, m) = w.split_once([':', 'h'])?;
    if h.is_empty() || h.len() > 2 || !(m.is_empty() && w.ends_with('h') || m.len() == 2) {
        return None;
    }
    let (h, m) = (h.parse().ok()?, if m.is_empty() { 0 } else { m.parse().ok()? });
    (h < 24 && m < 60).then_some((h, m))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(mo: u32, d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(if mo == 12 { 2026 } else { 2027 }, mo, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }
    // A Tuesday afternoon.
    fn now() -> NaiveDateTime {
        at(12, 29, 14, 0)
    }
    #[test]
    fn starts() {
        for (src, title, start) in [
            ("họp nhóm 15:30", "họp nhóm", Some(at(12, 29, 15, 30))),
            ("mai 9h nộp bài", "nộp bài", Some(at(12, 30, 9, 0))),
            ("Mai 9h nộp bài", "nộp bài", Some(at(12, 30, 9, 0))),
            ("uống thuốc 8h30", "uống thuốc", Some(at(12, 30, 8, 30))),
            ("gọi cho Mai", "gọi cho Mai", None),
            ("gọi Mai lúc 16h", "gọi Mai", Some(at(12, 29, 16, 0))),
            ("9h", "9h", None),
            ("tỉ lệ 25:99", "tỉ lệ 25:99", None),
            ("họp ngày mai lúc 9h", "họp", Some(at(12, 30, 9, 0))),
            ("ăn tối 7h tối thứ 5", "ăn tối", Some(at(12, 31, 19, 0))),
            ("tối thứ sáu 8h xem phim", "xem phim", Some(at(1, 1, 20, 0))),
            ("tối mai 8h xem phim", "xem phim", Some(at(12, 30, 20, 0))),
            ("khám răng 14h 5/1", "khám răng", Some(at(1, 5, 14, 0))),
            ("khám răng ngày 5/1/2027 2h chiều", "khám răng", Some(at(1, 5, 14, 0))),
            ("t3 16h đá bóng", "đá bóng", Some(at(12, 29, 16, 0))),
            ("cn 7h chạy bộ", "chạy bộ", Some(at(1, 3, 7, 0))),
            ("hẹn 99/99 9h", "hẹn 99/99", Some(at(12, 30, 9, 0))),
        ] {
            let t = parse(src, now(), None);
            assert_eq!((t.title.as_str(), t.start, t.end), (title, start, None), "{src}");
        }
    }
    #[test]
    fn ends() {
        for (src, title, start, end) in [
            ("mai 9h-10h30 họp", "họp", at(12, 30, 9, 0), at(12, 30, 10, 30)),
            ("họp 9h đến 11h mai", "họp", at(12, 30, 9, 0), at(12, 30, 11, 0)),
            ("học 7h đến 9h tối nay", "học", at(12, 29, 19, 0), at(12, 29, 21, 0)),
            ("mai 9h sáng đến 1h chiều đi chơi", "đi chơi", at(12, 30, 9, 0), at(12, 30, 13, 0)),
            ("trực 22h-6h", "trực", at(12, 29, 22, 0), at(12, 30, 6, 0)),
        ] {
            let t = parse(src, now(), None);
            assert_eq!((t.title.as_str(), t.start, t.end), (title, Some(start), Some(end)), "{src}");
        }
    }
    #[test]
    fn picked_day() {
        let d = NaiveDate::from_ymd_opt(2027, 1, 9);
        assert_eq!(parse("9h họp", now(), d).start, Some(at(1, 9, 9, 0)));
        assert_eq!(parse("mai 9h họp", now(), d).start, Some(at(12, 30, 9, 0)));
    }
}
