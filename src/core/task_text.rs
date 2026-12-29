//! Pulls a due time out of a typed task: "mai 9h nộp bài" is due tomorrow at 09:00.
use chrono::{Days, NaiveDateTime};

pub fn parse(src: &str, now: NaiveDateTime) -> (String, Option<NaiveDateTime>) {
    let words: Vec<&str> = src.split_whitespace().collect();
    let Some(ti) = words.iter().position(|w| clock(w).is_some()) else {
        return (words.join(" "), None);
    };
    let (h, m) = clock(words[ti]).unwrap();
    let day_word = |w: &str| match w.to_lowercase().as_str() {
        "nay" => Some(0),
        "mai" | "tomorrow" => Some(1),
        "mốt" => Some(2),
        _ => None,
    };
    // Only a day word right next to the time counts, so a person called Mai stays in the task.
    let di = [ti.checked_sub(1), Some(ti + 1)].into_iter().flatten().find(|&i| words.get(i).is_some_and(|w| day_word(w).is_some()));
    let mut date = now.date();
    match di {
        Some(i) => date = date + Days::new(day_word(words[i]).unwrap()),
        None if date.and_hms_opt(h, m, 0).unwrap() <= now => date = date + Days::new(1),
        None => {}
    }
    let title: Vec<&str> = words.iter().enumerate().filter(|(i, _)| *i != ti && Some(*i) != di).map(|(_, w)| *w).collect();
    if title.is_empty() {
        return (words.join(" "), None);
    }
    (title.join(" "), date.and_hms_opt(h, m, 0))
}

fn clock(w: &str) -> Option<(u32, u32)> {
    let w = w.to_lowercase();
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
    use chrono::NaiveDate;
    fn at(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }
    #[test]
    fn due_times() {
        let now = at(29, 14, 0);
        assert_eq!(parse("họp nhóm 15:30", now), ("họp nhóm".into(), Some(at(29, 15, 30))));
        assert_eq!(parse("mai 9h nộp bài", now), ("nộp bài".into(), Some(at(30, 9, 0))));
        assert_eq!(parse("uống thuốc 8h30", now), ("uống thuốc".into(), Some(at(30, 8, 30))));
        assert_eq!(parse("gọi cho Mai", now), ("gọi cho Mai".into(), None));
        assert_eq!(parse("gọi Mai lúc 16h", now).0, "gọi Mai lúc");
        assert_eq!(parse("9h", now), ("9h".into(), None));
        assert_eq!(parse("tỉ lệ 25:99", now).1, None);
    }
}
