//! Adding events to Google Calendar without a Google app of one's own: a few lines of script that the person
//! puts in their own Google account. Vòm sends an event to it and it writes the event down. The script only
//! listens to whoever knows a random key, so its address alone opens nothing.
use crate::{core::ics::Event, google::{self, Fail}, live::Hub};
use chrono::{Local, NaiveDateTime, TimeZone};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{sync::{Arc, OnceLock}, time::{Duration, Instant}};

type R<T> = Result<T, String>;

/// Google's page for a new script.
pub const NEW: &str = "https://script.google.com/home/projects/create";

pub struct Bridge {
    pub url: String,
    pub key: String,
}

pub fn new_key() -> R<String> {
    google::random().map_err(|e| e.text())
}

/// What the person pastes into Google's page.
pub fn script(key: &str) -> String {
    include_str!("bridge.js").replace("{KEY}", key)
}

/// The script's address, if that is what was copied. `Err` says what is wrong with a near miss.
pub fn copied(s: &str) -> Option<R<String>> {
    let s = s.trim();
    let rest = s.strip_prefix("https://script.google.com/")?;
    if s.contains(char::is_whitespace) || !s.is_ascii() {
        return None;
    }
    let path = rest.split(['?', '#']).next().unwrap_or("");
    let macros = path.starts_with("macros/s/") || path.starts_with("a/macros/");
    match path.rsplit('/').next() {
        Some("exec") if macros => Some(Ok(format!("https://script.google.com/{path}"))),
        Some("dev") if macros => Some(Err("Đó là link thử. Cần link kết thúc bằng /exec trong bảng Triển khai.".into())),
        _ => None,
    }
}

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    // A script that hasn't run for a while takes Google several seconds to wake.
    A.get_or_init(|| ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(6)).timeout(Duration::from_secs(40)).build())
}

impl Bridge {
    fn ask(&self, mut q: Value) -> R<()> {
        const CLOSED: &str = "Google đòi đăng nhập. Triển khai lại, mục Ai có quyền truy cập chọn Bất kỳ ai.";
        q["key"] = json!(self.key);
        // Google answers from another address, which is fetched without the key.
        let r = match agent().post(&self.url).send_json(q) {
            Ok(r) => r,
            Err(ureq::Error::Status(401 | 403, _)) => return Err(CLOSED.into()),
            Err(ureq::Error::Status(404 | 410, _)) => return Err("Đoạn mã không còn trên Google. Kết nối lại nhé.".into()),
            Err(ureq::Error::Status(429, _)) => return Err(Fail::Busy.text()),
            Err(ureq::Error::Status(c, _)) => return Err(format!("Google báo lỗi {c}. Lát nữa thử lại.")),
            Err(ureq::Error::Transport(_)) => return Err("Không kết nối được Google. Kiểm tra mạng.".into()),
        };
        if r.get_url().starts_with("https://accounts.google.com/") {
            return Err(CLOSED.into());
        }
        let v: Value = r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).ok_or("Đoạn mã chưa chạy được. Dán lại cả đoạn, lưu, rồi triển khai lại.")?;
        match v["error"].as_str() {
            None if v["ok"] == true => Ok(()),
            Some("key") => Err("Đoạn mã trên Google không khớp với máy này. Chép lại mã và triển khai lại.".into()),
            why => Err(format!("Google báo: {}", why.unwrap_or("không rõ").chars().take(120).collect::<String>())),
        }
    }

    pub fn hello(&self) -> R<()> {
        self.ask(json!({ "do": "hello" }))
    }

    pub fn add(&self, title: &str, start: NaiveDateTime, end: NaiveDateTime) -> R<Event> {
        let ms = |t: NaiveDateTime| Local.from_local_datetime(&t).earliest().map(|t| t.timestamp_millis()).ok_or("Giờ này không có thật ở múi giờ của máy.");
        let (s, e) = (ms(start)?, ms(end)?);
        // The same event sent again after a lost answer is recognised by this and not written twice.
        let id = Sha256::digest(format!("{s} {e} {title}"))[..12].iter().map(|b| format!("{b:02x}")).collect::<String>();
        self.ask(json!({ "do": "add", "id": id, "title": title, "start": s, "end": e }))?;
        Ok(Event { title: title.into(), place: String::new(), start, end, all_day: false, link: String::new() })
    }
}

impl Hub {
    /// Watches for the script's address to be copied, for fifteen minutes at most and only while waiting.
    pub fn await_script(&self, key: String) {
        let round = {
            let mut l = self.lock();
            (l.bridge_wait, l.bridge_err) = (true, String::new());
            l.bridge_round += 1;
            l.bridge_round
        };
        self.go(move |h| {
            let mut last = String::new();
            // The address found, and when it was last tried. Someone fixing a setting on Google's page keeps
            // the same address, so it is tried again on its own.
            let mut found: Option<(String, Instant)> = None;
            for _ in 0..2250 {
                let failed = {
                    let l = h.lock();
                    if !l.bridge_wait || l.bridge_round != round {
                        return;
                    }
                    !l.bridge_busy && !l.bridge_err.is_empty()
                };
                if let Some((url, at)) = found.as_mut().filter(|f| failed && f.1.elapsed() > Duration::from_secs(8)) {
                    *at = Instant::now();
                    h.try_script(url.clone(), key.clone());
                }
                if let Some(t) = crate::platform::clipboard_text().filter(|t| *t != last) {
                    match copied(&t) {
                        Some(Ok(url)) => {
                            found = Some((url.clone(), Instant::now()));
                            h.try_script(url, key.clone());
                        }
                        Some(Err(e)) => h.set(|l| l.bridge_err = e),
                        None => {}
                    }
                    last = t;
                }
                std::thread::sleep(Duration::from_millis(400));
            }
            h.set(|l| l.bridge_wait = false);
        });
    }

    /// Asks the script at this address to say hello, and keeps it if it does.
    pub fn try_script(&self, url: String, key: String) {
        let round = {
            let mut l = self.lock();
            l.bridge_busy = true;
            l.bridge_round
        };
        self.go(move |h| {
            let b = Bridge { url, key };
            let r = b.hello();
            h.set(|l| {
                if l.bridge_round != round {
                    return;
                }
                l.bridge_busy = false;
                match r {
                    Ok(()) => {
                        l.bridge_err.clear();
                        l.bridge_wait = false;
                        l.bridge_new = Some(b.url.clone());
                        l.bridge = Some(Arc::new(b));
                    }
                    Err(e) => l.bridge_err = e,
                }
            });
        });
    }

    /// Stops waiting, and forgets the script.
    pub fn bridge_stop(&self) {
        let mut l = self.lock();
        l.bridge_round += 1;
        (l.bridge_wait, l.bridge_busy, l.bridge_err, l.bridge) = (false, false, String::new(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::{Read, Write}, net::TcpListener, sync::mpsc};

    /// Stands in for Google: takes the event, then sends the caller elsewhere for the answer, as Google does.
    fn fake(says: &'static str) -> (String, mpsc::Receiver<String>) {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", door.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        let there = at.clone();
        std::thread::spawn(move || {
            for c in door.incoming() {
                let mut c = c.unwrap();
                let (mut buf, mut part) = (vec![], [0u8; 4096]);
                loop {
                    let n = c.read(&mut part).unwrap_or(0);
                    buf.extend_from_slice(&part[..n]);
                    let t = String::from_utf8_lossy(&buf).into_owned();
                    let whole = t.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let len = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap())).unwrap_or(0);
                        body.len() >= len
                    });
                    if n == 0 || whole {
                        break;
                    }
                }
                let t = String::from_utf8_lossy(&buf).into_owned();
                let _ = if t.starts_with("POST") {
                    write!(c, "HTTP/1.1 302 Found\r\nLocation: {there}/echo\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                } else {
                    write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{says}", says.len())
                };
                let _ = tx.send(t);
            }
        });
        (format!("{at}/exec"), rx)
    }

    #[test]
    fn addresses() {
        let good = "https://script.google.com/macros/s/AKfy_c-1/exec";
        assert_eq!(copied(&format!(" {good}\r\n")), Some(Ok(good.into())));
        assert_eq!(copied(&format!("{good}?x=1")), Some(Ok(good.into())));
        assert!(copied("https://script.google.com/a/macros/truong.edu.vn/s/AK/exec").unwrap().is_ok());
        assert!(copied("https://script.google.com/macros/s/AK/dev").unwrap().is_err());
        for other in ["", "AKfy_c-1", "https://script.google.com/home/projects/1/edit", "https://script.google.com.evil.com/macros/s/A/exec", "http://script.google.com/macros/s/A/exec", "xem https://script.google.com/macros/s/A/exec nhé", &script("k")] {
            assert_eq!(copied(other), None, "{other}");
        }
    }

    #[test]
    fn sends_an_event() {
        let (url, seen) = fake(r#"{"ok":true}"#);
        let b = Bridge { url, key: "khóa".into() };
        let nine = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap().and_hms_opt(9, 0, 0).unwrap();
        let e = b.add("Họp \"nhóm\"", nine, nine + chrono::Duration::hours(1)).unwrap();
        assert_eq!((e.title.as_str(), e.start), ("Họp \"nhóm\"", nine));
        let (sent, fetched) = (seen.recv().unwrap(), seen.recv().unwrap());
        let v: Value = serde_json::from_str(sent.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!((v["key"].as_str(), v["do"].as_str(), v["title"].as_str()), (Some("khóa"), Some("add"), Some("Họp \"nhóm\"")));
        assert_eq!(v["end"].as_i64().unwrap() - v["start"].as_i64().unwrap(), 3_600_000);
        assert_eq!(v["start"].as_i64().unwrap(), Local.from_local_datetime(&nine).unwrap().timestamp_millis());
        assert!(fetched.starts_with("GET /echo") && !fetched.contains("khóa"), "the key goes to one place only");
    }

    #[test]
    fn says_what_is_wrong() {
        let say = |s| Bridge { url: fake(s).0, key: "k".into() }.hello().unwrap_err();
        assert!(say(r#"{"error":"key"}"#).contains("không khớp"));
        assert!(say("<html>").contains("Dán lại"));
        assert!(say(r#"{"error":"Exception: quota"}"#).contains("quota"));
        assert!(say("{}").contains("không rõ"));
    }

    #[test]
    fn keeps_a_script_that_answers() {
        let (h, _rx) = Hub::new(egui::Context::default());
        h.lock().bridge_wait = true;
        h.try_script(fake(r#"{"ok":true}"#).0, "k".into());
        for _ in 0..100 {
            if !h.lock().bridge_busy { break }
            std::thread::sleep(Duration::from_millis(50));
        }
        let l = h.lock();
        assert!(l.bridge.is_some() && l.bridge_new.is_some() && !l.bridge_wait && l.bridge_err.is_empty());
    }

    #[test]
    fn the_script_carries_the_key() {
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        assert!(a != b && a.len() >= 40 && script(&a).contains(&format!("'{a}'")) && !script(&a).contains("{KEY}"));
    }

    /// Vietnamese and line ends must come through the clipboard whole, or Google won't run the script.
    #[cfg(windows)]
    #[test]
    fn copies_the_script() {
        let text = script("k");
        let copied = (0..20).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            crate::platform::copy_text(&text) && crate::platform::clipboard_text().is_some_and(|t| t.replace("\r\n", "\n") == text)
        });
        assert!(copied, "{:?}", crate::platform::clipboard_text());
    }
}
