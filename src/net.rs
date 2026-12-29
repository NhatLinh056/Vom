//! Every outside request the app can make lives in this file.
use crate::core::lrc::{self, Line};
use serde_json::{json, Value};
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
    pub synced: Vec<Line>,
    pub plain: String,
}

pub fn lyrics(title: &str, artist: &str, secs: f64) -> R<Lyrics> {
    let v = get("https://lrclib.net/api/search", &[("track_name", title), ("artist_name", artist)])?;
    let list = v.as_array().cloned().unwrap_or_default();
    let gap = |x: &Value| if secs > 1.0 { (x["duration"].as_f64().unwrap_or(0.0) - secs).abs() } else { 0.0 };
    // A different cut of the song would scroll out of step, so its timings don't count.
    let synced = list.iter().filter(|x| x["syncedLyrics"].is_string() && gap(x) < 5.0).min_by(|a, b| gap(a).total_cmp(&gap(b)));
    if let Some(x) = synced {
        return Ok(Lyrics { synced: lrc::parse(x["syncedLyrics"].as_str().unwrap_or("")), plain: String::new() });
    }
    let plain = list.iter().find_map(|x| x["plainLyrics"].as_str()).unwrap_or("").to_string();
    Ok(Lyrics { synced: vec![], plain })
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

pub fn convert(amount: f64, from: &str, to: &str) -> R<f64> {
    let v = get(&format!("https://open.er-api.com/v6/latest/{from}"), &[])?;
    v["rates"][to].as_f64().map(|r| r * amount).ok_or_else(|| format!("Không có tỷ giá {from} sang {to}."))
}

pub fn ask(key: &str, model: &str, prompt: &str) -> R<String> {
    if !model.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c)) {
        return Err("Tên model không hợp lệ.".into());
    }
    let body = json!({
        "systemInstruction": {"parts": [{"text": "Trả lời ngắn gọn, bằng ngôn ngữ của người hỏi, văn bản thuần không markdown."}]},
        "contents": [{"role": "user", "parts": [{"text": prompt}]}]
    });
    let v: Value = agent().post(&format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"))
        .set("x-goog-api-key", key).send_json(body).map_err(why)?.into_json().map_err(|_| "Dữ liệu trả về không đọc được.".to_string())?;
    let text: String = v["candidates"][0]["content"]["parts"].as_array().map(|p| p.iter().filter_map(|x| x["text"].as_str()).collect()).unwrap_or_default();
    if text.trim().is_empty() { Err("Gemini không trả lời câu này.".into()) } else { Ok(text.trim().to_string()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_links() {
        assert_eq!(calendar_link(" webcal://example.com/a.ics ").as_deref(), Ok("https://example.com/a.ics"));
        assert!(calendar_link("https://calendar.google.com/calendar/ical/x/private-y/basic.ics").is_ok());
        for bad in ["", "http://example.com/a.ics", "https://calendar.google.com/calendar/u/0/r", "xin chào"] {
            assert!(calendar_link(bad).is_err(), "{bad}");
        }
    }
}
