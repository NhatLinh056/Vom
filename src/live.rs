//! What the machine is doing right now. Background threads write it, the notch draws it.
use crate::{core::{ics::{self, Event}, lrc::Line}, net::Weather, platform};
use std::{collections::VecDeque, sync::{mpsc, Arc, Mutex, MutexGuard}, time::{Duration, Instant}};

#[derive(Clone, Default, PartialEq)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    pub dur: f64,
}

pub enum MediaCmd {
    Toggle,
    Next,
    Prev,
    Seek(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Toast {
    Volume { level: f32, muted: bool },
    Brightness(f32),
    Info { title: String, detail: String },
    Alarm { title: String, detail: String },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Power {
    pub percent: u8,
    pub plugged: bool,
}

#[derive(Default)]
pub struct Live {
    pub media: Option<Media>,
    pub pos: f64,
    pub pos_at: Option<Instant>,
    pub art: Option<Arc<egui::ColorImage>>,
    /// Goes up with every new song, so late answers for an old one are dropped.
    pub song: u64,
    /// The player doesn't report where it is, so `pos` is counted from when the song appeared.
    pub counted: bool,
    pub lyrics: Vec<Line>,
    /// Other timings found for this song, to swap in when the first is off.
    pub versions: Vec<Vec<Line>>,
    pub version: usize,
    /// Seconds the person moved the lyrics by, for this song only.
    pub nudge: f64,
    pub plain_lyrics: String,
    pub lyrics_loading: bool,
    pub volume: f32,
    pub muted: bool,
    pub output: String,
    pub power: Option<Power>,
    pub mic: Vec<String>,
    pub cam: Vec<String>,
    pub fullscreen: bool,
    pub weather: Option<Weather>,
    pub weather_err: String,
    pub events: Arc<Vec<Event>>,
    pub events_err: String,
    pub events_loading: bool,
    pub toasts: VecDeque<Toast>,
    pub hotkey: bool,
    pub quit: bool,
    pub open_settings: bool,
    pub want_lyrics: bool,
}

impl Live {
    pub fn position(&self) -> f64 {
        let Some(m) = &self.media else { return 0.0 };
        let run = if m.playing { self.pos_at.map_or(0.0, |t| t.elapsed().as_secs_f64()) } else { 0.0 };
        if m.dur > 0.0 { (self.pos + run).min(m.dur) } else { self.pos + run }
    }
    /// Where the lyrics should be.
    pub fn sung(&self) -> f64 {
        self.position() + self.nudge
    }
    pub fn next_version(&mut self) {
        if self.versions.len() > 1 {
            self.version = (self.version + 1) % self.versions.len();
            self.lyrics = self.versions[self.version].clone();
        }
    }
    pub fn toast(&mut self, t: Toast) {
        // A volume drag sends dozens: only the latest matters.
        let same = |a: &Toast| std::mem::discriminant(a) == std::mem::discriminant(&t) && matches!(t, Toast::Volume { .. } | Toast::Brightness(_));
        self.toasts.retain(|x| !same(x));
        self.toasts.push_back(t);
    }
}

#[derive(Clone)]
pub struct Hub {
    live: Arc<Mutex<Live>>,
    pub ctx: egui::Context,
    pub media_tx: mpsc::Sender<MediaCmd>,
}

impl Hub {
    pub fn new(ctx: egui::Context) -> (Self, mpsc::Receiver<MediaCmd>) {
        let (media_tx, rx) = mpsc::channel();
        (Self { live: Default::default(), ctx, media_tx }, rx)
    }
    pub fn lock(&self) -> MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Changes state and wakes the notch.
    pub fn set<T>(&self, f: impl FnOnce(&mut Live) -> T) -> T {
        let r = f(&mut self.lock());
        self.ctx.request_repaint();
        r
    }
    pub fn go(&self, f: impl FnOnce(Hub) + Send + 'static) {
        let h = self.clone();
        std::thread::spawn(move || f(h));
    }

    pub fn start(&self, rx: mpsc::Receiver<MediaCmd>) {
        platform::start(self, rx);
    }

    pub fn song_changed(&self) {
        let (id, m) = {
            let mut l = self.lock();
            l.song += 1;
            l.lyrics.clear();
            l.versions.clear();
            (l.version, l.nudge) = (0, 0.0);
            l.plain_lyrics.clear();
            let Some(m) = l.media.clone().filter(|m| l.want_lyrics && !m.title.is_empty()) else {
                l.lyrics_loading = false;
                return;
            };
            l.lyrics_loading = true;
            (l.song, m)
        };
        self.go(move |h| {
            // Skipping through a playlist shouldn't look up every song on the way.
            std::thread::sleep(Duration::from_millis(900));
            if h.lock().song != id {
                return;
            }
            let r = crate::net::lyrics(&m.title, &m.artist, m.dur);
            h.set(|l| {
                if l.song == id {
                    l.lyrics_loading = false;
                    if let Ok(x) = r {
                        l.lyrics = x.versions.first().cloned().unwrap_or_default();
                        l.versions = x.versions;
                        l.plain_lyrics = x.plain;
                    }
                }
            });
        });
    }

    pub fn fetch_weather(&self, city: String) {
        if city.trim().is_empty() {
            return self.set(|l| (l.weather, l.weather_err) = (None, String::new()));
        }
        self.go(move |h| {
            let r = crate::net::weather(city.trim());
            h.set(|l| match r {
                Ok(w) => (l.weather, l.weather_err) = (Some(w), String::new()),
                Err(e) => l.weather_err = e,
            });
        });
    }

    pub fn fetch_calendars(&self, links: Vec<String>) {
        if links.is_empty() {
            return self.set(|l| (l.events, l.events_err, l.events_loading) = (Default::default(), String::new(), false));
        }
        self.set(|l| l.events_loading = true);
        self.go(move |h| {
            let now = chrono::Local::now().naive_local();
            let (from, to) = (now - chrono::Duration::days(62), now + chrono::Duration::days(400));
            let mut all = vec![];
            let mut err = String::new();
            for u in &links {
                let got = crate::net::calendar(u).and_then(|t| ics::parse(&t, from, to, |x| x.with_timezone(&chrono::Local).naive_local()).ok_or("Link này không trả về lịch.".into()));
                match got {
                    Ok(v) => all.extend(v),
                    Err(e) => err = e,
                }
            }
            all.sort_by_key(|e| (e.start, !e.all_day));
            h.set(|l| {
                // A dropped connection shouldn't blank a calendar that was already showing.
                if err.is_empty() || !all.is_empty() {
                    l.events = Arc::new(all);
                }
                (l.events_err, l.events_loading) = (err, false);
            });
        });
    }

}

/// Turns downloaded cover art into something the UI can show.
pub fn decode_art(bytes: &[u8]) -> Option<Arc<egui::ColorImage>> {
    let img = image::load_from_memory(bytes).ok()?.thumbnail(256, 256).to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(Arc::new(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw())))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swapping_lyrics() {
        let one = |t: &str| vec![Line { at: 1.0, text: t.into() }];
        let mut l = Live { versions: vec![one("mẫu a"), one("mẫu b")], ..Default::default() };
        l.next_version();
        assert_eq!(l.lyrics, one("mẫu b"));
        l.next_version();
        assert_eq!((l.version, &l.lyrics), (0, &one("mẫu a")));
        l.nudge = -1.5;
        assert_eq!(l.sung(), -1.5);
    }
    #[test]
    fn volume_toasts_collapse() {
        let mut l = Live::default();
        l.toast(Toast::Info { title: "a".into(), detail: String::new() });
        l.toast(Toast::Info { title: "b".into(), detail: String::new() });
        for i in 0..9 {
            l.toast(Toast::Volume { level: i as f32, muted: false });
        }
        assert_eq!(l.toasts.len(), 3);
    }
}
