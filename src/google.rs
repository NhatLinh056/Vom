//! Google Calendar through the person's own sign-in: reads every few seconds, adds events.
//! The app holds no password. Google hands over a token, kept sealed by Windows, that can be withdrawn any time.
use crate::{core::ics::Event, live::{Hub, Toast}};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::{Read, Write}, net::{TcpListener, TcpStream}, sync::{Arc, Mutex}, time::{Duration, Instant}};

/// Google's one-page setup for an app only its maker uses: no review, and the sign-in doesn't lapse weekly.
pub const CONSOLE: &str = "https://console.cloud.google.com/auth/overview/personal?apis=ws&clientType=desktop";
pub const ENABLE: &str = "https://console.cloud.google.com/apis/library/calendar-json.googleapis.com";
pub const NOT_ENABLED: &str = "Google Calendar API chưa bật trong dự án này.";
const EVENTS: &str = "https://www.googleapis.com/auth/calendar.events";
const LIST: &str = "https://www.googleapis.com/auth/calendar.calendarlist.readonly";
const FIELDS: &str = "nextPageToken,nextSyncToken,items(id,status,summary,location,htmlLink,eventType,start,end,attendees(self,responseStatus))";

/// Where Google is. Tests put a stand-in here.
#[derive(Clone)]
pub struct Hosts {
    pub auth: String,
    pub token: String,
    pub revoke: String,
    pub api: String,
}

impl Default for Hosts {
    fn default() -> Self {
        Self {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            revoke: "https://oauth2.googleapis.com/revoke".into(),
            api: "https://www.googleapis.com/calendar/v3".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    /// The sign-in is over; only the person can renew it.
    SignedOut,
    /// The change list expired; start from a full download.
    Stale,
    Busy,
    Other(String),
}

impl Fail {
    pub fn text(&self) -> String {
        match self {
            Fail::SignedOut => "Phiên đăng nhập Google đã hết. Đăng nhập lại nhé.".into(),
            Fail::Busy => "Google đang giới hạn tốc độ, lát nữa Vòm thử lại.".into(),
            Fail::Stale => "Cần tải lại lịch.".into(),
            Fail::Other(s) => s.clone(),
        }
    }
}

type R<T> = Result<T, Fail>;

/// One signed-in account.
pub struct Account {
    pub hosts: Hosts,
    pub id: String,
    pub secret: String,
    pub refresh: String,
    access: Mutex<Option<(String, Instant)>>,
}

fn agent() -> &'static ureq::Agent {
    static A: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    A.get_or_init(|| ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(6)).timeout(Duration::from_secs(20)).build())
}

fn fail(e: ureq::Error) -> Fail {
    let (code, body) = match e {
        ureq::Error::Status(c, r) => (c, r.into_json::<Value>().unwrap_or_default()),
        ureq::Error::Transport(_) => return Fail::Other("Không kết nối được Google. Kiểm tra mạng.".into()),
    };
    let reason = body["error"]["errors"][0]["reason"].as_str().unwrap_or("");
    let grant = body["error"].as_str().unwrap_or("");
    match (code, reason, grant) {
        (401, _, "") | (_, _, "invalid_grant") => Fail::SignedOut,
        (_, _, "client_user_mismatch") => Fail::Other("Hãy đăng nhập đúng tài khoản Google đã tạo Client ID.".into()),
        (_, _, "invalid_client") => Fail::Other("Google không nhận Client ID hoặc Client secret này.".into()),
        (410, ..) => Fail::Stale,
        (429, ..) | (_, "rateLimitExceeded" | "userRateLimitExceeded" | "quotaExceeded" | "usageLimits", _) => Fail::Busy,
        (_, "accessNotConfigured", _) => Fail::Other(NOT_ENABLED.into()),
        (403, ..) => Fail::Other("Google không cho quyền với lịch này.".into()),
        _ => {
            let why = body["error"]["message"].as_str().or(body["error_description"].as_str()).unwrap_or("không rõ");
            Fail::Other(format!("Google báo lỗi {code}: {why}"))
        }
    }
}

impl Account {
    pub fn new(hosts: Hosts, id: String, secret: String, refresh: String) -> Self {
        Self { hosts, id, secret, refresh, access: Mutex::new(None) }
    }

    fn access(&self) -> R<String> {
        let mut a = self.access.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((t, until)) = a.as_ref().filter(|a| Instant::now() < a.1) {
            let _ = until;
            return Ok(t.clone());
        }
        let mut form = vec![("client_id", self.id.as_str()), ("grant_type", "refresh_token"), ("refresh_token", &self.refresh)];
        if !self.secret.is_empty() {
            form.push(("client_secret", &self.secret));
        }
        let v: Value = agent().post(&self.hosts.token).send_form(&form).map_err(fail)?.into_json().unwrap_or_default();
        let t = v["access_token"].as_str().ok_or(Fail::Other("Google không trả về mã truy cập.".into()))?.to_string();
        let life = v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(120).max(30);
        *a = Some((t.clone(), Instant::now() + Duration::from_secs(life)));
        Ok(t)
    }

    /// Runs a call with a live token, renewing it once if Google has dropped it early.
    fn call(&self, f: impl Fn(&str) -> Result<ureq::Response, ureq::Error>) -> R<Value> {
        for again in [true, false] {
            match f(&format!("Bearer {}", self.access()?)).map_err(fail) {
                Err(Fail::SignedOut) if again => *self.access.lock().unwrap_or_else(|e| e.into_inner()) = None,
                r => return r?.into_json().map_err(|_| Fail::Other("Dữ liệu từ Google không đọc được.".into())),
            }
        }
        Err(Fail::SignedOut)
    }

    fn get(&self, path: &str, q: &[(&str, &str)]) -> R<Value> {
        self.call(|auth| {
            let mut r = agent().get(&format!("{}{path}", self.hosts.api)).set("Authorization", auth);
            for (k, v) in q {
                r = r.query(k, v);
            }
            r.call()
        })
    }

    pub fn add(&self, title: &str, start: NaiveDateTime, end: NaiveDateTime) -> R<Event> {
        let when = |t: NaiveDateTime| Local.from_local_datetime(&t).earliest().map(|t| json!({ "dateTime": t.to_rfc3339() })).ok_or(Fail::Other("Giờ này không có thật ở múi giờ của máy.".into()));
        let body = json!({ "summary": title, "start": when(start)?, "end": when(end)? });
        let v = self.call(|auth| agent().post(&format!("{}/calendars/primary/events", self.hosts.api)).set("Authorization", auth).send_json(&body))?;
        event(&v).ok_or(Fail::Other("Google trả về sự kiện lạ.".into()))
    }

    pub fn revoke(&self) {
        let _ = agent().post(&self.hosts.revoke).send_form(&[("token", &self.refresh)]);
    }
}

fn time(v: &Value) -> Option<(NaiveDateTime, bool)> {
    if let Some(d) = v["date"].as_str() {
        return Some((d.parse::<NaiveDate>().ok()?.and_hms_opt(0, 0, 0)?, true));
    }
    Some((DateTime::parse_from_rfc3339(v["dateTime"].as_str()?).ok()?.with_timezone(&Local).naive_local(), false))
}

/// `None` for what shouldn't show: cancelled, declined, or only a note of where someone works.
fn event(v: &Value) -> Option<Event> {
    let declined = v["attendees"].as_array().is_some_and(|a| a.iter().any(|p| p["self"] == true && p["responseStatus"] == "declined"));
    if v["status"] == "cancelled" || v["eventType"] == "workingLocation" || declined {
        return None;
    }
    let ((start, all_day), (end, _)) = (time(&v["start"])?, time(&v["end"])?);
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    Some(Event { title: Some(s("summary")).filter(|t| !t.is_empty()).unwrap_or("(Không tên)".into()), place: s("location"), start, end, all_day, link: s("htmlLink") })
}

/// One calendar, kept up to date by asking only for what changed.
pub struct Cal {
    id: String,
    /// The person's own calendars change under their hands; holidays and the like don't.
    own: bool,
    sync: Option<String>,
    day: NaiveDate,
    events: HashMap<String, Event>,
    due: Instant,
}

pub fn calendars(a: &Account) -> R<Vec<Cal>> {
    let v = a.get("/users/me/calendarList", &[("maxResults", "250"), ("fields", "items(id,selected,primary,accessRole)")])?;
    let list = v["items"].as_array().cloned().unwrap_or_default();
    Ok(list.iter().filter(|c| c["selected"] == true || c["primary"] == true).filter_map(|c| {
        let own = matches!(c["accessRole"].as_str(), Some("owner" | "writer"));
        Some(Cal { id: c["id"].as_str()?.into(), own, sync: None, day: NaiveDate::MIN, events: HashMap::new(), due: Instant::now() })
    }).collect())
}

impl Cal {
    /// Brings the calendar up to date. True if anything changed.
    pub fn pull(&mut self, a: &Account, now: NaiveDateTime) -> R<bool> {
        // Repeating events are only spelled out so far ahead, so start afresh once a day.
        if self.day != now.date() {
            self.sync = None;
        }
        match self.fetch(a, now) {
            Err(Fail::Stale) if self.sync.take().is_some() => self.fetch(a, now),
            r => r,
        }
    }

    fn fetch(&mut self, a: &Account, now: NaiveDateTime) -> R<bool> {
        let path = format!("/calendars/{}/events", escape(&self.id));
        let edge = |days: i64| Local.from_local_datetime(&(now + chrono::Duration::days(days))).earliest().map(|t| t.to_rfc3339()).unwrap_or_default();
        let (from, to) = (edge(-62), edge(400));
        let (mut page, mut items) = (String::new(), vec![]);
        let next = loop {
            let mut q = vec![("singleEvents", "true"), ("maxResults", "2500"), ("fields", FIELDS)];
            match &self.sync {
                Some(s) => q.push(("syncToken", s)),
                None => q.extend([("timeMin", from.as_str()), ("timeMax", to.as_str())]),
            }
            if !page.is_empty() {
                q.push(("pageToken", &page));
            }
            let v = a.get(&path, &q)?;
            items.extend(v["items"].as_array().cloned().unwrap_or_default());
            match v["nextPageToken"].as_str() {
                Some(p) => page = p.into(),
                None => break v["nextSyncToken"].as_str().map(str::to_string),
            }
        };
        let fresh = self.sync.is_none();
        let mut events = if fresh { HashMap::new() } else { std::mem::take(&mut self.events) };
        let mut changed = fresh;
        for v in &items {
            let Some(id) = v["id"].as_str() else { continue };
            changed |= match event(v) {
                Some(e) => events.insert(id.into(), e.clone()) != Some(e),
                None => events.remove(id).is_some(),
            };
        }
        (self.events, self.sync, self.day) = (events, next, now.date());
        Ok(changed)
    }
}

/// Follows the account until it is signed out or replaced.
pub fn follow(h: Hub, a: Arc<Account>) {
    let current = |h: &Hub| h.lock().google.as_ref().is_some_and(|g| Arc::ptr_eq(g, &a));
    let mut cals: Vec<Cal> = vec![];
    let mut listed: Option<Instant> = None;
    while current(&h) {
        let round = (|| {
            let mut changed = false;
            if listed.is_none_or(|t| t.elapsed() > Duration::from_secs(600)) {
                let mut new = calendars(&a)?;
                for c in &mut new {
                    // Keep what is already known about calendars that are still there.
                    if let Some(i) = cals.iter().position(|o| o.id == c.id) {
                        *c = Cal { own: c.own, ..cals.swap_remove(i) };
                    }
                }
                changed = !cals.is_empty();
                (cals, listed) = (new, Some(Instant::now()));
            }
            let pace = if h.lock().fullscreen { 30 } else { 5 };
            for c in cals.iter_mut().filter(|c| Instant::now() >= c.due) {
                c.due = Instant::now() + Duration::from_secs(if c.own { pace } else { 300 });
                changed |= match c.pull(&a, Local::now().naive_local()) {
                    // One calendar that can't be read shouldn't stop the others.
                    Err(Fail::Other(_)) if !c.own => false,
                    r => r?,
                };
            }
            Ok(changed)
        })();
        let mut l = h.lock();
        if !l.google.as_ref().is_some_and(|g| Arc::ptr_eq(g, &a)) {
            return;
        }
        let mut wait = Duration::from_secs(5);
        let err = match &round {
            Ok(_) => String::new(),
            Err(Fail::Busy) => { wait = Duration::from_secs(60); Fail::Busy.text() }
            Err(Fail::SignedOut) => {
                l.google = None;
                l.google_lost = true;
                Fail::SignedOut.text()
            }
            Err(e) => { wait = Duration::from_secs(15); e.text() }
        };
        // Even a round that failed half way may have brought news.
        let news = round != Ok(false);
        if news {
            l.set_google_events(cals.iter().flat_map(|c| c.events.values().cloned()).collect());
        }
        let wake = news || l.google_err != err || l.google_cals != cals.len();
        (l.google_err, l.google_cals) = (err, cals.len());
        drop(l);
        if wake {
            h.ctx.request_repaint();
        }
        let since = Instant::now();
        while since.elapsed() < wait && current(&h) {
            std::thread::sleep(Duration::from_millis(250));
            if std::mem::take(&mut h.lock().google_poke) {
                cals.iter_mut().filter(|c| c.own).for_each(|c| c.due = Instant::now());
                break;
            }
        }
    }
}

// ---------- signing in ----------

fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(if b[i] == b'+' { b' ' } else { b[i] }));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn base64url(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    b.chunks(3).flat_map(|c| {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..=c.len()).map(move |i| A[(n >> (18 - 6 * i) & 63) as usize] as char)
    }).collect()
}

pub fn random() -> R<String> {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).map_err(|_| Fail::Other("Windows không tạo được số ngẫu nhiên.".into()))?;
    Ok(base64url(&b))
}

/// Client ID and secret out of whatever was pasted: the ID, the secret, or Google's downloaded JSON.
pub fn client(s: &str) -> (Option<String>, Option<String>) {
    let s = s.trim();
    if let Ok(v) = serde_json::from_str::<Value>(s) {
        let v = if v["installed"].is_object() { &v["installed"] } else { &v };
        let k = |k: &str| v[k].as_str().map(str::to_string);
        return (k("client_id"), k("client_secret"));
    }
    if s.ends_with(".apps.googleusercontent.com") && !s.contains(char::is_whitespace) {
        (Some(s.into()), None)
    } else if s.len() >= 16 && s.is_ascii() && !s.contains(char::is_whitespace) && !s.contains(['/', '@', '{']) {
        (None, Some(s.into()))
    } else {
        (None, None)
    }
}

/// Opens Google's own sign-in page in the browser and waits for it to come back. `live` false gives up.
pub fn sign_in(hosts: Hosts, id: &str, secret: &str, show: impl Fn(&str) -> bool, live: impl Fn() -> bool) -> R<Account> {
    let oops = |s: &str| Fail::Other(s.into());
    let door = TcpListener::bind("127.0.0.1:0").map_err(|_| oops("Không mở được cổng để nhận kết quả đăng nhập."))?;
    let back = format!("http://127.0.0.1:{}", door.local_addr().map_err(|_| oops("Không mở được cổng."))?.port());
    door.set_nonblocking(true).map_err(|_| oops("Không mở được cổng."))?;
    let (verifier, state) = (random()?, random()?);
    let url = format!("{}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&state={state}&access_type=offline&prompt=consent",
        hosts.auth, escape(id), escape(&back), escape(&format!("{EVENTS} {LIST}")), base64url(&Sha256::digest(verifier.as_bytes())));
    if !show(&url) {
        return Err(oops("Không mở được trình duyệt."));
    }
    let began = Instant::now();
    let code = loop {
        if !live() {
            return Err(oops(""));
        }
        if began.elapsed() > Duration::from_secs(300) {
            return Err(oops("Chờ đăng nhập quá 5 phút. Bấm đăng nhập lại nhé."));
        }
        match door.accept() {
            Ok((c, _)) => {
                if let Some(r) = answer(c, &state) {
                    break r.map_err(|e| oops(if e == "access_denied" { "Google chưa được cấp quyền." } else { "Google không cho đăng nhập." }))?;
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(80)),
        }
    };
    let mut form = vec![("client_id", id), ("code", &code), ("code_verifier", &verifier), ("grant_type", "authorization_code"), ("redirect_uri", &back)];
    if !secret.is_empty() {
        form.push(("client_secret", secret));
    }
    let v: Value = agent().post(&hosts.token).send_form(&form).map_err(fail)?.into_json().unwrap_or_default();
    // The consent page lets people untick each permission.
    if !v["scope"].as_str().is_some_and(|s| [EVENTS, LIST].iter().all(|w| s.split(' ').any(|x| x == *w))) {
        return Err(oops("Thiếu quyền. Đăng nhập lại và tích đủ cả hai ô về lịch."));
    }
    let refresh = v["refresh_token"].as_str().ok_or(oops("Google không trả về mã đăng nhập."))?;
    Ok(Account::new(hosts, id.into(), secret.into(), refresh.into()))
}

/// Reads one browser request. `None` if it wasn't Google coming back with our `state`.
fn answer(mut c: TcpStream, state: &str) -> Option<Result<String, String>> {
    let _ = c.set_nonblocking(false);
    let _ = c.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = vec![];
    let mut part = [0u8; 2048];
    while buf.len() < 16_384 && !buf.windows(2).any(|w| w == b"\r\n") {
        match c.read(&mut part) {
            Ok(n) if n > 0 => buf.extend_from_slice(&part[..n]),
            _ => break,
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let query = text.lines().next()?.split(' ').nth(1)?.split_once('?').map_or("", |q| q.1).to_string();
    let get = |k: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == k).map(|p| unescape(p.1));
    let r = if get("state").as_deref() == Some(state) { get("code").map(Ok).or_else(|| get("error").map(Err)) } else { None };
    let (status, say) = match &r {
        Some(Ok(_)) => ("200 OK", "Xong rồi. Đóng trang này và quay lại Vòm nhé."),
        Some(Err(_)) => ("200 OK", "Chưa đăng nhập được. Quay lại Vòm để thử lại."),
        None => ("404 Not Found", "Không có gì ở đây."),
    };
    let page = format!("<!doctype html><meta charset=utf-8><title>Vòm</title><body style=\"background:#080707;color:#f0e8d9;font:20px 'Segoe UI',sans-serif;display:grid;place-items:center;height:90vh\"><p>{say}</p>");
    let _ = write!(c, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
    r
}

impl Hub {
    pub fn google_sign_in(&self, id: String, secret: String) {
        let round = {
            let mut l = self.lock();
            l.google_round += 1;
            (l.google_waiting, l.google_err) = (true, String::new());
            l.google_round
        };
        self.go(move |h| {
            let r = sign_in(Hosts::default(), &id, &secret, |u| open::that_detached(u).is_ok(), || h.lock().google_round == round);
            let mut l = h.lock();
            if l.google_round != round {
                return;
            }
            l.google_waiting = false;
            match r {
                Ok(a) => {
                    let a = Arc::new(a);
                    l.google_new = Some(a.refresh.clone());
                    drop(l);
                    h.google_start(a);
                }
                Err(e) => l.google_err = e.text(),
            }
            h.ctx.request_repaint();
        });
    }

    pub fn google_start(&self, a: Arc<Account>) {
        self.lock().google = Some(a.clone());
        self.go(move |h| follow(h, a));
    }

    /// Stops waiting for a sign-in, or signs out and tells Google to forget the token.
    pub fn google_stop(&self) {
        let old = {
            let mut l = self.lock();
            l.google_round += 1;
            (l.google_waiting, l.google_err, l.google_cals) = (false, String::new(), 0);
            l.set_google_events(vec![]);
            l.google.take()
        };
        if let Some(a) = old {
            self.go(move |_| a.revoke());
        }
    }

    pub fn google_add(&self, typed: String, title: String, start: NaiveDateTime, end: NaiveDateTime) {
        let (a, b) = { let l = self.lock(); (l.google.clone(), l.bridge.clone()) };
        if a.is_none() && b.is_none() {
            return;
        }
        self.lock().adding = true;
        self.go(move |h| {
            let r = match (&a, &b) {
                (Some(a), _) => a.add(&title, start, end).map_err(|e| e.text()),
                (_, Some(b)) => b.add(&title, start, end),
                _ => return,
            };
            h.set(|l| {
                l.adding = false;
                match r {
                    Ok(e) => {
                        l.google_poke = true;
                        l.sent_event(e);
                        l.toast(Toast::Info { title: "Đã lên Google Calendar".into(), detail: format!("{} {}", start.format("%H:%M %d/%m"), title) });
                    }
                    Err(e) => l.add_failed = Some((typed, e)),
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// A pretend Google: hands each request to `f` and sends back what it says.
    fn fake(f: impl Fn(&str, &str) -> (u16, Value) + Send + 'static) -> Hosts {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", door.local_addr().unwrap());
        std::thread::spawn(move || {
            for c in door.incoming() {
                let mut c = c.unwrap();
                let (mut buf, mut part) = (vec![], [0u8; 4096]);
                let (line, body) = loop {
                    let n = c.read(&mut part).unwrap_or(0);
                    buf.extend_from_slice(&part[..n]);
                    let t = String::from_utf8_lossy(&buf).into_owned();
                    if let Some((head, body)) = t.split_once("\r\n\r\n") {
                        let len = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap())).unwrap_or(0);
                        let chunked = head.to_lowercase().contains("transfer-encoding: chunked");
                        if n == 0 || (chunked && body.ends_with("0\r\n\r\n")) || (!chunked && body.len() >= len) {
                            break (head.lines().next().unwrap().to_string(), body.to_string());
                        }
                    }
                    if n == 0 {
                        break (String::new(), String::new());
                    }
                };
                let (code, v) = f(&unescape(&line), &unescape(&body));
                let v = v.to_string();
                let _ = write!(c, "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{v}", v.len());
            }
        });
        Hosts { auth: format!("{at}/auth"), token: format!("{at}/token"), revoke: format!("{at}/revoke"), api: format!("{at}/api") }
    }
    fn item(id: &str, title: &str, h: u32) -> Value {
        json!({ "id": id, "summary": title, "start": { "dateTime": format!("2026-12-30T{h:02}:00:00Z") }, "end": { "dateTime": format!("2026-12-30T{h:02}:30:00Z") } })
    }

    #[test]
    fn small_parts() {
        assert_eq!((base64url(b"\xff\xfe\xfd"), base64url(b"a"), base64url(b"ab")), ("__79".into(), "YQ".into(), "YWI".into()));
        // The worked example in RFC 7636.
        assert_eq!(base64url(&Sha256::digest(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(unescape(&escape("vi#holiday@x.com é")), "vi#holiday@x.com é");
        assert_eq!(unescape("a%2Fb%zz+c%"), "a/b%zz c%");
        let id = "12-ab.apps.googleusercontent.com";
        assert_eq!(client(&format!(" {id} ")), (Some(id.into()), None));
        assert_eq!(client("GOCSPX-abcdefghijkl"), (None, Some("GOCSPX-abcdefghijkl".into())));
        assert_eq!(client(&format!(r#"{{"installed":{{"client_id":"{id}","client_secret":"s"}}}}"#)), (Some(id.into()), Some("s".into())));
        assert_eq!(client("https://calendar.google.com/x"), (None, None));
    }

    #[test]
    fn signs_in_through_the_browser() {
        let hosts = fake(|line, body| {
            assert!(line.starts_with("POST /token") && body.contains("code=c/1") && body.contains("code_verifier=") && body.contains("client_secret=shh"), "{line} {body}");
            (200, json!({ "refresh_token": "r1", "scope": format!("{LIST} {EVENTS}") }))
        });
        let (tx, rx) = mpsc::channel::<String>();
        let browser = std::thread::spawn(move || {
            let url = rx.recv().unwrap();
            let q = |k: &str| unescape(url.split(['?', '&']).find_map(|p| p.strip_prefix(&format!("{k}="))).unwrap());
            assert_eq!(q("code_challenge_method"), "S256");
            let ask = |path: &str| ureq::get(&format!("{}/{path}", q("redirect_uri"))).call().map_or_else(|_| 0, |r| r.status());
            // Stray requests and a forged answer must not end the wait.
            assert_eq!((ask("favicon.ico"), ask("?code=evil&state=guess")), (0, 0));
            assert_eq!(ask(&format!("?state={}&code=c%2F1", q("state"))), 200);
        });
        let a = sign_in(hosts, "me", "shh", |u| tx.send(u.into()).is_ok(), || true).unwrap();
        browser.join().unwrap();
        assert_eq!(a.refresh, "r1");
        assert!(sign_in(Hosts::default(), "me", "", |_| true, || false).is_err());
    }

    #[test]
    fn follows_changes_and_adds() {
        let step = Mutex::new(0);
        let hosts = fake(move |line, body| {
            if line.starts_with("POST /token") {
                return (200, json!({ "access_token": "t", "expires_in": 3600 }));
            }
            if line.starts_with("POST /api/calendars/primary/events") {
                assert!(body.contains("\"summary\":\"Họp nhóm\"") && body.contains("T09:00:00"), "{body}");
                return (200, item("n", "Họp nhóm", 9));
            }
            if line.contains("calendarList") {
                return (200, json!({ "items": [{ "id": "a@b", "primary": true, "accessRole": "owner" }, { "id": "x", "accessRole": "owner" }, { "id": "vi#holiday", "selected": true, "accessRole": "reader" }] }));
            }
            let mut n = step.lock().unwrap();
            *n += 1;
            match *n {
                1 => { assert!(line.contains("timeMin=") && !line.contains("syncToken")); (200, json!({ "items": [item("1", "A", 3)], "nextPageToken": "p2" })) }
                2 => { assert!(line.contains("pageToken=p2")); (200, json!({ "items": [item("2", "B", 4), { "id": "3", "status": "cancelled" }], "nextSyncToken": "s1" })) }
                3 => { assert!(line.contains("syncToken=s1") && !line.contains("timeMin")); (200, json!({ "items": [], "nextSyncToken": "s2" })) }
                4 => (200, json!({ "items": [{ "id": "1", "status": "cancelled" }, item("2", "B dời", 5)], "nextSyncToken": "s3" })),
                5 => (410, json!({ "error": { "code": 410 } })),
                6 => { assert!(line.contains("timeMin=")); (200, json!({ "items": [item("9", "Z", 6)], "nextSyncToken": "s4" })) }
                _ => (403, json!({ "error": { "errors": [{ "reason": "rateLimitExceeded" }] } })),
            }
        });
        let a = Account::new(hosts, "me".into(), "".into(), "r".into());
        let mut cals = calendars(&a).unwrap();
        assert_eq!(cals.iter().map(|c| (c.id.as_str(), c.own)).collect::<Vec<_>>(), [("a@b", true), ("vi#holiday", false)]);
        let now = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap().and_hms_opt(12, 0, 0).unwrap();
        let c = &mut cals[0];
        let titles = |c: &Cal| { let mut v: Vec<_> = c.events.values().map(|e| e.title.clone()).collect(); v.sort(); v };
        assert_eq!((c.pull(&a, now), titles(c)), (Ok(true), vec!["A".into(), "B".into()]));
        assert_eq!(c.pull(&a, now), Ok(false));
        assert_eq!((c.pull(&a, now), titles(c)), (Ok(true), vec!["B dời".to_string()]));
        assert_eq!((c.pull(&a, now), titles(c)), (Ok(true), vec!["Z".to_string()]));
        assert_eq!((c.pull(&a, now), titles(c)), (Err(Fail::Busy), vec!["Z".to_string()]));
        let nine = now.date().and_hms_opt(9, 0, 0).unwrap();
        assert_eq!(a.add("Họp nhóm", nine, nine + chrono::Duration::hours(1)).unwrap().title, "Họp nhóm");
    }

    #[test]
    fn a_withdrawn_sign_in_ends() {
        let hosts = fake(|_, _| (400, json!({ "error": "invalid_grant" })));
        let (h, _rx) = Hub::new(egui::Context::default());
        let a = Arc::new(Account::new(hosts, "me".into(), "".into(), "r".into()));
        h.lock().google = Some(a.clone());
        follow(h.clone(), a);
        let l = h.lock();
        assert!(l.google.is_none() && l.google_lost && !l.google_err.is_empty());
    }

    #[test]
    fn hides_what_should_not_show() {
        let mut v = item("1", "A", 3);
        assert!(event(&v).is_some());
        v["attendees"] = json!([{ "self": true, "responseStatus": "declined" }]);
        assert!(event(&v).is_none());
        let day = json!({ "id": "d", "start": { "date": "2026-12-30" }, "end": { "date": "2026-12-31" } });
        let e = event(&day).unwrap();
        assert!(e.all_day && e.title == "(Không tên)" && e.on(NaiveDate::from_ymd_opt(2026, 12, 30).unwrap()) && !e.on(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()));
    }
}
