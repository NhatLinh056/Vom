//! Every outside request the app can make lives in this file.
use crate::core::lrc::{self, Line};
use serde_json::Value;
use std::{sync::OnceLock, time::Duration};

type R<T> = Result<T, String>;

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(6)).timeout(Duration::from_secs(40)).user_agent(concat!("Vom/", env!("CARGO_PKG_VERSION"))).build())
}

fn why(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(429, _) => "Dịch vụ báo quá nhiều yêu cầu. Thử lại sau ít phút.".into(),
        ureq::Error::Status(c, r) => {
            let msg = r.into_json::<Value>().ok().and_then(|v| v["error"]["message"].as_str().map(str::to_string));
            msg.unwrap_or_else(|| format!("Máy chủ trả lỗi {c}."))
        }
        ureq::Error::Transport(_) => "Không kết nối được. Kiểm tra mạng rồi thử lại.".into(),
    }
}

fn get(url: &str, q: &[(&str, &str)]) -> R<Value> {
    let mut r = agent().get(url);
    for (k, v) in q {
        r = r.query(k, v);
    }
    r.call().map_err(why)?.into_json().map_err(|_| "Dữ liệu trả về không đọc được.".into())
}

pub struct Lyrics {
    /// Best guess first; the others are different cuts or timings of the same song.
    pub versions: Vec<Vec<Line>>,
    pub plain: String,
}

pub fn lyrics(title: &str, artist: &str, secs: f64) -> R<Lyrics> {
    let ask = |t: &str, a: &str| get("https://lrclib.net/api/search", &[("track_name", t), ("artist_name", a)]).map(|v| v.as_array().cloned().unwrap_or_default());
    let mut list = ask(title, artist)?;
    let (t, a) = bare(title, artist);
    if !list.iter().any(|x| x["syncedLyrics"].is_string()) && (t != title || a != artist) {
        list.extend(ask(&t, &a).unwrap_or_default());
    }
    let plain = list.iter().find_map(|x| x["plainLyrics"].as_str()).unwrap_or("").to_string();
    let versions = pick(&list, secs).into_iter().map(|x| lrc::parse(x["syncedLyrics"].as_str().unwrap_or(""))).filter(|l| !l.is_empty()).collect();
    Ok(Lyrics { versions, plain })
}

/// The song's name without what video sites and their apps add to it.
fn bare(title: &str, artist: &str) -> (String, String) {
    let mut t = title.to_string();
    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut from = 0;
        while let Some(i) = t[from..].find(open).map(|i| i + from) {
            let Some(j) = t[i..].find(close).map(|j| i + j + 1) else { break };
            let inside = t[i..j].to_lowercase();
            if ["official", "video", "audio", "lyric", "visualizer", "m/v", "(mv)", "[mv]", "(hd)", "[hd]", "4k"].iter().any(|w| inside.contains(w)) {
                t.replace_range(i..j, "");
            } else {
                from = j;
            }
        }
    }
    let a = artist.trim_end_matches(" - Topic");
    let a = [", ", " & ", " x ", " feat. ", " ft. "].iter().filter_map(|s| a.find(s)).min().map_or(a, |i| &a[..i]);
    (t.split_whitespace().collect::<Vec<_>>().join(" "), a.trim().to_string())
}

/// Timed lyrics worth trying, best first. With a known length, other cuts would scroll out of step and
/// are dropped. Without one, the length most entries agree on is likeliest, and each other cut gets one place.
fn pick(list: &[Value], secs: f64) -> Vec<&Value> {
    let dur = |x: &Value| x["duration"].as_f64().unwrap_or(0.0);
    let mut v: Vec<&Value> = list.iter().filter(|x| x["syncedLyrics"].is_string()).collect();
    if secs > 1.0 {
        v.retain(|x| (dur(x) - secs).abs() < 5.0);
        v.sort_by(|a, b| (dur(a) - secs).abs().total_cmp(&(dur(b) - secs).abs()));
    } else {
        let votes = |x: &Value| list.iter().filter(|y| (dur(y) - dur(x)).abs() <= 2.0).count();
        v.sort_by_key(|x| std::cmp::Reverse(votes(x)));
    }
    let mut out: Vec<&Value> = vec![];
    for x in v {
        if !out.iter().any(|o| o["syncedLyrics"] == x["syncedLyrics"] || secs <= 1.0 && (dur(o) - dur(x)).abs() <= 2.0) {
            out.push(x);
        }
    }
    out.truncate(6);
    out
}

#[derive(Clone, Debug)]
pub struct Weather {
    pub place: String,
    pub temp: f64,
    pub feels: f64,
    pub humidity: f64,
    pub code: u32,
    /// (weekday label, code, min, max, chance of rain)
    pub days: Vec<(String, u32, f64, f64, f64)>,
}

pub fn weather(city: &str) -> R<Weather> {
    let g = get("https://geocoding-api.open-meteo.com/v1/search", &[("name", city), ("count", "1"), ("language", "vi")])?;
    let p = &g["results"][0];
    let (Some(lat), Some(lon)) = (p["latitude"].as_f64(), p["longitude"].as_f64()) else {
        return Err(format!("Không tìm thấy \"{city}\". Thử tên không dấu."));
    };
    let v = get("https://api.open-meteo.com/v1/forecast", &[
        ("latitude", &lat.to_string()), ("longitude", &lon.to_string()), ("timezone", "auto"), ("forecast_days", "5"),
        ("current", "temperature_2m,apparent_temperature,relative_humidity_2m,weather_code"),
        ("daily", "weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max"),
    ])?;
    let (c, d) = (&v["current"], &v["daily"]);
    let n = |x: &Value| x.as_f64().unwrap_or(0.0);
    let days = d["time"].as_array().map(|t| {
        t.iter().enumerate().map(|(i, day)| {
            let date = day.as_str().and_then(|s| s.parse::<chrono::NaiveDate>().ok());
            (date.map(weekday).unwrap_or_default(), n(&d["weather_code"][i]) as u32, n(&d["temperature_2m_min"][i]), n(&d["temperature_2m_max"][i]), n(&d["precipitation_probability_max"][i]))
        }).collect()
    }).unwrap_or_default();
    Ok(Weather { place: p["name"].as_str().unwrap_or(city).into(), temp: n(&c["temperature_2m"]), feels: n(&c["apparent_temperature"]), humidity: n(&c["relative_humidity_2m"]), code: n(&c["weather_code"]) as u32, days })
}

pub fn weekday(d: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    ["T2", "T3", "T4", "T5", "T6", "T7", "CN"][d.weekday().num_days_from_monday() as usize].into()
}

/// WMO weather codes in plain Vietnamese.
pub fn sky(code: u32) -> &'static str {
    match code {
        0 => "Trời quang",
        1 | 2 => "Ít mây",
        3 => "Nhiều mây",
        45 | 48 => "Sương mù",
        51..=57 => "Mưa phùn",
        61..=67 => "Mưa",
        71..=77 | 85 | 86 => "Tuyết",
        80..=82 => "Mưa rào",
        95.. => "Dông",
        _ => "",
    }
}

pub fn json(url: &str) -> R<Value> {
    get(url, &[])
}

/// A whole file, up to 80 MB. A cut-off one is caught by whoever checks its sum.
pub fn file(url: &str) -> R<Vec<u8>> {
    use std::io::Read;
    // A slow line may need longer than the usual limit for a request.
    let r = agent().get(url).timeout(Duration::from_secs(900)).call().map_err(why)?;
    let mut v = vec![];
    r.into_reader().take(80 << 20).read_to_end(&mut v).map_err(|_| "Tải bị ngắt giữa chừng.".to_string())?;
    Ok(v)
}

/// The text of a calendar feed.
pub fn calendar(url: &str) -> R<String> {
    use std::io::Read;
    let r = agent().get(url).call().map_err(|e| match e {
        ureq::Error::Status(401 | 403 | 404, _) => "Link lịch không còn dùng được. Lấy link mới rồi dán lại.".to_string(),
        e => why(e),
    })?;
    let mut text = vec![];
    r.into_reader().take(40 << 20).read_to_end(&mut text).map_err(|_| "Tải lịch bị ngắt giữa chừng.".to_string())?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

/// Tidies a pasted calendar link. The usual slip is pasting the page address, not the feed.
pub fn calendar_link(s: &str) -> R<String> {
    let s = s.trim().replacen("webcal://", "https://", 1);
    if !s.starts_with("https://") || s.contains(char::is_whitespace) {
        return Err("Link lịch phải bắt đầu bằng https://".into());
    }
    if s.contains("calendar.google.com") && !s.contains(".ics") {
        return Err("Đây chưa phải link iCal. Cần link có đuôi .ics".into());
    }
    Ok(s)
}

/// Looks at copied text for Google's private calendar link. Anything else is none of our business.
pub fn copied_link(s: &str) -> Option<R<String>> {
    let s = s.trim();
    if !s.starts_with("https://calendar.google.com/calendar/ical/") || !s.ends_with(".ics") || s.contains(char::is_whitespace) {
        return None;
    }
    if s.contains("/public/") {
        return Some(Err("Đó là địa chỉ công khai, kéo xuống thêm một mục nữa.".into()));
    }
    Some(Ok(s.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lyric_versions() {
        let x = |id: i32, d: f64, timed: bool| serde_json::json!({"id": id, "duration": d, "syncedLyrics": timed.then(|| format!("[00:01.00] dòng mẫu {id}"))});
        let list = [x(1, 300.0, true), x(2, 201.0, true), x(3, 200.0, true), x(4, 200.0, false), x(5, 203.0, true)];
        let ids = |secs| pick(&list, secs).iter().map(|x| x["id"].as_i64().unwrap()).collect::<Vec<_>>();
        assert_eq!(ids(203.0), [5, 2, 3]);
        // Length unknown: the odd one out comes last, near-twins take one place.
        assert_eq!(ids(0.0), [2, 1]);
        assert!(ids(90.0).is_empty() && pick(&[], 0.0).is_empty());
    }
    #[test]
    fn video_titles() {
        assert_eq!(bare("Bài mẫu (Official Music Video) [4K]", "Ca sĩ A, Ca sĩ B"), ("Bài mẫu".into(), "Ca sĩ A".into()));
        assert_eq!(bare("Bài mẫu (Acoustic) (Lyric Video)", "Ca sĩ A - Topic"), ("Bài mẫu (Acoustic)".into(), "Ca sĩ A".into()));
        assert_eq!(bare("Dở (dang", "A"), ("Dở (dang".into(), "A".into()));
    }
    #[test]
    fn calendar_links() {
        assert_eq!(calendar_link(" webcal://example.com/a.ics ").as_deref(), Ok("https://example.com/a.ics"));
        assert!(calendar_link("https://calendar.google.com/calendar/ical/x/private-y/basic.ics").is_ok());
        let private = "https://calendar.google.com/calendar/ical/x%40gmail.com/private-y/basic.ics";
        assert_eq!(copied_link(&format!(" {private}\r\n")), Some(Ok(private.into())));
        assert!(copied_link("https://calendar.google.com/calendar/ical/x/public/basic.ics").unwrap().is_err());
        for other in ["", "mật khẩu", "https://example.com/a.ics", "xem https://calendar.google.com/calendar/ical/x/private-y/basic.ics nhé"] {
            assert_eq!(copied_link(other), None);
        }
        for bad in ["", "http://example.com/a.ics", "https://calendar.google.com/calendar/u/0/r", "xin chào"] {
            assert!(calendar_link(bad).is_err(), "{bad}");
        }
    }
}
