//! Settings and personal data, kept as two JSON files in the user's own folder.
use crate::platform;
use chrono::{Local, NaiveDate, NaiveDateTime};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::sync::{atomic::{AtomicBool, Ordering}, mpsc, OnceLock};
use std::{collections::BTreeMap, fs, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Tab {
    Home,
    Music,
    Today,
    Timer,
    Shelf,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PetWhen {
    Never,
    Open,
    Always,
}

/// Which pet: Đóm the lantern, or Mây the cat. A test build had a hamster in the cat's place.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PetKind {
    Dom,
    #[serde(alias = "Bun")]
    Cat,
}

/// Every tab a person can show, hide or move. Settings isn't here because it must stay reachable.
pub const TABS: [Tab; 5] = [Tab::Home, Tab::Music, Tab::Today, Tab::Timer, Tab::Shelf];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Order of the tab strip, and whether each tab shows.
    #[serde(deserialize_with = "known_tabs")]
    pub tabs: Vec<(Tab, bool)>,
    pub pet: PetWhen,
    pub pet_kind: PetKind,
    /// Private calendar links, sealed by the OS for this account because anyone holding one can read the calendar.
    pub calendars: Vec<String>,
    /// The person's own Google app, and the sealed token their sign-in gave.
    pub google_id: String,
    pub google_secret_sealed: String,
    pub google_token_sealed: String,
    /// The person's own script on Google: its address and the key it answers to, both sealed.
    pub script_url_sealed: String,
    pub script_key_sealed: String,
    pub monitor: usize,
    pub open_on_hover: bool,
    pub hide_on_fullscreen: bool,
    pub lyrics: bool,
    /// The person's quick on and off for seeing lyrics at all.
    pub show_lyrics: bool,
    pub lyrics_in_notch: bool,
    /// Show what is playing on the closed notch.
    pub music_in_notch: bool,
    /// The pet shows up now and then of its own accord.
    pub pet_visits: bool,
    pub popups: bool,
    pub privacy_dots: bool,
    pub autostart: bool,
    pub city: String,
    pub focus_min: u32,
    pub break_min: u32,
    pub water_goal: u32,
    pub water_every_min: u32,
    /// How often to bring up tasks whose time has passed. 0 leaves only the mark on the notch.
    pub nag_every_min: u32,
    pub downloads: bool,
    /// Count glasses of water on the Home tab.
    pub water: bool,
    /// The mouse wheel goes from tab to tab.
    pub wheel_tabs: bool,
    pub auto_update: bool,
    /// The version that last ran here, to say so once when it changes.
    pub version: String,
}

/// Skips tabs this version doesn't have, so one dropped tab can't cost someone all their settings.
fn known_tabs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<(Tab, bool)>, D::Error> {
    let all = Vec::<(serde_json::Value, bool)>::deserialize(d)?;
    Ok(all.into_iter().filter_map(|(t, on)| Some((serde_json::from_value(t).ok()?, on))).collect())
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tabs: TABS.map(|t| (t, true)).to_vec(),
            pet: PetWhen::Open,
            pet_kind: PetKind::Dom,
            calendars: vec![],
            google_id: String::new(),
            google_secret_sealed: String::new(),
            google_token_sealed: String::new(),
            script_url_sealed: String::new(),
            script_key_sealed: String::new(),
            monitor: 0,
            open_on_hover: true,
            hide_on_fullscreen: true,
            lyrics: true,
            show_lyrics: true,
            lyrics_in_notch: true,
            music_in_notch: true,
            pet_visits: true,
            popups: true,
            privacy_dots: true,
            autostart: false,
            city: String::new(),
            focus_min: 25,
            break_min: 5,
            water_goal: 8,
            water_every_min: 0,
            nag_every_min: 15,
            downloads: true,
            water: true,
            wheel_tabs: true,
            auto_update: true,
            version: String::new(),
        }
    }
}

impl Settings {
    /// Repairs a list that came from an older version or was edited by hand.
    pub fn tidy(mut self) -> Self {
        let mut seen = vec![];
        self.tabs.retain(|t| TABS.contains(&t.0) && !seen.contains(&t.0) && { seen.push(t.0); true });
        self.tabs.extend(TABS.iter().filter(|t| !seen.contains(t)).map(|t| (*t, true)));
        if !self.tabs.iter().any(|t| t.1) {
            self.tabs[0].1 = true;
        }
        self
    }
    pub fn shown(&self) -> impl Iterator<Item = Tab> + '_ {
        self.tabs.iter().filter(|t| t.1).map(|t| t.0)
    }
    /// Shows or hides a tab. The last one left stays.
    pub fn flip_tab(&mut self, t: Tab) -> bool {
        let only = self.shown().count() == 1;
        match self.tabs.iter_mut().find(|x| x.0 == t) {
            Some(x) if !(x.1 && only) => { x.1 ^= true; true }
            _ => false,
        }
    }
    pub fn move_tab(&mut self, t: Tab, to: usize) -> bool {
        match self.tabs.iter().position(|x| x.0 == t) {
            Some(i) if i != to && to < self.tabs.len() => { let x = self.tabs.remove(i); self.tabs.insert(to, x); true }
            _ => false,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Task {
    pub title: String,
    pub due: Option<NaiveDateTime>,
    pub done: bool,
    #[serde(default)]
    pub reminded: bool,
}

impl Task {
    pub fn late(&self, wall: NaiveDateTime) -> bool {
        !self.done && self.due.is_some_and(|d| d <= wall)
    }
    /// Asks for it again a little later, bell included.
    pub fn snooze(&mut self, wall: NaiveDateTime) {
        self.due = Some(wall + chrono::Duration::minutes(15));
        self.reminded = false;
    }
}

/// "20p", "3g", "2 ngày": short enough for the closed notch.
pub fn ago(from: NaiveDateTime, wall: NaiveDateTime) -> String {
    match (wall - from).num_minutes().max(1) {
        m @ 0..=59 => format!("{m}p"),
        m @ 60..=1439 => format!("{}g", m / 60),
        m => format!("{} ngày", m / 1440),
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub tasks: Vec<Task>,
    /// From versions that had a notes tab. Kept so saving never erases what someone wrote.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
    pub shelf: Vec<PathBuf>,
    /// From versions that had a clipboard tab. Kept so saving never erases what someone pinned.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pinned_clips: Vec<String>,
    pub water: BTreeMap<NaiveDate, u32>,
    pub focus: BTreeMap<NaiveDate, u32>,
}

impl Data {
    pub fn water_today(&self) -> u32 {
        self.water.get(&Local::now().date_naive()).copied().unwrap_or(0)
    }
    /// Tasks whose time came and went undone, the longest waiting first.
    pub fn late(&self, wall: NaiveDateTime) -> Vec<&Task> {
        let mut l: Vec<_> = self.tasks.iter().filter(|t| t.late(wall)).collect();
        l.sort_by_key(|t| t.due);
        l
    }
    pub fn focus_today(&self) -> u32 {
        self.focus.get(&Local::now().date_naive()).copied().unwrap_or(0)
    }
}

pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("VOM_DIR") {
        return d.into();
    }
    let base = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
    base.unwrap_or_else(|| ".".into()).join("Vom")
}

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    let path = dir().join(name);
    let Ok(text) = fs::read_to_string(&path) else { return T::default() };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        // Keep the unreadable file so nothing the user wrote is lost.
        let _ = fs::copy(&path, path.with_extension("broken.json"));
        T::default()
    })
}

/// Writes beside the old file and swaps, so a crash can't leave half a file.
fn write(name: &str, bytes: &[u8]) -> std::io::Result<()> {
    fs::create_dir_all(dir())?;
    let path = dir().join(name);
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)
}

enum Job {
    Write(&'static str, Vec<u8>),
    Tell(mpsc::Sender<()>),
}

/// Set when the last write didn't work.
pub static SAVE_FAILED: AtomicBool = AtomicBool::new(false);

fn writer() -> &'static mpsc::Sender<Job> {
    static TX: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || for job in rx {
            match job {
                Job::Write(name, bytes) => SAVE_FAILED.store(write(name, &bytes).is_err(), Ordering::Relaxed),
                Job::Tell(done) => { let _ = done.send(()); }
            }
        });
        tx
    })
}

/// Saves on another thread: a virus scanner looking over the file must not hold up a frame.
pub fn save<T: Serialize>(name: &'static str, v: &T) {
    match serde_json::to_vec_pretty(v) {
        Ok(bytes) => { let _ = writer().send(Job::Write(name, bytes)); }
        Err(_) => SAVE_FAILED.store(true, Ordering::Relaxed),
    }
}

/// Waits for everything handed to `save` to be on disk.
pub fn finish() {
    let (tx, rx) = mpsc::channel();
    let _ = writer().send(Job::Tell(tx));
    let _ = rx.recv_timeout(std::time::Duration::from_secs(5));
}

pub fn seal_key(plain: &str) -> String {
    if plain.is_empty() {
        return String::new();
    }
    platform::protect(plain.as_bytes()).map(|b| b.iter().map(|x| format!("{x:02x}")).collect()).unwrap_or_default()
}

pub fn open_key(sealed: &str) -> Option<String> {
    if sealed.is_empty() || !sealed.is_ascii() {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..sealed.len() / 2).map(|i| u8::from_str_radix(&sealed[i * 2..i * 2 + 2], 16).ok()).collect();
    String::from_utf8(platform::unprotect(&bytes?)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tab_list() {
        let mut s = Settings { tabs: vec![(Tab::Music, true), (Tab::Music, false), (Tab::Settings, true), (Tab::Home, false)], ..Default::default() }.tidy();
        assert_eq!(s.tabs.len(), TABS.len());
        assert_eq!(s.tabs[..2], [(Tab::Music, true), (Tab::Home, false)]);
        assert!(s.move_tab(Tab::Home, 0) && !s.move_tab(Tab::Home, 0) && !s.move_tab(Tab::Home, 9));
        assert_eq!(s.tabs[0].0, Tab::Home);
        for t in s.shown().collect::<Vec<_>>() {
            s.flip_tab(t);
        }
        assert_eq!(s.shown().count(), 1);
        let none = Settings { tabs: TABS.map(|t| (t, false)).to_vec(), ..Default::default() }.tidy();
        assert_eq!(none.shown().count(), 1);
        // 0.1 files have no tab list at all.
        assert_eq!(serde_json::from_str::<Settings>("{}").unwrap().tidy().shown().count(), TABS.len());
        // 0.4 files name tabs that are gone; the rest of the file must survive them.
        let old: Settings = serde_json::from_str(r#"{"tabs":[["Clips",true],["Ask",true],["Notes",true],["Shelf",false],["System",true],["Home",true]],"clipboard":true,"city":"Huế"}"#).unwrap();
        assert_eq!((old.tabs, old.city.as_str()), (vec![(Tab::Shelf, false), (Tab::Home, true)], "Huế"));
    }
    #[test]
    fn late_tasks() {
        let wall = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap().and_hms_opt(12, 0, 0).unwrap();
        let t = |mins: i64, done| Task { title: format!("{mins}"), due: Some(wall - chrono::Duration::minutes(mins)), done, reminded: true };
        let mut d = Data { tasks: vec![t(20, false), t(-5, false), t(300, false), t(90, true), Task { title: "x".into(), due: None, done: false, reminded: false }], ..Default::default() };
        assert_eq!(d.late(wall).iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["300", "20"]);
        d.tasks[2].snooze(wall);
        assert_eq!(d.late(wall).len(), 1);
        assert!(!d.tasks[2].reminded && d.tasks[2].late(wall + chrono::Duration::minutes(15)));
        assert_eq!([0, 59, 60, 1439, 2880].map(|m| ago(wall - chrono::Duration::minutes(m), wall)), ["1p", "59p", "1g", "23g", "2 ngày"]);
    }
    #[test]
    fn round_trip_and_recovery() {
        let d = std::env::temp_dir().join(format!("vom-test-{}", std::process::id()));
        std::env::set_var("VOM_DIR", &d);
        let mut data = Data::default();
        data.notes = "ghi chú".into();
        data.water.insert(Local::now().date_naive(), 3);
        save("data.json", &Data::default());
        save("data.json", &data);
        finish();
        assert!(!SAVE_FAILED.load(Ordering::Relaxed));
        let back: Data = load("data.json");
        assert_eq!((back.notes.as_str(), back.water_today()), ("ghi chú", 3));
        fs::write(d.join("data.json"), "{oops").unwrap();
        assert!(load::<Data>("data.json").notes.is_empty());
        assert!(d.join("data.broken.json").exists());
        fs::write(d.join("settings.json"), r#"{"city":"Huế"}"#).unwrap();
        let s: Settings = load("settings.json");
        assert_eq!((s.city.as_str(), s.focus_min), ("Huế", 25));
        assert_eq!(open_key(&seal_key("khóa bí mật")).as_deref(), Some("khóa bí mật"));
        assert_eq!(open_key("xyz"), None);
    }
}
