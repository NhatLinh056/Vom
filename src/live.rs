//! What the machine is doing right now. Background threads write it, the notch draws it.
use crate::{core::{ics::{self, Event}, lrc::Line}, net::Weather, platform};
use std::{collections::VecDeque, path::PathBuf, sync::{mpsc, Arc, Mutex, MutexGuard}, time::{Duration, Instant}};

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

#[derive(Clone, Default)]
pub struct Stats {
    pub cpu: f32,
    pub cpu_hist: VecDeque<f32>,
    pub ram_used: u64,
    pub ram_total: u64,
    pub down: u64,
    pub up: u64,
    pub disk_free: u64,
    pub disk_total: u64,
    pub top: Vec<(String, f32, u64)>,
}

#[derive(Default)]
pub struct Live {
    pub media: Option<Media>,
    pub pos: f64,
    pub pos_at: Option<Instant>,
    pub art: Option<Arc<egui::ColorImage>>,
    /// Goes up with every new song, so late answers for an old one are dropped.
    pub song: u64,
    pub lyrics: Vec<Line>,
    pub plain_lyrics: String,
    pub lyrics_loading: bool,
    pub volume: f32,
    pub muted: bool,
    pub output: String,
    pub power: Option<Power>,
    pub stats: Stats,
    pub mic: Vec<String>,
    pub cam: Vec<String>,
    pub clips: VecDeque<String>,
    pub fullscreen: bool,
    pub weather: Option<Weather>,
    pub weather_err: String,
    pub events: Arc<Vec<Event>>,
    pub events_err: String,
    pub events_loading: bool,
    pub toasts: VecDeque<Toast>,
    pub apps: Vec<(String, PathBuf)>,
    pub answer: Option<Result<String, String>>,
    pub asking: bool,
    pub hotkey: bool,
    pub quit: bool,
    pub open_settings: bool,
    pub watch_clipboard: bool,
    pub want_stats: bool,
    pub want_lyrics: bool,
}

impl Live {
    pub fn position(&self) -> f64 {
        let Some(m) = &self.media else { return 0.0 };
        let run = if m.playing { self.pos_at.map_or(0.0, |t| t.elapsed().as_secs_f64()) } else { 0.0 };
        if m.dur > 0.0 { (self.pos + run).min(m.dur) } else { self.pos + run }
    }
    pub fn toast(&mut self, t: Toast) {
        // A volume drag sends dozens: only the latest matters.
        let same = |a: &Toast| std::mem::discriminant(a) == std::mem::discriminant(&t) && matches!(t, Toast::Volume { .. } | Toast::Brightness(_));
        self.toasts.retain(|x| !same(x));
        self.toasts.push_back(t);
    }
    pub fn add_clip(&mut self, text: String) {
        if text.trim().is_empty() || text.len() > 200_000 {
            return;
        }
        self.clips.retain(|c| *c != text);
        self.clips.push_front(text);
        self.clips.truncate(50);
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
        self.go(stats_loop);
        self.go(|h| {
            let apps = platform::apps();
            h.set(|l| l.apps = apps);
        });
    }

    pub fn song_changed(&self) {
        let (id, m) = {
            let mut l = self.lock();
            l.song += 1;
            l.lyrics.clear();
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
                        l.lyrics = x.synced;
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

    pub fn answer(&self, f: impl FnOnce() -> Result<String, String> + Send + 'static) {
        self.set(|l| (l.asking, l.answer) = (true, None));
        self.go(move |h| {
            let r = f();
            h.set(|l| (l.asking, l.answer) = (false, Some(r)));
        });
    }
}

fn stats_loop(h: Hub) {
    use sysinfo::{Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    let mut nets = Networks::new_with_refreshed_list();
    let mut last = Instant::now();
    let mut tick = 0u32;
    loop {
        // Only the open System tab needs a process list; closed, this costs almost nothing.
        let want = h.lock().want_stats;
        let cpu = platform::cpu_load(&mut sys);
        sys.refresh_memory();
        nets.refresh(true);
        let dt = last.elapsed().as_secs_f64().max(0.1);
        last = Instant::now();
        let (d, u) = nets.values().fold((0, 0), |a, n| (a.0 + n.received(), a.1 + n.transmitted()));
        let top = want.then(|| {
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cpu().with_memory());
            let n = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
            let mut by_name = std::collections::HashMap::<String, (f32, u64)>::new();
            for p in sys.processes().values().filter(|p| p.thread_kind().is_none() && p.pid().as_u32() != 0) {
                let e = by_name.entry(p.name().to_string_lossy().trim_end_matches(".exe").to_string()).or_default();
                *e = (e.0 + p.cpu_usage() / n, e.1 + p.memory());
            }
            let mut v: Vec<_> = by_name.into_iter().map(|(k, (c, m))| (k, c, m)).collect();
            v.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
            v.truncate(5);
            v
        });
        let disk = (tick % 30 == 0).then(|| {
            let root = std::env::var("SystemDrive").map(|d| d + "\\").unwrap_or("/".into());
            Disks::new_with_refreshed_list().iter().find(|d| d.mount_point().to_string_lossy() == root).map(|d| (d.available_space(), d.total_space()))
        }).flatten();
        {
            let mut l = h.lock();
            let s = &mut l.stats;
            s.cpu = cpu;
            let c = s.cpu;
            s.cpu_hist.push_back(c);
            while s.cpu_hist.len() > 60 {
                s.cpu_hist.pop_front();
            }
            (s.ram_used, s.ram_total) = (sys.used_memory(), sys.total_memory());
            (s.down, s.up) = ((d as f64 / dt) as u64, (u as f64 / dt) as u64);
            if let Some(t) = top {
                s.top = t;
            }
            if let Some((f, t)) = disk {
                (s.disk_free, s.disk_total) = (f, t);
            }
        }
        if want {
            h.ctx.request_repaint();
        }
        tick += 1;
        for _ in 0..if want { 4 } else { 12 } {
            std::thread::sleep(Duration::from_millis(250));
            if h.lock().want_stats != want {
                break;
            }
        }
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
    fn clips_dedupe_and_cap() {
        let mut l = Live::default();
        for i in 0..80 {
            l.add_clip(format!("c{i}"));
        }
        l.add_clip("c50".into());
        l.add_clip("  ".into());
        assert_eq!((l.clips.len(), l.clips[0].as_str(), l.clips[1].as_str()), (50, "c50", "c79"));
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
