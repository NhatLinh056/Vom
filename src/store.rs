//! Settings and personal data, kept as two JSON files in the user's own folder.
use crate::platform;
use chrono::{Local, NaiveDate, NaiveDateTime};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub monitor: usize,
    pub open_on_hover: bool,
    pub hide_on_fullscreen: bool,
    pub lyrics: bool,
    pub lyrics_in_notch: bool,
    pub clipboard: bool,
    pub popups: bool,
    pub privacy_dots: bool,
    pub autostart: bool,
    pub city: String,
    pub focus_min: u32,
    pub break_min: u32,
    pub water_goal: u32,
    pub water_every_min: u32,
    pub ai_model: String,
    /// Encrypted by the OS for this account, never stored readable.
    pub ai_key_sealed: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            monitor: 0,
            open_on_hover: true,
            hide_on_fullscreen: true,
            lyrics: true,
            lyrics_in_notch: true,
            clipboard: true,
            popups: true,
            privacy_dots: true,
            autostart: false,
            city: String::new(),
            focus_min: 25,
            break_min: 5,
            water_goal: 8,
            water_every_min: 0,
            ai_model: "gemini-flash-latest".into(),
            ai_key_sealed: String::new(),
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

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub tasks: Vec<Task>,
    pub notes: String,
    pub shelf: Vec<PathBuf>,
    pub pinned_clips: Vec<String>,
    pub water: BTreeMap<NaiveDate, u32>,
    pub focus: BTreeMap<NaiveDate, u32>,
}

impl Data {
    pub fn water_today(&self) -> u32 {
        self.water.get(&Local::now().date_naive()).copied().unwrap_or(0)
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
pub fn save<T: Serialize>(name: &str, v: &T) -> std::io::Result<()> {
    fs::create_dir_all(dir())?;
    let path = dir().join(name);
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    fs::rename(tmp, path)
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
    fn round_trip_and_recovery() {
        let d = std::env::temp_dir().join(format!("vom-test-{}", std::process::id()));
        std::env::set_var("VOM_DIR", &d);
        let mut data = Data::default();
        data.notes = "ghi chú".into();
        data.water.insert(Local::now().date_naive(), 3);
        save("data.json", &data).unwrap();
        save("data.json", &data).unwrap();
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
