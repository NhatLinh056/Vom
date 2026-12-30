//! What the machine is doing right now. Background threads write it, the notch draws it.
use crate::{bridge::Bridge, core::{ics::{self, Event}, lrc::Line}, google::Account, net::Weather, platform};
use std::{collections::VecDeque, sync::{mpsc, Arc, Mutex, MutexGuard}, time::{Duration, Instant}};

#[derive(Clone, Default, PartialEq)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app: String,
    pub playing: bool,
    pub dur: f64,
    /// The player lets others move the song.
    pub can_seek: bool,
}

/// A name to show for the id Windows knows a player by.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn app_name(id: &str) -> String {
    let (family, part) = id.rsplit_once('!').unwrap_or(("", id));
    // Store packages often call their one program just "App"; the package says more.
    let name = if part.eq_ignore_ascii_case("app") { family.split('_').next().and_then(|f| f.rsplit('.').next()).unwrap_or(part) } else { part };
    name.rsplit('\\').next().unwrap_or("").trim_end_matches(".exe").to_string()
}

pub enum AudioCmd {
    Volume(f32),
    FlipMute,
    /// Sound now comes out somewhere else.
    Moved,
}

pub enum MediaCmd {
    /// Windows says something about the player changed.
    #[cfg_attr(not(windows), allow(dead_code))]
    Look,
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
    /// A download finished, and how many others did while this waited to be shown.
    File { path: std::path::PathBuf, size: String, more: usize },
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
    /// Counting waits for the song to be heard.
    pub held: bool,
    pub lyrics: Vec<Line>,
    /// Other timings found for this song, to swap in when the first is off.
    pub versions: Vec<Vec<Line>>,
    pub version: usize,
    /// Seconds the person moved the lyrics by, for this song only.
    pub nudge: f64,
    pub plain_lyrics: String,
    pub lyrics_loading: bool,
    /// Waiting for the calendar link to be copied, and what turned up.
    pub link_wait: bool,
    pub link_round: u32,
    pub link_found: Option<Result<String, String>>,
    pub volume: f32,
    /// False until the current output has said how loud it is, so finding out isn't shown as a change.
    pub volume_known: bool,
    pub brightness: Option<f32>,
    quick_brightness: bool,
    /// Where the person just moved the song to, until the player catches up.
    pub sought: Option<(f64, Instant)>,
    /// The lyric line the song was asked to go to, until the player has done so.
    pressed: Option<f64>,
    /// When a player last wouldn't let its song be moved.
    pub refused: Option<Instant>,
    pub muted: bool,
    pub output: String,
    /// What Windows files the output device under, and how full it is if it is a headset that says so.
    pub output_in: Option<u128>,
    pub headset: Option<u8>,
    pub update: crate::update::Update,
    pub want_updates: bool,
    pub power: Option<Power>,
    pub mic: Vec<String>,
    pub cam: Vec<String>,
    pub fullscreen: bool,
    pub weather: Option<Weather>,
    pub weather_err: String,
    pub events: Arc<Vec<Event>>,
    pub events_err: String,
    feeds: Vec<Feed>,
    cal_round: u64,
    pub google: Option<Arc<Account>>,
    google_events: Vec<Event>,
    pub google_err: String,
    pub google_cals: usize,
    /// The browser is open on Google's sign-in page.
    pub google_waiting: bool,
    pub google_round: u64,
    /// A token to keep, and word that the kept one no longer works.
    pub google_new: Option<String>,
    pub google_lost: bool,
    pub google_poke: bool,
    /// The person's own script on Google that writes events down, and the steps of finding it.
    pub bridge: Option<Arc<Bridge>>,
    pub bridge_wait: bool,
    pub bridge_busy: bool,
    pub bridge_round: u64,
    pub bridge_err: String,
    /// The script's address, to keep.
    pub bridge_new: Option<String>,
    /// Added from here and not yet seen in the calendars, which take a while to show it.
    sent: Vec<Event>,
    pub adding: bool,
    /// What was typed, and why it didn't reach Google.
    pub add_failed: Option<(String, String)>,
    pub events_loading: bool,
    pub toasts: VecDeque<Toast>,
    pub hotkey: bool,
    pub quit: bool,
    pub open_settings: bool,
    pub want_lyrics: bool,
    /// The length of the song the lyrics were looked up for, and how often that was wrong.
    timed_to: f64,
    /// Goes up with every search for lyrics, so also with every song.
    pub looks: u64,
    recut: u8,
}

impl Live {
    pub fn position(&self) -> f64 {
        let Some(m) = &self.media else { return 0.0 };
        let run = if m.playing && !self.held { self.pos_at.map_or(0.0, |t| t.elapsed().as_secs_f64()) } else { 0.0 };
        if m.dur > 0.0 { (self.pos + run).min(m.dur) } else { self.pos + run }
    }
    /// Where the lyrics should be.
    pub fn sung(&self) -> f64 {
        self.position() + self.nudge
    }
    /// A line of the lyrics was pressed. Where the player lets others move the song, the song goes there,
    /// and that place is returned to be sent to it. Elsewhere, or when asked, the lyrics move instead.
    pub fn press_line(&mut self, i: usize, only_lyrics: bool) -> Option<f64> {
        let at = self.lyrics.get(i)?.at;
        let Some(m) = self.media.as_ref().filter(|_| !only_lyrics) else {
            self.nudge += at + 0.25 - self.sung();
            return None;
        };
        if m.can_seek {
            let t = (at - self.nudge).max(0.0);
            self.seek_to(t);
            self.pressed = Some(at);
            return Some(t);
        }
        // Worth asking even when the player says no; the lyrics are right either way. People press a
        // little after they hear the line begin.
        let silent = m.dur <= 0.0;
        self.nudge += at + 0.25 - self.sung();
        self.refused = Some(Instant::now());
        silent.then_some(at)
    }
    /// Players tell a song's length late, or first the length of the one before or of an advert, and lyrics
    /// for that length don't keep step. True when they have to be looked up again. A broadcast grows longer
    /// all the time, so only a few times a song.
    pub fn other_cut(&mut self) -> bool {
        let dur = self.media.as_ref().map_or(0.0, |m| m.dur);
        let again = self.want_lyrics && !self.lyrics_loading && dur > 1.0 && (dur - self.timed_to).abs() >= 5.0 && self.recut < 3;
        self.recut += again as u8;
        again
    }
    pub fn next_version(&mut self) {
        if self.versions.len() > 1 {
            self.version = (self.version + 1) % self.versions.len();
            self.lyrics = self.versions[self.version].clone();
        }
    }
    pub fn set_google_events(&mut self, v: Vec<Event>) {
        self.google_events = v;
        self.mix_events();
    }
    /// Shows an event at once instead of when the calendar comes round to it.
    pub fn sent_event(&mut self, e: Event) {
        self.sent.push(e);
        self.mix_events();
    }
    /// One list out of every source. The same calendar connected both ways shows once.
    fn mix_events(&mut self) {
        let mut v: Vec<Event> = self.google_events.iter().chain(self.feeds.iter().flat_map(|f| f.events.iter())).cloned().collect();
        // Once a calendar has it, the calendar decides: deleted there, it is gone here too.
        let same = |a: &Event, b: &Event| (a.start, a.end, a.title.trim()) == (b.start, b.end, b.title.trim());
        self.sent.retain(|e| !v.iter().any(|x| same(x, e)));
        v.extend(self.sent.iter().cloned());
        // Google's copy carries a link, so it sorts ahead of its twin and is the one kept.
        v.sort_by(|a, b| (a.start, !a.all_day, &a.title, a.end, a.link.is_empty()).cmp(&(b.start, !b.all_day, &b.title, b.end, b.link.is_empty())));
        v.dedup_by(|b, a| b.link.is_empty() && (a.start, a.end, a.all_day, &a.title) == (b.start, b.end, b.all_day, &b.title));
        self.events = Arc::new(v);
    }
    /// Seconds between looks at the calendars: every minute, but gently when they are large or failing.
    pub fn calendar_every(&self) -> f64 {
        if !self.events_err.is_empty() || self.feeds.iter().map(|f| f.size).sum::<usize>() > 2 << 20 { 300.0 } else { 58.0 }
    }
    /// The volume as Windows gives it. `ours` when it is only the echo of a change made in the notch.
    pub fn heard_volume(&mut self, level: f32, muted: bool, ours: bool) -> bool {
        let new = (self.volume - level).abs() > 0.004 || self.muted != muted;
        if new && self.volume_known && !ours {
            self.toast(Toast::Volume { level, muted });
        }
        let first = !self.volume_known;
        (self.volume, self.muted, self.volume_known) = (level, muted, true);
        new || first
    }
    /// Two parts of Windows report brightness. Once the quick one has proved it works here, the slow one
    /// is ignored: its late news would pull the bar backwards.
    pub fn seen_brightness(&mut self, b: f32, quick: bool) -> bool {
        if !quick && self.quick_brightness {
            return false;
        }
        let new = self.brightness.is_some_and(|old| (old - b).abs() > 0.011);
        if new {
            self.quick_brightness |= quick;
            self.toast(Toast::Brightness(b));
        }
        if new || self.brightness.is_none() {
            self.brightness = Some(b);
        }
        new
    }
    pub fn seek_to(&mut self, t: f64) {
        (self.pos, self.pos_at, self.sought) = (t, Some(Instant::now()), Some((t, Instant::now())));
    }
    /// Players keep reporting the old place for a moment after a seek. Showing it would throw the bar back.
    pub fn settle(&mut self, told: f64) -> f64 {
        if let Some((t, at)) = self.sought {
            let run = if self.media.as_ref().is_some_and(|m| m.playing) { at.elapsed().as_secs_f64() } else { 0.0 };
            let elsewhere = (told - t - run).abs() > 1.5;
            if elsewhere && at.elapsed() < Duration::from_millis(1800) {
                return t + run;
            }
            if let (Some(line), true) = (self.pressed.take(), elsewhere) {
                // The song never went there, so at least the lyrics do.
                self.nudge = line + run - told;
                self.refused = Some(Instant::now());
            }
            self.sought = None;
        }
        // Reports wander by a fraction of a second. Following each one would shake the lyrics, so small
        // differences are worked off a little at a time.
        let here = self.position();
        let off = told - here;
        if self.pos_at.is_some() && off.abs() < 0.4 { here + off * 0.2 } else { told }
    }
    pub fn toast(&mut self, t: Toast) {
        // A volume drag sends dozens: only the latest matters.
        let same = |a: &Toast| std::mem::discriminant(a) == std::mem::discriminant(&t) && matches!(t, Toast::Volume { .. } | Toast::Brightness(_));
        self.toasts.retain(|x| !same(x));
        if let (Toast::File { path, size, .. }, Some(Toast::File { path: p, size: s, more })) = (&t, self.toasts.iter_mut().find(|x| matches!(x, Toast::File { .. }))) {
            (*p, *s, *more) = (path.clone(), size.clone(), *more + 1);
            return;
        }
        self.toasts.push_back(t);
    }
}

#[derive(Clone)]
pub struct Hub {
    live: Arc<Mutex<Live>>,
    pub ctx: egui::Context,
    pub media_tx: mpsc::Sender<MediaCmd>,
    pub audio_tx: mpsc::Sender<AudioCmd>,
}

impl Hub {
    pub fn new(ctx: egui::Context) -> (Self, (mpsc::Receiver<MediaCmd>, mpsc::Receiver<AudioCmd>)) {
        let (media_tx, rx) = mpsc::channel();
        let (audio_tx, audio) = mpsc::channel();
        (Self { live: Default::default(), ctx, media_tx, audio_tx }, (rx, audio))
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

    pub fn start(&self, rx: (mpsc::Receiver<MediaCmd>, mpsc::Receiver<AudioCmd>)) {
        platform::start(self, rx.0, rx.1);
        self.go(crate::update::watch);
    }

    pub fn song_changed(&self) {
        {
            let mut l = self.lock();
            l.song += 1;
            (l.sought, l.pressed, l.recut) = (None, None, 0);
        }
        self.find_lyrics();
    }

    pub fn find_lyrics(&self) {
        let id = {
            let mut l = self.lock();
            l.looks += 1;
            l.lyrics.clear();
            l.versions.clear();
            (l.version, l.nudge) = (0, 0.0);
            l.plain_lyrics.clear();
            l.lyrics_loading = l.want_lyrics && l.media.as_ref().is_some_and(|m| !m.title.is_empty());
            if !l.lyrics_loading {
                return;
            }
            l.looks
        };
        self.go(move |h| {
            // Skipping through a playlist shouldn't look up every song on the way.
            std::thread::sleep(Duration::from_millis(900));
            // The length told by now is likelier to be this song's than the one told along with its name.
            let m = {
                let mut l = h.lock();
                let Some(m) = l.media.clone().filter(|_| l.looks == id) else { return };
                l.timed_to = m.dur;
                m
            };
            let x = crate::net::lyrics(&m, || h.lock().looks == id);
            h.set(|l| {
                if l.looks == id {
                    l.lyrics_loading = false;
                    l.lyrics = x.versions.first().cloned().unwrap_or_default();
                    l.versions = x.versions;
                    l.plain_lyrics = x.plain;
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

    /// Watches for the calendar link to be copied, for five minutes at most and only while `link_wait` is on.
    pub fn await_link(&self) {
        let round = {
            let mut l = self.lock();
            l.link_wait = true;
            l.link_round += 1;
            l.link_round
        };
        self.go(move |h| {
            let mut last = String::new();
            for _ in 0..750 {
                {
                    let l = h.lock();
                    if !l.link_wait || l.link_round != round {
                        return;
                    }
                }
                if let Some(t) = crate::platform::clipboard_text().filter(|t| *t != last) {
                    if let Some(r) = crate::net::copied_link(&t) {
                        let ok = r.is_ok();
                        h.set(|l| {
                            l.link_found = Some(r);
                            l.link_wait &= !ok;
                        });
                        if ok {
                            return;
                        }
                    }
                    last = t;
                }
                std::thread::sleep(Duration::from_millis(400));
            }
            h.set(|l| l.link_wait = false);
        });
    }

    pub fn fetch_calendars(&self, links: Vec<String>) {
        if links.is_empty() {
            return self.set(|l| {
                l.cal_round += 1;
                l.feeds.clear();
                (l.events_err, l.events_loading) = (String::new(), false);
                l.mix_events();
            });
        }
        let round = {
            let mut l = self.lock();
            l.events_loading = true;
            l.cal_round += 1;
            l.cal_round
        };
        self.go(move |h| {
            let now = chrono::Local::now().naive_local();
            let (from, to) = (now - chrono::Duration::days(62), now + chrono::Duration::days(400));
            let mut err = String::new();
            let old = h.lock().feeds.clone();
            let mut feeds = vec![];
            for u in &links {
                let id = digest(u);
                let was = old.iter().find(|f| f.id == id);
                let got = crate::net::calendar(u).and_then(|t| {
                    // Reading a big calendar is the costly part, so not when it hasn't changed. The day
                    // counts as a change because repeating events are only worked out so far ahead.
                    let mark = digest(&(&t, now.date()));
                    if let Some(f) = was.filter(|f| f.mark == mark) {
                        return Ok(f.clone());
                    }
                    let events = ics::parse(&t, from, to, |x| x.with_timezone(&chrono::Local).naive_local()).ok_or("Link này không trả về lịch.")?;
                    Ok(Feed { id, mark, size: t.len(), events: Arc::new(events) })
                });
                match got {
                    Ok(f) => feeds.push(f),
                    Err(e) => {
                        // A dropped connection shouldn't blank a calendar that was already showing.
                        err = e;
                        feeds.extend(was.cloned());
                    }
                }
            }
            let same = feeds.len() == old.len() && feeds.iter().zip(&old).all(|(a, b)| (a.id, a.mark) == (b.id, b.mark));
            let mut l = h.lock();
            // A link added or removed meanwhile has started a newer round; that one decides.
            if l.cal_round != round {
                return;
            }
            let wake = !same || l.events_err != err;
            (l.feeds, l.events_err, l.events_loading) = (feeds, err, false);
            if !same {
                l.mix_events();
            }
            drop(l);
            if wake {
                h.ctx.request_repaint();
            }
        });
    }
}

/// One calendar as last downloaded.
#[derive(Clone)]
pub struct Feed {
    id: u64,
    mark: u64,
    size: usize,
    events: Arc<Vec<Event>>,
}

fn digest(x: &impl std::hash::Hash) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

/// The middle of a picture, as a square. Video sites hand out wide frames: a song's own cover sits in the
/// middle of one with plain or blurred bars beside it, and some add black above and below on top of that.
fn square(img: image::DynamicImage) -> image::DynamicImage {
    use image::GenericImageView;
    let (w, h) = img.dimensions();
    if w.abs_diff(h) * 50 <= w {
        return img;
    }
    let mut bar = 0;
    if w > h {
        let dark = |y: u32| (0..16).all(|i| img.get_pixel((w - 1) * i / 15, y).0[..3].iter().all(|c| *c < 24));
        while bar < h / 5 && dark(bar) && dark(h - 1 - bar) {
            bar += 1;
        }
        // Only the bars that make a wide picture fit a 4:3 frame; a dark cover is left whole.
        let wide = w as f32 / (h - 2 * bar) as f32;
        if !(1.6..1.95).contains(&wide) || bar * 20 < h {
            bar = 0;
        }
    }
    let side = w.min(h - 2 * bar);
    img.crop_imm((w - side) / 2, bar + (h - 2 * bar - side) / 2, side, side)
}

/// Turns downloaded cover art into something the UI can show.
pub fn decode_art(bytes: &[u8]) -> Option<Arc<egui::ColorImage>> {
    let img = square(image::load_from_memory(bytes).ok()?).thumbnail(256, 256).to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(Arc::new(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw())))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn covers_from_video_sites() {
        use image::{DynamicImage, Rgb, RgbImage};
        let (red, brown, black) = (Rgb([200, 30, 30]), Rgb([90, 62, 14]), Rgb([0, 0, 0]));
        let all = |i: DynamicImage, c: Rgb<u8>| i.to_rgb8().pixels().all(|p| *p == c);
        // 16:9 with plain bars beside the cover.
        let wide = RgbImage::from_fn(1280, 720, |x, _| if (280..1000).contains(&x) { red } else { brown });
        let s = square(wide.into());
        assert!((s.width(), s.height()) == (720, 720) && all(s, red));
        // The same inside a 4:3 frame.
        let boxed = RgbImage::from_fn(480, 360, |x, y| if !(45..315).contains(&y) { black } else if (105..375).contains(&x) { red } else { brown });
        let s = square(boxed.into());
        assert!((s.width(), s.height()) == (270, 270) && all(s, red));
        // Square covers and dark pictures keep everything they had room for.
        assert_eq!(square(RgbImage::from_pixel(300, 300, black).into()).height(), 300);
        assert_eq!(square(RgbImage::from_pixel(1280, 720, black).into()).height(), 720);
        assert_eq!(square(RgbImage::from_pixel(300, 400, red).into()).height(), 300);
    }
    #[test]
    fn small_wobbles_are_eased() {
        let mut l = Live { media: Some(Media { playing: true, ..Default::default() }), pos: 50.0, pos_at: Some(Instant::now()), ..Default::default() };
        assert!((l.settle(50.3) - 50.06).abs() < 0.02);
        assert_eq!(l.settle(53.0), 53.0);
    }
    #[test]
    fn player_names() {
        for (id, name) in [("chrome.exe", "chrome"), ("C:\\x\\SimpMusic.exe", "SimpMusic"), ("SpotifyAB.SpotifyMusic_zp!Spotify", "Spotify"), ("com.maxrave.simpmusic_ab1!App", "simpmusic"), ("", "")] {
            assert_eq!(app_name(id), name);
        }
    }
    #[test]
    fn pressing_a_line() {
        let lyrics = vec![Line { at: 10.0, text: "a".into() }, Line { at: 40.0, text: "b".into() }];
        let song = |can_seek| Live { media: Some(Media { playing: true, dur: 100.0, can_seek, ..Default::default() }), pos: 5.0, pos_at: Some(Instant::now()), lyrics: lyrics.clone(), ..Default::default() };
        let near = |a: f64, b: f64| (a - b).abs() < 0.05;
        let mut l = song(true);
        assert_eq!(l.press_line(1, false), Some(40.0));
        assert!(near(l.position(), 40.0) && near(l.sung(), 40.0), "the song goes to the line");
        assert_eq!(l.press_line(0, true), None);
        assert!(near(l.position(), 40.0) && near(l.sung(), 10.25), "only the lyrics move");
        let mut l = song(false);
        assert_eq!(l.press_line(1, false), None);
        assert!(near(l.position(), 5.0) && near(l.sung(), 40.25) && l.refused.is_some());
        // A player that says it can be moved, then stays where it was.
        let mut l = song(true);
        l.press_line(1, false);
        l.sought = l.sought.map(|s| (s.0, Instant::now() - Duration::from_secs(2)));
        l.pos = l.settle(7.0);
        l.pos_at = Some(Instant::now());
        assert!(near(l.position(), 7.0) && near(l.sung(), 42.0) && l.refused.is_some(), "{} {}", l.position(), l.sung());
        assert_eq!(l.press_line(7, false), None);
    }
    #[test]
    fn a_length_told_late() {
        let mut l = Live { want_lyrics: true, media: Some(Media { dur: 0.0, ..Default::default() }), ..Default::default() };
        let mut told = |dur: f64, loading| {
            l.media.as_mut().unwrap().dur = dur;
            l.lyrics_loading = loading;
            let again = l.other_cut();
            if again {
                l.timed_to = dur;
            }
            again
        };
        assert!(!told(0.0, false), "a player that never tells is left alone");
        assert!(!told(30.0, true) && told(30.0, false), "an advert, or late news");
        assert!(told(200.0, false) && !told(200.0, false) && !told(203.0, false));
        assert!(told(210.0, false) && !told(260.0, false), "a broadcast that keeps growing");
    }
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
    fn calendars_follow_changes() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let link = format!("http://{}/a.ics", server.local_addr().unwrap());
        let day = chrono::Local::now().format("%Y%m%d").to_string();
        let page = move |t: &str| format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:1\r\nDTSTART:{day}T100000Z\r\nDTEND:{day}T110000Z\r\nSUMMARY:{t}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n");
        std::thread::spawn(move || {
            for body in [Some("Họp A"), Some("Họp A"), Some("Họp B"), None] {
                let (mut c, _) = server.accept().unwrap();
                let _ = c.read(&mut [0; 2048]);
                let (head, body) = body.map_or(("500 Oops", String::new()), |t| ("200 OK", page(t)));
                let _ = write!(c, "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        let (h, _rx) = Hub::new(egui::Context::default());
        let mut look = || {
            h.fetch_calendars(vec![link.clone()]);
            while h.lock().events_loading {
                std::thread::sleep(Duration::from_millis(5));
            }
            let l = h.lock();
            (l.events.clone(), l.events_err.is_empty())
        };
        let (first, ok) = look();
        assert!(ok && first.len() == 1 && first[0].title == "Họp A");
        assert!(Arc::ptr_eq(&first, &look().0), "an unchanged calendar is left alone");
        assert_eq!(look().0[0].title, "Họp B");
        let (kept, ok) = look();
        assert!(!ok && kept[0].title == "Họp B", "a failed look keeps what was there");
        h.fetch_calendars(vec![]);
        assert!(h.lock().events.is_empty() && h.lock().events_err.is_empty());
    }
    #[test]
    fn one_list_from_two_sources() {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let e = |t: &str, h: u32, link: &str| Event { title: t.into(), place: String::new(), start: day.and_hms_opt(h, 0, 0).unwrap(), end: day.and_hms_opt(h + 1, 0, 0).unwrap(), all_day: false, link: link.into() };
        let mut l = Live { feeds: vec![Feed { id: 1, mark: 1, size: 9, events: Arc::new(vec![e("A", 9, ""), e("C", 8, "")]) }], ..Default::default() };
        l.set_google_events(vec![e("A", 9, "x"), e("B", 9, "y")]);
        assert_eq!(l.events.iter().map(|e| (e.title.as_str(), e.link.as_str())).collect::<Vec<_>>(), [("C", ""), ("A", "x"), ("B", "y")]);
        l.set_google_events(vec![]);
        assert_eq!(l.events.len(), 2);
        // Added here: shows at once, once only, and goes when the calendar that had it drops it.
        l.sent_event(e("D", 10, ""));
        assert_eq!(l.events.len(), 3);
        l.set_google_events(vec![e("D", 10, "z")]);
        assert_eq!(l.events.len(), 3);
        l.set_google_events(vec![]);
        assert_eq!(l.events.len(), 2);
    }
    #[test]
    fn calendar_pace() {
        let feed = |size| Feed { id: 1, mark: 1, size, events: Default::default() };
        let mut l = Live { feeds: vec![feed(90_000)], ..Default::default() };
        assert_eq!(l.calendar_every(), 58.0);
        l.feeds.push(feed(3 << 20));
        assert_eq!(l.calendar_every(), 300.0);
        l = Live { events_err: "lỗi".into(), ..Default::default() };
        assert_eq!(l.calendar_every(), 300.0);
        assert!(digest(&("a", 1)) == digest(&("a", 1)) && digest(&("a", 1)) != digest(&("b", 1)));
    }
    #[test]
    fn volume_echoes() {
        let mut l = Live::default();
        assert!(l.heard_volume(0.4, false, false) && l.toasts.is_empty(), "the first reading is not a change");
        assert!(l.heard_volume(0.5, false, true) && l.toasts.is_empty(), "our own change needs no popup");
        assert!(!l.heard_volume(0.5, false, false), "the same again is nothing");
        assert!(l.heard_volume(0.6, false, false) && l.heard_volume(0.6, true, false));
        assert_eq!(l.toasts, [Toast::Volume { level: 0.6, muted: true }]);
    }
    #[test]
    fn brightness_from_two_sources() {
        let mut l = Live::default();
        assert!(!l.seen_brightness(0.5, true) && l.seen_brightness(0.6, false), "the slow one alone is enough");
        assert!(!l.seen_brightness(0.6, true) && l.seen_brightness(0.7, true) && l.seen_brightness(0.8, true));
        assert!(!l.seen_brightness(0.7, false), "late news");
        assert_eq!(l.toasts, [Toast::Brightness(0.8)]);
    }
    #[test]
    fn a_seek_holds() {
        let mut l = Live { media: Some(Media { playing: true, ..Default::default() }), ..Default::default() };
        l.seek_to(90.0);
        assert!((l.settle(12.0) - 90.0).abs() < 0.2, "the player still says the old place");
        let near = l.settle(90.3);
        assert!(near > 89.9 && near < 90.2, "small differences are eased into: {near}");
        assert_eq!(l.settle(95.0), 95.0);
        assert_eq!(l.settle(12.0), 12.0, "once caught up, it is believed again");
        l.sought = Some((90.0, Instant::now() - Duration::from_secs(3)));
        assert_eq!(l.settle(12.0), 12.0, "a player that refused the seek wins in the end");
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
