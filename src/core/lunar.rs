//! Vietnamese lunisolar calendar (UTC+7), astronomical method after Ho Ngoc Duc.
use chrono::{Datelike, NaiveDate};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lunar {
    pub day: i64,
    pub month: i64,
    pub year: i64,
    pub leap: bool,
}

const TZ: f64 = 7.0;

fn jd(d: NaiveDate) -> i64 {
    d.num_days_from_ce() as i64 + 1_721_425
}

fn jd_of(dd: u32, mm: u32, yy: i64) -> i64 {
    jd(NaiveDate::from_ymd_opt(yy as i32, mm, dd).expect("valid date"))
}

fn new_moon_day(k: i64) -> i64 {
    let k = k as f64;
    let t = k / 1236.85;
    let (t2, t3) = (t * t, t * t * t);
    let dr = PI / 180.0;
    let mut jd1 = 2415020.75933 + 29.53058868 * k + 0.0001178 * t2 - 0.000000155 * t3;
    jd1 += 0.00033 * ((166.56 + 132.87 * t - 0.009173 * t2) * dr).sin();
    let m = 359.2242 + 29.10535608 * k - 0.0000333 * t2 - 0.00000347 * t3;
    let mpr = 306.0253 + 385.81691806 * k + 0.0107306 * t2 + 0.00001236 * t3;
    let f = 21.2964 + 390.67050646 * k - 0.0016528 * t2 - 0.00000239 * t3;
    let mut c1 = (0.1734 - 0.000393 * t) * (m * dr).sin() + 0.0021 * (2.0 * dr * m).sin();
    c1 = c1 - 0.4068 * (mpr * dr).sin() + 0.0161 * (dr * 2.0 * mpr).sin();
    c1 -= 0.0004 * (dr * 3.0 * mpr).sin();
    c1 = c1 + 0.0104 * (dr * 2.0 * f).sin() - 0.0051 * (dr * (m + mpr)).sin();
    c1 = c1 - 0.0074 * (dr * (m - mpr)).sin() + 0.0004 * (dr * (2.0 * f + m)).sin();
    c1 = c1 - 0.0004 * (dr * (2.0 * f - m)).sin() - 0.0006 * (dr * (2.0 * f + mpr)).sin();
    c1 = c1 + 0.0010 * (dr * (2.0 * f - mpr)).sin() + 0.0005 * (dr * (2.0 * mpr + m)).sin();
    let deltat = if t < -11.0 {
        0.001 + 0.000839 * t + 0.0002261 * t2 - 0.00000845 * t3 - 0.000000081 * t * t3
    } else {
        -0.000278 + 0.000265 * t + 0.000262 * t2
    };
    (jd1 + c1 - deltat + 0.5 + TZ / 24.0).floor() as i64
}

/// Which 30-degree sector of the ecliptic the sun is in (0..=11).
fn sun_sector(jdn: i64) -> i64 {
    let t = (jdn as f64 - 2451545.5 - TZ / 24.0) / 36525.0;
    let t2 = t * t;
    let dr = PI / 180.0;
    let m = 357.52910 + 35999.05030 * t - 0.0001559 * t2 - 0.00000048 * t * t2;
    let l0 = 280.46645 + 36000.76983 * t + 0.0003032 * t2;
    let mut dl = (1.914600 - 0.004817 * t - 0.000014 * t2) * (dr * m).sin();
    dl += (0.019993 - 0.000101 * t) * (dr * 2.0 * m).sin() + 0.000290 * (dr * 3.0 * m).sin();
    let l = ((l0 + dl) * dr).rem_euclid(PI * 2.0);
    (l / PI * 6.0).floor() as i64
}

fn month11(yy: i64) -> i64 {
    let off = jd_of(31, 12, yy) - 2415021;
    let k = (off as f64 / 29.530588853).floor() as i64;
    let nm = new_moon_day(k);
    if sun_sector(nm) >= 9 { new_moon_day(k - 1) } else { nm }
}

fn leap_offset(a11: i64) -> i64 {
    let k = ((a11 as f64 - 2415021.076998695) / 29.530588853 + 0.5).floor() as i64;
    let mut i = 1;
    let mut arc = sun_sector(new_moon_day(k + i));
    loop {
        let last = arc;
        i += 1;
        arc = sun_sector(new_moon_day(k + i));
        if arc == last || i >= 14 {
            return i - 1;
        }
    }
}

pub fn from_solar(d: NaiveDate) -> Lunar {
    let n = jd(d);
    let yy = d.year() as i64;
    let k = ((n as f64 - 2415021.076998695) / 29.530588853).floor() as i64;
    let mut start = new_moon_day(k + 1);
    if start > n {
        start = new_moon_day(k);
    }
    let mut a11 = month11(yy);
    let mut b11 = a11;
    let mut year;
    if a11 >= start {
        year = yy;
        a11 = month11(yy - 1);
    } else {
        year = yy + 1;
        b11 = month11(yy + 1);
    }
    let diff = (start - a11) / 29;
    let mut leap = false;
    let mut month = diff + 11;
    if b11 - a11 > 365 {
        let lo = leap_offset(a11);
        if diff >= lo {
            month = diff + 10;
            leap = diff == lo;
        }
    }
    if month > 12 {
        month -= 12;
    }
    if month >= 11 && diff < 4 {
        year -= 1;
    }
    Lunar { day: n - start + 1, month, year, leap }
}

/// Days until the next lunar new year, and which year it opens. Zero on the day itself.
pub fn next_tet(from: NaiveDate) -> (i64, i64) {
    (0..400)
        .find_map(|n| {
            let l = from_solar(from + chrono::Days::new(n));
            (l.day == 1 && l.month == 1 && !l.leap).then_some((n as i64, l.year))
        })
        .unwrap_or((0, 0))
}

/// Can-chi name of a lunar year, e.g. 2027 is Đinh Mùi.
pub fn year_name(y: i64) -> String {
    const CAN: [&str; 10] = ["Giáp", "Ất", "Bính", "Đinh", "Mậu", "Kỷ", "Canh", "Tân", "Nhâm", "Quý"];
    const CHI: [&str; 12] = ["Tý", "Sửu", "Dần", "Mão", "Thìn", "Tỵ", "Ngọ", "Mùi", "Thân", "Dậu", "Tuất", "Hợi"];
    format!("{} {}", CAN[(y + 6).rem_euclid(10) as usize], CHI[(y + 8).rem_euclid(12) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(y: i32, m: u32, d: u32) -> (i64, i64, i64, bool) {
        let x = from_solar(NaiveDate::from_ymd_opt(y, m, d).unwrap());
        (x.day, x.month, x.year, x.leap)
    }
    #[test]
    fn tet_dates() {
        for (y, m, d) in [(2023, 1, 22), (2024, 2, 10), (2025, 1, 29), (2026, 2, 17), (2027, 2, 6), (2030, 2, 2)] {
            assert_eq!(l(y, m, d), (1, 1, y as i64, false), "{y}");
        }
        // Vietnam celebrated Tet a month before China in 1985.
        assert_eq!(l(1985, 1, 21), (1, 1, 1985, false));
    }
    #[test]
    fn leap_months() {
        assert_eq!(l(2025, 7, 25), (1, 6, 2025, true));
        assert_eq!(l(2023, 3, 22), (1, 2, 2023, true));
        assert_eq!(l(2025, 8, 23), (1, 7, 2025, false));
    }
    #[test]
    fn days_are_continuous() {
        let mut d = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
        let mut prev = from_solar(d);
        for _ in 0..4000 {
            d = d.succ_opt().unwrap();
            let cur = from_solar(d);
            assert!(cur.day == prev.day + 1 || (cur.day == 1 && prev.day >= 29), "{d}: {prev:?} {cur:?}");
            prev = cur;
        }
    }
    #[test]
    fn tet_countdown() {
        assert_eq!(next_tet(NaiveDate::from_ymd_opt(2026, 12, 29).unwrap()), (39, 2027));
        assert_eq!(next_tet(NaiveDate::from_ymd_opt(2027, 2, 6).unwrap()), (0, 2027));
    }
    #[test]
    fn names() {
        assert_eq!(year_name(2024), "Giáp Thìn");
        assert_eq!(year_name(2027), "Đinh Mùi");
    }
}
