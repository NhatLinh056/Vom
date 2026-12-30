pub mod style;
mod probe;
mod pet;
mod tabs;

use crate::{bridge::Bridge, google::Account, core::{lrc, timer::{Mode, Timer}}, live::{Hub, Media, Power, Toast}, platform, store::{self, Data, PetWhen, Settings, Tab}, update::{self, Update}};
use chrono::{Local, Timelike};
use egui::{vec2, Align2, Color32, Context, Event, Key, Pos2, Rect, TextureHandle, Ui, Vec2};
use pet::{Mood, Pet};
use std::{cell::Cell, collections::HashSet, path::PathBuf, time::{Duration, Instant}};
use style::*;
use tabs::Section;

/// The window never changes size; the visible notch is drawn inside it.
pub const WINDOW: Vec2 = vec2(540.0, 340.0);
const FLARE: f32 = 8.0;
const PAD: Vec2 = vec2(16.0, 9.0);

pub fn name_of(t: Tab) -> &'static str {
    match t {
        Tab::Home => "Nhà",
        Tab::Music => "Nhạc",
        Tab::Today => "Hôm nay",
        Tab::Timer => "Hẹn giờ",
        Tab::Shelf => "Kệ file",
        Tab::Settings => "Cài đặt",
    }
}

pub fn icon_of(t: Tab) -> Icon {
    match t {
        Tab::Home => Icon::Home,
        Tab::Music => Icon::Note,
        Tab::Today => Icon::Check,
        Tab::Timer => Icon::Clock,
        Tab::Shelf => Icon::Tray,
        Tab::Settings => Icon::Gear,
    }
}

pub struct App {
    pub hub: Hub,
    win: platform::Window,
    pub set: Settings,
    pub data: Data,
    tab: Tab,
    open: bool,
    pinned: bool,
    size: Vec2,
    vel: Vec2,
    /// 0 shows the closed notch, 1 the open panel; in between they cross-fade.
    reveal: f32,
    /// When the tab last changed and which way its content slides in from.
    turn: (f64, f32),
    /// Size of the hole cut in the window while things move.
    cut: Option<Vec2>,
    cut_pet: Option<store::PetKind>,
    placed: (f64, bool),
    opened: f64,
    warm: usize,
    tet: (chrono::NaiveDate, (i64, i64)),
    edge_since: Option<f64>,
    pub timer: Option<Timer>,
    toast: Option<(Toast, f64)>,
    art: Option<(u64, TextureHandle, Color32)>,
    cjk: bool,
    data_dirty: Option<f64>,
    set_dirty: bool,
    save_failed: bool,
    weather_at: Option<f64>,
    water_at: f64,
    task_in: String,
    month: i32,
    seek: Option<f32>,
    /// Volume last asked for from the bar, and when.
    loud: Option<(f32, f64)>,
    /// Settings changed; written once they have been still for a moment.
    save_at: Option<f64>,
    /// Lines the person has scrolled the lyrics by, and when.
    peek: (f32, f64),
    /// Middle and half height of every lyric line, and what they were worked out for.
    verses: ((u64, usize, usize, bool, u32), Vec<(f32, f32)>),
    pet: Pet,
    pet_held: bool,
    /// When the pet next drops by a closed notch, and next takes a turn round an open one.
    visit_at: f64,
    trip_at: f64,
    act_at: f64,
    /// The tab being left, with when and which way it had come in; and its last picture, fading out.
    leaving: Option<(Tab, (f64, f32))>,
    ghost: Vec<egui::epaint::ClippedShape>,
    /// A full-screen program has just taken over, so memory can go back to Windows.
    pub resting: bool,
    /// When to hand back what only starting up needed.
    tidy_at: Option<f64>,
    /// Where a message is standing still on the closed notch, words and all.
    pub words_at: Option<Rect>,
    /// What draws the picture, in a word.
    card: &'static str,
    /// Megabytes of RAM in use, and when that was asked.
    ram: (f64, f64),
    away: bool,
    /// Since when nothing has been going on, and whether the new version has been started.
    calm_at: f64,
    /// The cursor is still where it pressed a message, which is no wish to open the notch.
    leave_first: bool,
    /// Last moment it was not quite closed.
    shut: f64,
    /// The group of settings showing, and since when.
    section: (Section, f64),
    /// Lists that need the wheel for themselves, as last drawn, and whether they can go up and down.
    scrolls: Vec<(Rect, bool, bool)>,
    /// Where the cursor was when the wheel last changed the tab.
    rolled: Option<Pos2>,
    wheel: Wheel,
    renewed: bool,
    /// Rows in sight that it can fly between.
    perches: std::cell::RefCell<Vec<Rect>>,
    pet_seen: f64,
    /// When to say hello next: just after starting, and after the computer wakes from sleep.
    greet_at: Option<f64>,
    ticked: chrono::NaiveDateTime,
    /// Where the open panel wants the cover art, so it can fly there from the closed notch.
    cover_at: Cell<Option<Rect>>,
    cal_at: Option<f64>,
    cal_in: String,
    cal_note: String,
    /// A calendar was just connected; say how it went once it has loaded.
    cal_new: bool,
    /// The message showing is the calendar guide.
    guiding: bool,
    /// The settings for adding events to Google are unfolded.
    more_google: bool,
    client_in: String,
    client_note: String,
    /// Lines with a time go to Google instead of the task list.
    to_google: bool,
    day: Option<chrono::NaiveDate>,
    told: HashSet<(chrono::NaiveDateTime, String)>,
    /// When to bring up undone tasks next.
    nag_at: f64,
    /// Typical time between frames on this screen.
    beat: f32,
    /// When the last frame began, on the wall and on the app's own clock.
    frame_at: (Instant, f64),
    /// Refreshes of the screen in a second, once known.
    hz: f64,
    /// Something is moving that deserves every refresh.
    quick: bool,
    plugged: bool,
    flowing: bool,
    /// What the closed notch is showing and since when, so new content fades in.
    face: (u8, f64),
    /// The lyric line on the closed notch.
    ticker: Ticker,
    /// When the open lyrics last moved on a line.
    line_at: f64,
    /// Which line was last being sung, and of which song.
    line: Cell<(u64, Option<usize>)>,
    /// The message just taken down, fading out.
    gone: Option<(Toast, f64)>,
    demo: Option<Demo>,
    probe: Option<probe::Probe>,
}

impl App {
    /// Inside eframe: away from Windows, and where the app's own way of drawing doesn't work.
    pub fn hosted(cc: &eframe::CreationContext, demo: Option<PathBuf>) -> Self {
        use eframe::glow::HasContext;
        let card = cc.gl.as_ref().map_or(String::new(), |gl| [eframe::glow::RENDERER, eframe::glow::VERSION].map(|k| format!("gl {}\n", unsafe { gl.get_parameter_string(k) })).concat());
        #[cfg(windows)]
        let hwnd = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            match cc.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Win32(h)) => windows::Win32::Foundation::HWND(h.hwnd.get() as _),
                _ => Default::default(),
            }
        };
        #[cfg(not(windows))]
        let hwnd = ();
        Self::new(&cc.egui_ctx, hwnd, &card, demo)
    }

    /// `card` says what draws the picture, for the self-test's report.
    pub fn new(ctx: &Context, hwnd: platform::Handle, card: &str, demo: Option<PathBuf>) -> Self {
        install(ctx, false);
        theme(ctx);
        let (hub, rx) = Hub::new(ctx.clone());
        let win = platform::Window::new(hwnd, &hub);
        let mut app = Self {
            win,
            set: if demo.is_some() { Settings::default() } else { store::load::<Settings>("settings.json").tidy() },
            data: if demo.is_some() { Data::default() } else { store::load("data.json") },
            hub,
            tab: Tab::Home,
            open: false,
            pinned: false,
            size: vec2(84.0, 7.0),
            vel: Vec2::ZERO,
            reveal: 0.0,
            turn: (-9.0, 0.0),
            cut: None,
            cut_pet: None,
            placed: (-9.0, false),
            opened: -9.0,
            warm: 0,
            tet: Default::default(),
            edge_since: None,
            timer: None,
            toast: None,
            art: None,
            cjk: false,
            data_dirty: None,
            set_dirty: false,
            save_failed: false,
            weather_at: None,
            water_at: 0.0,
            task_in: String::new(),
            month: 0,
            seek: None,
            loud: None,
            save_at: None,
            peek: (0.0, -9.0),
            verses: Default::default(),
            pet: Pet::default(),
            pet_held: false,
            visit_at: 3600.0,
            trip_at: f64::MAX,
            act_at: f64::MAX,
            leaving: None,
            ghost: vec![],
            resting: false,
            tidy_at: Some(25.0).filter(|_| demo.is_none()),
            words_at: None,
            card: if card.starts_with("d3d") { "Direct3D" } else { "OpenGL" },
            ram: (0.0, -9.0),
            away: false,
            calm_at: 0.0,
            leave_first: false,
            shut: 0.0,
            section: (Section::General, -9.0),
            scrolls: vec![],
            rolled: None,
            wheel: Wheel::default(),
            renewed: false,
            perches: Default::default(),
            pet_seen: 0.0,
            greet_at: None,
            ticked: Local::now().naive_local(),
            cover_at: Cell::new(None),
            cal_at: None,
            cal_in: String::new(),
            cal_note: String::new(),
            cal_new: false,
            guiding: false,
            more_google: false,
            client_in: String::new(),
            client_note: String::new(),
            to_google: true,
            day: None,
            told: HashSet::new(),
            probe: probe::Probe::new(),
            nag_at: 20.0,
            beat: 1.0 / 60.0,
            frame_at: (Instant::now(), 0.0),
            hz: 60.0,
            quick: false,
            plugged: true,
            flowing: false,
            face: (0, -9.0),
            gone: None,
            ticker: Ticker::default(),
            line_at: -9.0,
            line: Cell::new((0, None)),
            demo: None,
        };
        if let Some(p) = &mut app.probe {
            p.about = app.win.about() + card;
        }
        app.pet.shuffle(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos() ^ d.as_secs() as u32));
        app.tab = app.set.shown().next().unwrap_or(Tab::Home);
        app.push_prefs();
        match demo {
            Some(dir) => app.demo = Some(Demo::fill(&mut app, dir)),
            None => {
                app.hub.start(rx);
                if let (Some(url), Some(key)) = (store::open_key(&app.set.script_url_sealed), store::open_key(&app.set.script_key_sealed)) {
                    app.hub.lock().bridge = Some(std::sync::Arc::new(Bridge { url, key }));
                }
                if let Some(t) = store::open_key(&app.set.google_token_sealed) {
                    let secret = store::open_key(&app.set.google_secret_sealed).unwrap_or_default();
                    app.hub.google_start(std::sync::Arc::new(Account::new(Default::default(), app.set.google_id.clone(), secret, t)));
                }
                app.greet_at = Some(2.0);
                // The installer asked whether to start with Windows; its answer counts.
                if let Some(on) = platform::installed().filter(|on| *on != app.set.autostart) {
                    app.set.autostart = on;
                    app.set_dirty = true;
                }
                if app.set.version != update::VERSION {
                    if update::newer(update::VERSION, &app.set.version) {
                        app.hub.lock().toast(Toast::Info { title: format!("Vòm đã lên bản {}", short(update::VERSION)), detail: String::new() });
                    }
                    app.set.version = update::VERSION.into();
                    app.set_dirty = true;
                }
                // Each version may be a new file; the start-up entry has to point at the one in use.
                if app.set.autostart {
                    platform::set_autostart(true);
                }
            }
        }
        app
    }

    pub fn go(&mut self, t: Tab, now: f64) {
        if t == self.tab {
            return;
        }
        let at = |t: Tab| self.set.shown().position(|x| x == t).unwrap_or(99);
        // The old tab is drawn once more and then fades while the new one comes in, so the notch is never empty.
        self.leaving = (self.reveal > 0.5).then_some((self.tab, self.turn));
        self.ghost.clear();
        self.turn = (now, if at(t) > at(self.tab) { 1.0 } else { -1.0 });
        self.tab = t;
    }

    /// Each tab is only as tall as what it holds.
    fn panel(&self) -> Vec2 {
        // One width for all, so the tab strip stays under the cursor from tab to tab.
        const W: f32 = 460.0;
        match self.tab {
            Tab::Home if self.hub.lock().media.as_ref().is_some_and(|m| m.dur > 0.0) => vec2(W, 156.0),
            Tab::Home => vec2(W, 140.0),
            Tab::Music if self.hub.lock().media.is_none() => vec2(W, 134.0),
            Tab::Music if self.set.show_lyrics && !self.hub.lock().lyrics.is_empty() => vec2(W, 178.0),
            Tab::Music => vec2(W, 152.0),
            Tab::Today => vec2(W, 98.0 + 23.0 * tabs::weeks(self.month) as f32),
            Tab::Timer => vec2(W, 160.0),
            Tab::Shelf if self.data.shelf.is_empty() => vec2(W, 128.0),
            Tab::Shelf => vec2(W, 72.0 + 36.0 * self.data.shelf.len().clamp(1, 4) as f32),
            Tab::Settings => vec2(W, 268.0),
        }
    }

    fn push_prefs(&self) {
        let mut l = self.hub.lock();
        (l.want_lyrics, l.want_updates) = (self.set.lyrics, self.set.auto_update);
    }

    pub fn touch(&mut self, now: f64) {
        self.data_dirty.get_or_insert(now);
    }

    fn flush(&mut self) {
        if self.demo.is_some() {
            return;
        }
        if self.data_dirty.take().is_some() {
            store::save("data.json", &self.data);
        }
        if std::mem::take(&mut self.set_dirty) | self.save_at.take().is_some() {
            store::save("settings.json", &self.set);
        }
    }

    fn check_saves(&mut self) {
        let bad = store::SAVE_FAILED.load(std::sync::atomic::Ordering::Relaxed);
        if bad && !self.save_failed {
            self.hub.lock().toast(Toast::Alarm { title: "Không lưu được dữ liệu".into(), detail: store::dir().display().to_string() });
        }
        self.save_failed = bad;
    }

    fn tick(&mut self, now: f64) {
        if let Some(t) = self.timer.filter(|t| t.running() && t.done(now)) {
            let (title, detail, next) = match t.mode {
                Mode::Focus => {
                    *self.data.focus.entry(Local::now().date_naive()).or_default() += (t.total / 60.0).round() as u32;
                    self.touch(now);
                    ("Xong một phiên tập trung", format!("Nghỉ {} phút nhé", self.set.break_min), Some(Timer::start(Mode::Break, self.set.break_min as f64 * 60.0, now)))
                }
                Mode::Break => ("Hết giờ nghỉ", "Vào phiên mới khi sẵn sàng".into(), None),
                _ => ("Hết giờ", t_label(t.total), None),
            };
            self.timer = next;
            platform::beep();
            self.hub.lock().toast(Toast::Alarm { title: title.into(), detail });
        }
        let wall = Local::now().naive_local();
        // The notch never sleeps longer than a minute, so a bigger hole means the computer did.
        if (wall - self.ticked).num_seconds() > 300 && self.demo.is_none() {
            self.greet_at = Some(now + 1.5);
            // Waits that failed while the screen was off deserve another try.
            self.win.pacer = Default::default();
        }
        self.ticked = wall;
        if self.greet_at.is_some_and(|t| now >= t) && self.warm >= 10 && !self.hub.lock().fullscreen {
            self.greet_at = None;
            self.greet(now);
        }
        let mut rang = false;
        for t in self.data.tasks.iter_mut().filter(|t| !t.done && !t.reminded && t.due.is_some_and(|d| d <= wall)) {
            t.reminded = true;
            rang = true;
            self.hub.lock().toast(Toast::Alarm { title: t.title.clone(), detail: "Đến giờ rồi".into() });
        }
        let every = self.set.nag_every_min as f64 * 60.0;
        if rang {
            platform::beep();
            self.touch(now);
            self.nag_at = now + every;
        }
        self.nag(now, every, wall);
        self.check_saves();
        let every = if self.set.water { self.set.water_every_min as f64 * 60.0 } else { 0.0 };
        if every > 0.0 && now - self.water_at >= every {
            self.water_at = now;
            if self.data.water_today() < self.set.water_goal {
                self.hub.lock().toast(Toast::Info { title: "Uống miếng nước nào".into(), detail: format!("{}/{} ly hôm nay", self.data.water_today(), self.set.water_goal) });
            }
        }
        if self.demo.is_none() && !self.set.city.is_empty() && self.weather_at.is_none_or(|t| now - t > 1800.0) {
            self.weather_at = Some(now);
            self.hub.fetch_weather(self.set.city.clone());
        }
        let found;
        {
            let mut l = self.hub.lock();
            if let Some(t) = l.google_new.take() {
                self.set.google_token_sealed = store::seal_key(&t);
                self.set_dirty = true;
            }
            if let Some(url) = l.bridge_new.take() {
                self.set.script_url_sealed = store::seal_key(&url);
                self.set_dirty = true;
                l.toast(Toast::Info { title: "Đã nối, thêm lịch được rồi".into(), detail: "Gõ ngày, giờ, nội dung ở tab Hôm nay".into() });
            }
            if std::mem::take(&mut l.google_lost) {
                self.set.google_token_sealed.clear();
                self.set_dirty = true;
            }
            let link = l.link_found.take();
            let loaded = !l.events_loading && !l.link_wait;
            if self.cal_new && loaded && link.is_none() {
                self.cal_new = false;
                let n = l.events.iter().filter(|e| e.end > wall).count();
                let t = if l.events_err.is_empty() { Toast::Info { title: "Đã nối Google Calendar".into(), detail: format!("{n} sự kiện sắp tới") } } else { Toast::Alarm { title: "Chưa đọc được lịch".into(), detail: l.events_err.clone() } };
                l.toast(t);
            }
            found = link;
            if let Some((typed, why)) = l.add_failed.take() {
                // Give the words back so nothing has to be typed twice.
                if self.task_in.is_empty() {
                    self.task_in = typed;
                }
                l.toast(Toast::Alarm { title: "Chưa lên được Google".into(), detail: why });
            }
        }
        match found {
            Some(Ok(link)) => self.add_calendar(&link, now),
            Some(Err(e)) => self.cal_note = e,
            None => {}
        }
        let (every, busy) = { let l = self.hub.lock(); (l.calendar_every(), l.events_loading) };
        // Opening the notch is when someone looks, so it checks again right then.
        let due = |t: f64| now - t > every || self.opened > t && now - t > 10.0;
        if self.demo.is_none() && !self.set.calendars.is_empty() && self.cal_at.is_none_or(|t| due(t) && (!busy || now - t > 90.0)) {
            self.sync_calendar(now);
        }
        let events = self.hub.lock().events.clone();
        for e in events.iter().skip_while(|e| e.start < wall - chrono::Duration::days(1)).take_while(|e| e.start <= wall + chrono::Duration::minutes(10)) {
            if !e.all_day && e.start > wall && self.told.insert((e.start, e.title.clone())) {
                platform::beep();
                let mins = ((e.start - wall).num_seconds() as f32 / 60.0).ceil();
                self.hub.lock().toast(Toast::Alarm { title: e.title.clone(), detail: format!("{} lúc {}, còn {mins} phút", if e.place.is_empty() { "Bắt đầu" } else { &e.place }, e.start.format("%H:%M")) });
            }
        }
        if std::mem::take(&mut self.set_dirty) {
            self.save_at = Some(now + 0.5);
        }
        if self.save_at.is_some_and(|t| now >= t) || self.data_dirty.is_some_and(|t| now - t > 1.0) {
            self.flush();
        }
        // While the calendar link is being fetched in the browser, the closed notch says what to look for.
        let waiting = self.hub.lock().link_wait;
        if waiting && (self.toast.is_none() || self.guiding) && self.demo.is_none() {
            let detail = if self.cal_note.is_empty() { "Bấm tên lịch bên trái, kéo xuống gần cuối, bấm sao chép".into() } else { self.cal_note.clone() };
            self.toast = Some((Toast::Info { title: "Tìm \"Địa chỉ bí mật ở định dạng iCal\"".into(), detail }, now + 400.0));
            self.guiding = true;
        } else if self.guiding && !waiting {
            self.guiding = false;
            if let Some(t) = &mut self.toast {
                t.1 = now;
            }
        }
        if self.toast.as_ref().is_some_and(|t| now >= t.1) {
            self.gone = self.toast.take().map(|t| (t.0, now));
        }
        let mut l = self.hub.lock();
        // Someone turning a knob is looking for it now, so only an alarm may stand in the way.
        if self.away {
            l.toasts.retain(|t| matches!(t, Toast::Alarm { .. } | Toast::File { .. }));
            return;
        }
        let live = self.toast.as_ref().is_some_and(|t| !matches!(t.0, Toast::Alarm { .. }));
        let newer = matches!(l.toasts.front(), Some(Toast::Volume { .. } | Toast::Brightness(_)));
        if self.toast.is_none() || (live && newer) {
            while let Some(t) = l.toasts.pop_front() {
                let alarm = matches!(t, Toast::Alarm { .. });
                let file = matches!(t, Toast::File { .. });
                if alarm || if file { self.set.downloads } else { self.set.popups } {
                    self.guiding = false;
                    self.toast = Some((t, now + if alarm { 7.0 } else if file { 5.0 } else { 2.2 }));
                    break;
                }
            }
        }
    }

    /// Brings undone tasks up again. Someone looking at the notch, or at something full screen, is left alone.
    fn nag(&mut self, now: f64, every: f64, wall: chrono::NaiveDateTime) {
        self.nag_at = self.nag_at.min(now + every.max(60.0));
        if self.open {
            self.nag_at = self.nag_at.max(now + 60.0);
        }
        if every == 0.0 || now < self.nag_at || self.demo.is_some() || (self.set.hide_on_fullscreen && self.hub.lock().fullscreen) {
            return;
        }
        self.nag_at = now + every;
        let late = self.data.late(wall);
        let Some((first, due)) = late.first().and_then(|t| Some((t, t.due?))) else { return };
        let (title, detail) = match late.len() {
            1 => (first.title.clone(), format!("Chưa làm, trễ {}", store::ago(due, wall))),
            n => (format!("Còn {n} việc chưa làm"), late.iter().map(|t| t.title.as_str()).collect::<Vec<_>>().join(", ")),
        };
        self.hub.lock().toast(Toast::Alarm { title, detail });
        platform::beep();
    }

    /// Opening the notch because it says something is undone should land on that thing.
    fn face_tasks(&mut self) {
        let asked = matches!(self.toast, Some((Toast::Alarm { .. }, _)));
        if asked && self.set.shown().any(|t| t == Tab::Today) && !self.data.late(Local::now().naive_local()).is_empty() {
            (self.tab, self.day, self.month) = (Tab::Today, None, 0);
            // Seen now, so it needn't come back when the notch closes.
            self.toast = None;
        }
    }

    /// Once closed, the notch is back on its first page for the next time.
    fn go_home(&mut self, now: f64) {
        if self.open || self.reveal > 0.0 || self.demo.is_some() || self.probe.is_some() {
            self.shut = now;
            return;
        }
        // Linking a calendar takes trips to the browser and back.
        let linking = self.tab == Tab::Settings && self.section.0 == Section::Calendar && now - self.shut < 120.0;
        if !linking {
            let home = self.set.shown().find(|t| *t == Tab::Home).or(self.set.shown().next());
            self.tab = home.unwrap_or(Tab::Home);
        }
    }

    /// Đóm drops in unlit, catches light, twirls, and says what the day holds.
    fn greet(&mut self, now: f64) {
        if self.set.pet == PetWhen::Never {
            return;
        }
        self.pet.greet(now);
        if self.set.popups && self.toast.is_none() {
            let wall = Local::now().naive_local();
            let title = match wall.hour() { 4..=10 => "Chào buổi sáng", 11..=12 => "Chào buổi trưa", 13..=17 => "Chào buổi chiều", _ => "Chào buổi tối" };
            let tasks = self.data.tasks.iter().filter(|t| !t.done && t.due.is_none_or(|d| d.date() <= wall.date())).count();
            let events = self.hub.lock().events.iter().filter(|e| e.on(wall.date()) && e.end > wall).count();
            let detail = match (tasks, events) {
                (0, 0) => "Hôm nay chưa có việc nào".to_string(),
                (t, 0) => format!("Hôm nay có {t} việc"),
                (0, e) => format!("Hôm nay có {e} lịch hẹn"),
                (t, e) => format!("Hôm nay có {t} việc và {e} lịch hẹn"),
            };
            self.toast = Some((Toast::Info { title: title.into(), detail }, now + pet::HELLO as f64 - 0.4));
        }
    }

    pub fn add_calendar(&mut self, link: &str, now: f64) {
        let sealed = store::seal_key(link);
        if sealed.is_empty() {
            self.cal_note = "Windows không mã hóa được link nên chưa lưu.".into();
        } else {
            self.cal_note.clear();
            if !self.set.calendars.iter().any(|c| store::open_key(c).as_deref() == Some(link)) {
                self.set.calendars.push(sealed);
                self.set_dirty = true;
            }
            self.cal_new = true;
            self.sync_calendar(now);
        }
    }

    /// A new version is in place: start it at a moment when nobody would notice.
    fn renew(&mut self, now: f64, busy: bool) {
        let calm = !busy && !self.open && self.toast.is_none() && self.timer.is_none() && !self.playing() && !self.pet.greeting(now) && !self.pet.visiting(now) && self.data_dirty.is_none();
        if !calm || self.renewed || self.demo.is_some() || !self.set.auto_update || !matches!(self.hub.lock().update, Update::Ready(_)) {
            self.calm_at = now;
        } else if now - self.calm_at > 5.0 {
            self.renewed = true;
            update::restart();
        }
    }

    pub fn sync_calendar(&mut self, now: f64) {
        self.cal_at = Some(now);
        self.hub.fetch_calendars(self.set.calendars.iter().filter_map(|c| store::open_key(c)).collect());
    }

    fn mood(&self, now: f64) -> Mood {
        if matches!(self.toast, Some((Toast::Alarm { .. }, _))) {
            Mood::Alarm
        } else if let Some(t) = self.timer.filter(|t| t.mode == Mode::Focus && t.running()) {
            Mood::Focus(1.0 - t.progress(now))
        } else if self.playing() {
            Mood::Music
        } else if !self.open && now - self.pet_seen > 12.0 {
            Mood::Asleep
        } else {
            Mood::Calm
        }
    }

    /// Now and then the pet does something nobody asked for. Never over a running timer, a message, typing
    /// or a full-screen program, and a press sends it home.
    fn pet_whims(&mut self, ctx: &Context, now: f64, busy: bool, panel: Rect) {
        if self.demo.is_some() || self.probe.as_ref().is_some_and(|p| p.way(now).is_some()) {
            return;
        }
        let (pressed, still) = ctx.input(|i| (i.pointer.any_pressed() || !i.keys_down.is_empty(), i.pointer.time_since_last_click() > 2.5));
        if pressed {
            self.pet.go_home(now);
        }
        let calm = self.set.pet_visits && self.set.pet != PetWhen::Never && !busy && !pressed && !self.pet_held && self.toast.is_none() && !self.timer.is_some_and(|t| t.running()) && !self.hub.lock().fullscreen && !self.pet.greeting(now);
        if now >= self.visit_at {
            // Asked again right now: a game may have started since anyone last looked.
            let free = calm && !self.open && !platform::fullscreen();
            if free {
                let act = self.pet.choose();
                self.pet.drop_by(now, act);
            }
            // About an hour apart; at a bad moment, a while later.
            self.visit_at = now + if free { 3300.0 + 600.0 * self.pet.rand() as f64 } else { 300.0 };
        }
        // Small scenes where it hangs, between flights.
        if !self.open {
            self.act_at = f64::MAX;
        } else if self.act_at == f64::MAX {
            self.act_at = now + 2.5 + 4.0 * self.pet.rand() as f64;
        } else if now >= self.act_at {
            if calm && still && self.pet.out == 1.0 && !self.pet.flying() && !self.pet.acting(now) {
                let act = self.pet.choose();
                self.pet.play(now, act);
            }
            self.act_at = now + 9.0 + 9.0 * self.pet.rand() as f64;
        }
        if !self.open {
            self.trip_at = f64::MAX;
        } else if self.trip_at == f64::MAX {
            // Sometimes right as the notch opens, otherwise after a while.
            self.trip_at = now + if self.pet.rand() < 0.3 { 1.1 } else { 14.0 + 20.0 * self.pet.rand() as f64 };
        } else if now >= self.trip_at {
            if calm && still && self.pet.out == 1.0 && !self.pet.acting(now) && !ctx.wants_keyboard_input() {
                let stops = self.route(panel);
                self.pet.wander(now, stops);
            }
            self.trip_at = now + 25.0 + 40.0 * self.pet.rand() as f64;
        }
    }

    /// Along the tabs, or in and out between the tasks in sight, or a loop round the panel.
    fn route(&mut self, r: Rect) -> Vec<Pos2> {
        let rows = self.perches.borrow().clone();
        let at = |x: f32, y: f32| Pos2::new(egui::lerp(r.x_range(), x), y);
        let strip = r.top() + PAD.y + 11.0;
        let low = r.bottom() - 30.0;
        if rows.len() > 1 {
            // Weaves down through the gaps, one side and then the other, and back up the middle.
            let mut v = vec![at(0.62, strip + 14.0)];
            for (i, row) in rows.iter().take(5).enumerate() {
                v.push(Pos2::new(egui::lerp(row.x_range(), if i % 2 == 0 { 0.88 } else { 0.2 }), row.bottom()));
            }
            v.push(at(0.55, low));
            return v;
        }
        let kind = self.pet.rand();
        let mid = at(0.5, (strip + low) / 2.0);
        let ring = |n: usize, turns: f32, f: &dyn Fn(f32) -> Vec2| -> Vec<Pos2> { (0..n).map(|i| mid + f(i as f32 / n as f32 * turns * std::f32::consts::TAU)).collect() };
        let (wide, tall) = (r.width() * 0.36, (low - strip) * 0.5);
        let mut v = if kind < 0.2 {
            // A figure of eight.
            ring(9, 1.0, &|a| vec2(a.sin() * wide, (2.0 * a).sin() * tall))
        } else if kind < 0.4 {
            // Round and inwards.
            ring(9, 2.0, &|a| vec2(a.cos() * wide, a.sin() * tall) * (1.0 - a / 18.0))
        } else if kind < 0.6 {
            // Hops along the strip, stopping a moment at each place.
            [0.72, 0.5, 0.28, 0.08].into_iter().flat_map(|x| [at(x, strip + 4.0), at(x + 0.004, strip + 4.0)]).collect()
        } else if kind < 0.8 {
            vec![at(0.8, strip + 6.0), at(0.52, strip), at(0.28, strip + 5.0), at(0.08, strip), at(0.1, low), at(0.5, low - 8.0)]
        } else {
            vec![at(0.55, low), at(0.3, strip + 26.0), at(0.08, low - 10.0), at(0.4, strip + 8.0), at(0.75, strip + 18.0)]
        };
        if self.pet.rand() < 0.5 {
            v.reverse();
        }
        v
    }

    /// Where the pet's thread leaves the notch: the middle of the closed lip, the right of an open panel.
    fn hook(&self) -> Pos2 {
        let side = (self.size.x / 2.0 - 58.0).max(0.0) * ease(self.reveal);
        Pos2::new(WINDOW.x / 2.0 + side, self.size.y - 1.0)
    }

    fn sync_art(&mut self, ctx: &Context) {
        let l = self.hub.lock();
        match &l.art {
            Some(img) if self.art.as_ref().is_none_or(|a| a.0 != l.song) => {
                let tex = ctx.load_texture("cover", (**img).clone(), egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR });
                self.art = Some((l.song, tex, accent(img)));
            }
            None => self.art = None,
            _ => {}
        }
        if !self.cjk && (l.media.as_ref().is_some_and(|m| is_cjk(&m.title) || is_cjk(&m.artist)) || l.lyrics.iter().any(|x| is_cjk(&x.text))) {
            self.cjk = true;
            install(ctx, true);
        }
    }

    fn accent(&self) -> Color32 {
        self.art.as_ref().map_or(GOLD, |a| a.2)
    }

    fn playing(&self) -> bool {
        self.hub.lock().media.as_ref().is_some_and(|m| m.playing)
    }

    /// Music that the closed notch should show.
    fn playing_shown(&self) -> bool {
        self.set.music_in_notch && self.playing()
    }

    /// The line being sung, steady against a wobbling position.
    fn line_now(&self, l: &crate::live::Live) -> Option<usize> {
        let (song, was) = self.line.get();
        let i = lrc::follow(&l.lyrics, l.sung(), was.filter(|_| song == l.looks));
        self.line.set((l.looks, i));
        i
    }

    fn low_battery(&self) -> Option<u8> {
        self.hub.lock().power.filter(|b| b.percent <= 20 && !b.plugged).map(|b| b.percent)
    }

    /// Something is using the microphone or camera, and the person wants to be told.
    fn watched(&self) -> bool {
        let l = self.hub.lock();
        self.set.privacy_dots && !(l.mic.is_empty() && l.cam.is_empty())
    }

    /// Size of the notch when it is closed.
    fn closed_size(&self, ui: &Ui, lyric: Option<&String>) -> Vec2 {
        if let Some((t, _)) = &self.toast {
            return toast_size(ui, t);
        }
        let playing = self.playing_shown();
        let late = self.late_face();
        // Room for the red count beside whatever else is showing.
        let extra = if late.is_some() { 1.0 } else { 0.0 };
        match lyric {
            Some(_) if self.timer.is_none() => {
                let w = self.ticker.wide;
                vec2((w + 84.0 + 32.0 * extra).clamp(150.0, 508.0), if self.ticker.rows > 1 { 42.0 } else { 27.0 })
            }
            _ if self.timer.is_some() => vec2(136.0 + 20.0 * extra, 24.0),
            _ if playing => vec2(92.0 + 20.0 * extra, 24.0),
            _ if late.is_some() => {
                let (title, tail, _) = late.unwrap_or_default();
                let w = ui.fonts(|f| f.layout_no_wrap(title, plain(12.5), SHELL).size().x + f.layout_no_wrap(tail, strong(11.0), SHELL).size().x);
                vec2((w + 56.0).clamp(130.0, 260.0), 24.0)
            }
            _ if self.low_battery().is_some() => vec2(72.0, 20.0),
            // Nothing going on: a thin lip, just enough to aim at.
            _ if self.watched() => vec2(84.0, 11.0),
            _ => vec2(84.0, 7.0),
        }
    }

    /// The task that has waited longest, how late or how many more there are, and the count.
    fn late_face(&self) -> Option<(String, String, usize)> {
        let wall = Local::now().naive_local();
        let l = self.data.late(wall);
        let t = l.first()?;
        let tail = if l.len() > 1 { format!("+{}", l.len() - 1) } else { format!("trễ {}", store::ago(t.due?, wall)) };
        Some((t.title.clone(), tail, l.len()))
    }

    /// The longest row of lyrics the closed notch can hold.
    fn verse_room(&self) -> f32 {
        if self.late_face().is_some() { 388.0 } else { 420.0 }
    }

    /// Which kind of thing the closed notch shows.
    fn face_kind(&self, lyric: bool) -> u8 {
        match &self.toast {
            Some((Toast::Volume { .. }, _)) => 1,
            Some((Toast::Brightness(_), _)) => 2,
            Some((Toast::Info { .. }, _)) => 3,
            Some((Toast::Alarm { .. }, _)) => 4,
            Some((Toast::File { .. }, _)) => 10,
            None if self.timer.is_some() => 5,
            None if self.playing_shown() => if lyric { 6 } else { 7 },
            None if self.late_face().is_some() => 8,
            None if self.low_battery().is_some() => 9,
            None => 0,
        }
    }

    /// The cover art is between its closed and open places.
    pub fn flying(&self) -> bool {
        self.reveal > 0.0 && self.reveal < 1.0 && self.art.is_some() && self.timer.is_none() && self.toast.is_none() && matches!(self.tab, Tab::Home | Tab::Music) && self.playing_shown()
    }

    /// The line to show on the closed notch.
    fn lyric_now(&self) -> Option<String> {
        let l = self.hub.lock();
        if !self.set.music_in_notch || !self.set.show_lyrics || !self.set.lyrics_in_notch || !l.media.as_ref().is_some_and(|m| m.playing) {
            return None;
        }
        self.line_now(&l).map(|i| l.lyrics[i].text.clone()).filter(|x| !x.is_empty())
    }

    fn draw_toast(&self, ui: &mut Ui, r: Rect, t: &Toast) {
        let p = ui.painter().clone();
        let words = match t {
            Toast::File { path, size, more } => Some(file_words(path, size, *more)),
            _ => None,
        };
            let inner = r.shrink2(vec2(18.0, 0.0));
            match t {
                Toast::Volume { level, muted } => {
                    icon(&p, Pos2::new(inner.left() + 6.0, r.center().y), 7.0, if *muted { Icon::Mute } else { Icon::Speaker }, SHELL);
                    let v = swing(ui.ctx(), egui::Id::new("loud"), if *muted { 0.0 } else { *level }, 24.0).clamp(0.0, 1.0);
                    bar(ui, Rect::from_min_max(Pos2::new(inner.left() + 24.0, r.center().y - 3.0), Pos2::new(inner.right() - 40.0, r.center().y + 3.0)), v, GOLD);
                    line(ui, inner.right_center(), Align2::RIGHT_CENTER, &if *muted { "Tắt".into() } else { format!("{:.0}%", v * 100.0) }, strong(13.0), SHELL, 44.0);
                }
                Toast::Brightness(b) => {
                    let used = line(ui, inner.left_center(), Align2::LEFT_CENTER, "Độ sáng", plain(13.0), DIM, 80.0);
                    let v = swing(ui.ctx(), egui::Id::new("bright"), *b, 24.0).clamp(0.0, 1.0);
                    bar(ui, Rect::from_min_max(Pos2::new(inner.left() + used + 12.0, r.center().y - 3.0), Pos2::new(inner.right() - 40.0, r.center().y + 3.0)), v, GOLD);
                    line(ui, inner.right_center(), Align2::RIGHT_CENTER, &format!("{:.0}%", v * 100.0), strong(13.0), SHELL, 44.0);
                }
                Toast::File { .. } => {
                    let (title, detail) = words.unwrap_or_default();
                    line(ui, Pos2::new(r.center().x, r.top() + 13.0), Align2::CENTER_CENTER, &title, strong(12.5), GOLD, inner.width());
                    line(ui, Pos2::new(r.center().x, r.top() + 29.0), Align2::CENTER_CENTER, &detail, plain(11.5), SHELL, inner.width());
                }
                Toast::Info { title, detail } | Toast::Alarm { title, detail } => {
                    let alarm = matches!(t, Toast::Alarm { .. });
                    let c = if alarm { RED } else { GOLD };
                    if detail.is_empty() {
                        line(ui, inner.center(), Align2::CENTER_CENTER, title, strong(13.5), c, inner.width());
                    } else {
                        line(ui, Pos2::new(r.center().x, r.top() + 13.0), Align2::CENTER_CENTER, title, strong(12.5), c, inner.width());
                        line(ui, Pos2::new(r.center().x, r.top() + 29.0), Align2::CENTER_CENTER, detail, plain(11.5), SHELL, inner.width());
                    }
                }
            }
    }

    fn draw_closed(&self, ui: &mut Ui, r: Rect, lyric: Option<&String>, now: f64) {
        if let Some((t, _)) = &self.toast {
            return self.draw_toast(ui, r, t);
        }
        let p = ui.painter().clone();
        let late = self.late_face();
        // A ring spreads from the red mark a few times at the top of each minute: seen, not nagging.
        let ring = |c: Pos2, size: f32| {
            let s = Local::now().timestamp_millis().rem_euclid(60_000) as f32 / 1000.0;
            if s < PULSE {
                let k = (s / 1.2).fract();
                p.circle_filled(c, size + 5.0 * ease(k), RED.gamma_multiply(0.45 * (1.0 - k)));
            }
        };
        let (low, playing) = (self.low_battery(), self.playing_shown());
        let mid = r.center().y - 0.5;
        let (left, right) = (r.left() + 9.0, r.right() - 10.0);
        let mut dots = r.center().x - 2.0;
        if let Some(t) = &self.timer {
            let c = if t.mode == Mode::Break { GREEN } else { GOLD };
            bar(ui, Rect::from_min_size(Pos2::new(left + 2.0, mid - 2.0), vec2(52.0, 4.0)), t.progress(now), c);
            line(ui, Pos2::new(right, mid), Align2::RIGHT_CENTER, &t.face(now), strong(12.0), if t.running() { SHELL } else { DIM }, 60.0);
            dots = left + 63.0;
        } else if playing {
            let cover = Rect::from_center_size(Pos2::new(left + 8.0, mid), Vec2::splat(16.0));
            match &self.art {
                Some(_) if self.flying() => {}
                Some(a) => egui::Image::new(&a.1).corner_radius(4).paint_at(ui, cover),
                None => { p.rect_filled(cover, 4, RAISED); }
            }
            if lyric.is_some() {
                // Each new line rises into place as the last one leaves upwards. Both are laid out at the
                // width the notch is heading for: refitting them to every step of the way would flicker.
                let t = &self.ticker;
                let k = ease(((now - t.since) / Ticker::TURN) as f32);
                let room = self.verse_room();
                if k < 1.0 {
                    drift(ui, Pos2::new(r.center().x, mid - k * 10.0), &t.old, SHELL.gamma_multiply((1.0 - k * 1.6).max(0.0)), room);
                }
                drift(ui, Pos2::new(r.center().x, mid + (1.0 - k) * 10.0), &t.text, SHELL.gamma_multiply(k), room);
                dots = left + 23.0;
            }
            for i in 0..4 {
                let k = now as f32 * 5.0 + i as f32 * 1.7;
                let h = 3.5 + 4.5 * (k.sin() * (k * 0.63).cos()).abs() * 1.6;
                p.rect_filled(Rect::from_center_size(Pos2::new(right - 14.0 + i as f32 * 4.6, mid), vec2(2.6, h)), 1, self.accent());
            }
        } else if let Some((title, tail, _)) = &late {
            let c = Pos2::new(left + 7.0, mid);
            ring(c, 5.0);
            p.circle_stroke(c, 5.0, egui::Stroke::new(1.8_f32, RED));
            let used = line(ui, Pos2::new(right - 2.0, mid), Align2::RIGHT_CENTER, tail, strong(11.0), RED, 90.0);
            line(ui, Pos2::new(left + 19.0, mid), Align2::LEFT_CENTER, title, plain(12.5), SHELL, right - left - 29.0 - used);
            dots = r.right() - 5.0;
        } else if let Some(b) = low {
            line(ui, r.center(), Align2::CENTER_CENTER, &format!("Pin {b}%"), strong(11.0), RED, 60.0);
            dots = left;
        }
        if let Some((_, _, n)) = late.as_ref().filter(|_| playing || self.timer.is_some()) {
            let c = Pos2::new(dots + 4.0, mid);
            ring(c, 6.5);
            p.circle_filled(c, 6.5, RED);
            p.text(c, Align2::CENTER_CENTER, n.min(&9), strong(9.5), Color32::BLACK);
            dots += 17.0;
        }
        if self.watched() {
            let l = self.hub.lock();
            let on: Vec<Color32> = [(!l.mic.is_empty(), GOLD), (!l.cam.is_empty(), GREEN)].into_iter().filter(|x| x.0).map(|x| x.1).collect();
            for (i, c) in on.iter().enumerate() {
                p.circle_filled(Pos2::new(dots + i as f32 * 8.0, mid), 2.4, *c);
            }
        }
    }

    /// The wheel goes from tab to tab, wherever the cursor is; only a list with more to
    /// show keeps it until its end.
    fn wheel_tabs(&mut self, ui: &Ui, now: f64) {
        let lists = std::mem::take(&mut self.scrolls);
        if !self.open || self.warm < 10 && self.demo.is_none() {
            return;
        }
        let top = ui.max_rect().top();
        let (by, at) = ui.input(|i| {
            // Held keys are left alone on purpose: while another window has the keyboard Windows can go on
            // saying that Alt is down long after it was let go.
            let by: Vec2 = i.events.iter().map(|e| match e {
                Event::MouseWheel { unit, delta, .. } => match unit {
                    egui::MouseWheelUnit::Point => *delta / 40.0,
                    egui::MouseWheelUnit::Line => *delta,
                    egui::MouseWheelUnit::Page => vec2(delta.x.signum(), delta.y.signum()),
                },
                _ => Vec2::ZERO,
            }).fold(Vec2::ZERO, |a, b| a + b);
            (by, i.pointer.hover_pos())
        });
        let strip = at.is_some_and(|p| p.y < top + 26.0);
        if !strip && !self.set.wheel_tabs {
            return;
        }
        // Rolling on from tab to tab with the cursor at rest, a list that comes under it is only passed by.
        // After stopping there for a moment, the list gets the wheel.
        self.rolled = self.rolled.filter(|from| now - self.wheel.turned < 0.8 && at.is_some_and(|p| p.distance(*from) < 4.0));
        let own = !strip && self.rolled.is_none() && at.is_some_and(|p| lists.iter().any(|(r, up, down)| r.contains(p) && if by.y > 0.0 { *up } else { *down }));
        let step = self.wheel.turn(if strip { by.x + by.y } else { by.y }, own, now);
        if self.wheel.busy(now) {
            // Otherwise the tab just reached would start scrolling under the cursor.
            ui.ctx().input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
        let tabs: Vec<Tab> = self.set.shown().collect();
        // Settings stand after the last tab.
        let from = tabs.iter().position(|t| *t == self.tab).unwrap_or(tabs.len()) as i32;
        if let Some(t) = tabs.get((from + step).max(0) as usize).filter(|t| step != 0 && **t != self.tab) {
            self.go(*t, now);
            self.rolled = at;
        }
    }

    fn draw_open(&mut self, ui: &mut Ui, now: f64) {
        self.perches.borrow_mut().clear();
        self.wheel_tabs(ui, now);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for t in self.set.shown().collect::<Vec<_>>() {
                let on = self.tab == t;
                let id = ui.id().with(("tab", t));
                // The chosen tab opens out to show its name; the others are just icons.
                let k = ui.ctx().animate_bool_with_time_and_easing(id, on, 0.28, ease);
                let g = ui.fonts(|f| f.layout_no_wrap(name_of(t).into(), strong(11.5), GOLD));
                let (r, _) = ui.allocate_exact_size(vec2(27.0 + (g.size().x + 5.0) * k, 22.0), egui::Sense::hover());
                let resp = ui.interact(r, id.with("hit"), egui::Sense::click());
                ui.painter().rect_filled(r.shrink2(vec2(1.0, 0.0)), 8, RAISED.gamma_multiply(k.max(if resp.hovered() { 0.5 } else { 0.0 })));
                let c = if on { GOLD } else if resp.hovered() || resp.has_focus() { SHELL } else { DIM };
                icon(ui.painter(), Pos2::new(r.left() + 13.5, r.center().y), 6.2, icon_of(t), c);
                if k > 0.0 {
                    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                    p.galley(Pos2::new(r.left() + 25.0, r.center().y - g.size().y / 2.0), g, GOLD.gamma_multiply(k));
                }
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, name_of(t)));
                if resp.clicked() {
                    self.go(t, now);
                }
                if !on {
                    resp.on_hover_text(name_of(t));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, Icon::Gear, 22.0, "Cài đặt", self.tab == Tab::Settings).clicked() {
                    self.go(Tab::Settings, now);
                }
                if icon_button(ui, Icon::Pin, 22.0, if self.pinned { "Bỏ ghim" } else { "Ghim, không tự đóng" }, self.pinned).clicked() {
                    self.pinned = !self.pinned;
                }
                let l = self.hub.lock();
                if let Some(b) = l.power {
                    let c = if b.plugged { GREEN } else if b.percent <= 20 { RED } else { DIM };
                    ui.add_space(3.0);
                    ui.label(egui::RichText::new(format!("{}%", b.percent)).font(plain(11.0)).color(c)).on_hover_text(if b.plugged { "Pin laptop, đang cắm sạc" } else { "Pin laptop" });
                    ui.add_space(3.0);
                    let (r, _) = ui.allocate_exact_size(vec2(if b.plugged { 27.0 } else { 19.0 }, 22.0), egui::Sense::hover());
                    battery(ui.painter(), r, b.percent as f32 / 100.0, b.plugged, c);
                }
                if let Some(b) = l.headset {
                    let c = if b <= 20 { RED } else { DIM };
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(format!("{b}%")).font(plain(11.0)).color(c)).on_hover_text(format!("Pin {}", l.output));
                    ui.add_space(3.0);
                    let (r, _) = ui.allocate_exact_size(vec2(12.0, 22.0), egui::Sense::hover());
                    icon(ui.painter(), r.center(), 6.0, Icon::Ears, c);
                }
            });
        });
        ui.add_space(4.0);
        if let Some((tab, turn)) = self.leaving.take() {
            let entries = |ui: &Ui| ui.ctx().graphics(|g| g.get(ui.layer_id()).map_or(0, |l| l.all_entries().len()));
            let from = entries(ui);
            let to = std::mem::replace(&mut self.tab, tab);
            self.draw_page(ui, now, turn);
            self.tab = to;
            self.ghost = ui.ctx().graphics(|g| g.get(ui.layer_id()).map_or(vec![], |l| l.all_entries().skip(from).cloned().collect()));
            return;
        }
        let t = ((now - self.turn.0) / LEAVE) as f32;
        if t >= 1.0 {
            self.ghost = vec![];
        }
        for g in &self.ghost {
            let mut p = ui.painter().with_clip_rect(g.clip_rect.intersect(ui.clip_rect()));
            p.multiply_opacity(1.0 - ease(t));
            let mut shape = g.shape.clone();
            shape.translate(vec2(-self.turn.1 * 10.0 * ease(t), 0.0));
            p.add(shape);
        }
        self.draw_page(ui, now, self.turn);
    }

    /// What the chosen tab holds, sliding in since `turn`.
    fn draw_page(&mut self, ui: &mut Ui, now: f64, turn: (f64, f32)) {
        // Columns come in one after another; `fields` reads when it all began.
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("entered"), (turn.0.max(self.opened), turn.1 * if turn.0 >= self.opened { 1.0 } else { 0.0 })));
        let k = ease(((now - turn.0) / 0.28) as f32);
        let area = ui.available_rect_before_wrap().translate(vec2(turn.1 * 14.0 * (1.0 - k), 0.0));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(area).id_salt(self.tab));
        c.multiply_opacity(k);
        self.draw_tab(&mut c, now);
    }
}

/// Turns of the mouse wheel, made into steps from tab to tab.
#[derive(Default)]
struct Wheel {
    sum: f32,
    /// When it last turned, when it last changed the tab, and whether this turn belongs to the tabs.
    turned: f64,
    stepped: f64,
    ours: bool,
    /// This turn has already moved a tab.
    moved: bool,
}

impl Wheel {
    /// Seconds between one tab and the next.
    const PACE: f64 = 0.28;
    /// How many tabs to move, given how far the wheel went and whether a list under the cursor wants it.
    fn turn(&mut self, by: f32, list: bool, now: f64) -> i32 {
        if by == 0.0 {
            return 0;
        }
        // Whoever has the wheel keeps it until it rests, whatever comes under the cursor meanwhile.
        if now - self.turned > 0.4 {
            (self.sum, self.ours, self.moved) = (0.0, !list, false);
        }
        self.turned = now;
        if !self.ours {
            return 0;
        }
        if self.sum * by < 0.0 {
            self.sum = 0.0;
        }
        self.sum += by;
        // One tab at a time, each given the time to come in.
        if now - self.stepped < Self::PACE {
            self.sum = 0.0;
            return 0;
        }
        // A touchpad sends a flood of small turns: the first tab comes at a light stroke, the rest one at a time.
        if self.sum.abs() < if self.moved { 0.99 } else { 0.25 } {
            return 0;
        }
        let step = if self.sum > 0.0 { -1 } else { 1 };
        (self.sum, self.stepped, self.moved) = (0.0, now, true);
        step
    }
    fn busy(&self, now: f64) -> bool {
        self.ours && now - self.turned < 0.4
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::Wheel;
    #[test]
    fn wheel_steps() {
        let mut w = Wheel { turned: -9.0, stepped: -9.0, ..Default::default() };
        // One notch, one tab; down is onwards.
        assert_eq!([w.turn(-1.0, false, 1.0), w.turn(-1.0, false, 1.1), w.turn(0.0, false, 1.2), w.turn(-1.0, false, 1.3), w.turn(1.0, false, 1.6)], [1, 0, 0, 1, -1]);
        // Still turning when a list slides under the cursor: the tabs keep it. After a rest the list gets it.
        assert_eq!([w.turn(-1.0, true, 1.9), w.turn(-1.0, true, 3.0), w.turn(-1.0, true, 3.2)], [1, 0, 0]);
        assert!(!w.busy(3.3));
        // A touchpad's small turns add up, but never race through the tabs.
        let steps: i32 = (0..60).map(|i| w.turn(-0.2, false, 5.0 + i as f64 * 0.01)).sum();
        assert!((2..=3).contains(&steps), "{steps}");
        // A light stroke on a touchpad is a third of a notch, and still moves one tab, once.
        let light: i32 = (0..7).map(|i| w.turn(-0.05, false, 9.0 + i as f64 * 0.01)).sum();
        assert_eq!(light, 1);
        // Turning over a list and then moving off it while still turning leaves the tabs alone.
        assert_eq!([w.turn(-1.0, true, 12.0), w.turn(-1.0, false, 12.2)], [0, 0]);
    }
}

/// Seconds at the top of each minute that an undone task's mark pulses for.
const PULSE: f32 = 3.0;
/// Seconds an old message takes to fade.
const FADE: f64 = 0.16;
/// Seconds the tab just left takes to fade.
const LEAVE: f64 = 0.24;
/// Room for the tallest tab. The open window is cut to this once, so changing tabs never recuts it.
const TALLEST: Vec2 = vec2(460.0, 268.0);

/// Frames land on the screen evenly even when the clock says otherwise. Moving by the usual gap instead
/// of the measured one takes the shiver out of motion; a real hitch or a new refresh rate still counts.
fn steady(beat: &mut f32, dt: f32) -> f32 {
    if (dt - *beat).abs() < *beat * 0.4 {
        *beat += (dt - *beat) * 0.08;
        return *beat;
    }
    // Drifts there within a dozen frames if this is the new normal.
    *beat += (dt.clamp(0.002, 0.034) - *beat) * 0.2;
    dt
}

fn body_of(cx: f32, size: Vec2) -> Rect {
    Rect::from_min_size(Pos2::new(cx - size.x / 2.0, 0.0), size)
}

/// The bay under the notch for the pet to hang in, which on a closed lip is wider than the notch is.
fn bay(shape: &[Pos2], at: Option<f32>, spread: f32, room: f32) -> Option<Rect> {
    let bottom = shape.iter().fold(0.0f32, |a, p| a.max(p.y));
    let room = spread + room;
    at.map(|x| Rect::from_min_max(Pos2::new((x - room).max(0.0), bottom - 3.0), Pos2::new((x + room).min(WINDOW.x), bottom + pet::DROP)))
}

/// The lyric line on the closed notch and the one it replaced.
#[derive(Default)]
struct Ticker {
    text: String,
    old: String,
    since: f64,
    /// Room given to the words.
    wide: f32,
    rows: usize,
}

impl Ticker {
    const TURN: f64 = 0.36;

    fn show(&mut self, text: Option<&str>, now: f64, measure: impl Fn(&str) -> (f32, usize)) {
        let text = text.unwrap_or_default();
        if text == self.text {
            return;
        }
        self.old = std::mem::replace(&mut self.text, text.into());
        self.since = now;
        let (need, rows) = measure(text);
        self.rows = rows;
        // The notch keeps its size for lines of about the same length instead of twitching at each one.
        if self.old.is_empty() || need > self.wide || need < self.wide - 90.0 {
            self.wide = need;
        }
    }
}

/// What a finished download says. A long name loses its middle, never the ending that tells what it is.
fn file_words(path: &std::path::Path, size: &str, more: usize) -> (String, String) {
    let name: Vec<char> = path.file_name().unwrap_or_default().to_string_lossy().chars().collect();
    let name: String = if name.len() > 40 { name[..26].iter().chain(['…'].iter()).chain(&name[name.len() - 12..]).collect() } else { name.iter().collect() };
    let title = if more > 0 { format!("Đã tải xong {} file, bấm để xem", more + 1) } else { "Đã tải xong, bấm để xem".into() };
    (title, format!("{name}, {size}"))
}

/// "1.7" for "1.7.0".
pub fn short(v: &str) -> &str {
    v.strip_suffix(".0").unwrap_or(v)
}

/// Wide enough for the words, within reason.
fn toast_size(ui: &Ui, t: &Toast) -> Vec2 {
    if let Toast::File { path, size, more } = t {
        let (title, detail) = file_words(path, size, *more);
        return toast_size(ui, &Toast::Info { title, detail });
    }
    match t {
        Toast::Info { title, detail } | Toast::Alarm { title, detail } if !detail.is_empty() => {
            let w = ui.fonts(|f| f.layout_no_wrap(title.clone(), strong(12.5), SHELL).size().x.max(f.layout_no_wrap(detail.clone(), plain(11.5), SHELL).size().x));
            vec2((w + 44.0).clamp(200.0, 380.0), 42.0)
        }
        Toast::Info { title, .. } | Toast::Alarm { title, .. } => vec2((ui.fonts(|f| f.layout_no_wrap(title.clone(), strong(13.5), SHELL).size().x) + 44.0).clamp(160.0, 380.0), 30.0),
        _ => vec2(236.0, 30.0),
    }
}

fn t_label(secs: f64) -> String {
    format!("Đã hẹn {} phút", (secs / 60.0).round())
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn raw_input_hook(&mut self, _: &Context, raw: &mut egui::RawInput) {
        self.ready(raw);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.end();
    }

    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.frame(ctx);
    }
}

impl App {
    /// The graphics card lost everything it was given.
    #[cfg(windows)]
    pub fn redo_pictures(&mut self) {
        self.art = None;
    }

    /// Waits for the moment to draw and sets the clock by it.
    pub fn ready(&mut self, raw: &mut egui::RawInput) {
        // Graphics cards allow huge textures and egui sizes its letter sheet by that; this is plenty.
        raw.max_texture_side = Some(2048);
        // While open or in motion, draw once per refresh and tell time by the screen. The closed notch's
        // bars look the same at about 80, which spares the battery on fast screens.
        let mut t = raw.time.unwrap_or(0.0);
        let way = self.probe.as_ref().and_then(|p| p.way(self.frame_at.1)).map(|w| probe::WAYS[w.0]);
        if let Some(p) = &mut self.probe {
            p.waiting(self.flowing);
            self.win.pacer.fixed = way.map(|w| w.beat);
            self.win.whole = way.is_some_and(|w| !w.cut);
        }
        if self.frame_at.0.elapsed() < Duration::from_millis(60) && self.demo.is_none() {
            let start = Instant::now();
            let rate = if self.plugged { 80.0 } else { 45.0 };
            let every = if self.quick { 1 } else { (self.hz / rate).round().max(1.0) as u32 };
            let shown = self.win.next_frame(every, self.frame_at.0, self.flowing);
            t += start.elapsed().as_secs_f64();
            if let Some((ago, period)) = shown {
                t -= ago;
                self.hz = 1.0 / period;
            }
        }
        t = t.max(self.frame_at.1 + 0.0005);
        raw.time = Some(t);
        self.frame_at = (Instant::now(), t);
        if let Some(p) = &mut self.probe {
            p.start(t);
        }
    }

    pub fn end(&mut self) {
        self.set_dirty = true;
        self.data_dirty = Some(0.0);
        self.flush();
        store::finish();
    }

    pub fn frame(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        self.tick(now);
        self.sync_art(ctx);
        let (full, quit, settings, hotkey) = {
            let mut l = self.hub.lock();
            (l.fullscreen, l.quit, std::mem::take(&mut l.open_settings), std::mem::take(&mut l.hotkey))
        };
        if quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.go_home(now);
        if settings {
            (self.open, self.pinned) = (true, true);
            self.go(Tab::Settings, now);
        }
        if hotkey {
            if self.open && self.pinned {
                (self.open, self.pinned) = (false, false);
            } else {
                self.face_tasks();
                (self.open, self.pinned) = (true, true);
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }

        let cx = WINDOW.x / 2.0;
        let real = self.win.cursor(ctx.pixels_per_point());
        let touched = self.win.touched();
        self.plugged = self.hub.lock().power.is_none_or(|p| p.plugged);
        let (hovering, dropped, dragging, pressed, dt) = ctx.input(|i| {
            let mouse = i.pointer.hover_pos().or(real.filter(|_| touched)).map(|p| real.unwrap_or(p));
            let body = Rect::from_min_size(Pos2::new(cx - self.size.x / 2.0, 0.0), self.size).expand(1.0);
            let files: Vec<PathBuf> = i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect();
            let on_pet = self.open && self.pet.out > 0.5 && !self.pet.flying() && mouse.is_some_and(|p| p.distance(self.pet.pos) < 26.0);
            (on_pet || mouse.is_some_and(|p| body.contains(p)), files, !i.raw.hovered_files.is_empty(), i.pointer.any_pressed(), i.stable_dt.min(0.05))
        });
        let dt = steady(&mut self.beat, dt);
        let is_key = |f: &PathBuf| f.extension().is_some_and(|x| x == "json") && f.file_name().is_some_and(|n| n.to_string_lossy().starts_with("client_secret"));
        if dragging || !dropped.is_empty() {
            self.open = true;
            // Files for signing in to Google are dropped on the settings page.
            if self.tab != Tab::Settings || dropped.iter().any(|f| !is_key(f)) {
                self.go(Tab::Shelf, now);
            }
        }
        for f in dropped {
            if is_key(&f) && self.tab == Tab::Settings {
                let small = std::fs::metadata(&f).is_ok_and(|m| m.len() < 65_536);
                if self.take_client(&small.then(|| std::fs::read_to_string(&f).ok()).flatten().unwrap_or_default()) {
                    self.set_dirty = true;
                }
                continue;
            }
            if !self.data.shelf.contains(&f) {
                self.data.shelf.push(f);
                self.touch(now);
            }
        }
        // Opening waits a beat so a cursor passing by doesn't set it off; closing forgives a slip.
        let typing = ctx.wants_keyboard_input() && ctx.input(|i| i.focused);
        let held = self.open && ctx.input(|i| i.pointer.any_down());
        let want = hovering || dragging || self.pinned || typing || held;
        if self.demo.is_none() {
            self.leave_first &= hovering;
            // A press on "downloaded" shows the file, so the notch must not open under the cursor.
            let file = match &self.toast {
                Some((Toast::File { path, .. }, _)) if !self.open => Some(path.clone()),
                _ => None,
            };
            if let Some(path) = file.as_ref().filter(|_| hovering && pressed) {
                platform::show_file(path);
                (self.toast, self.leave_first) = (None, true);
            } else if file.is_some() && !dragging || self.leave_first && hovering {
                self.edge_since = None;
            } else if self.open != want && (want == false || self.set.open_on_hover) {
                let since = *self.edge_since.get_or_insert(now);
                if now - since >= if want { 0.07 } else { 0.35 } {
                    if want && !dragging {
                        self.face_tasks();
                    }
                    self.open = want;
                    self.edge_since = None;
                }
                ctx.request_repaint_after(Duration::from_millis(16));
            } else {
                self.edge_since = None;
            }
            if hovering && pressed && !self.open && file.is_none() && !self.leave_first {
                self.face_tasks();
                self.open = true;
            }
        }
        if self.open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            (self.open, self.pinned) = (false, false);
            ctx.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) });
        }
        if let Some(p) = &mut self.probe {
            if self.warm >= 10 && now > 9.0 {
                p.begin(now);
            }
            ctx.request_repaint_after(Duration::from_millis(300));
            if let Some((way, t)) = p.way(now) {
                // Opens, changes tab, closes to a message, over and over.
                let step = t % 1.5;
                self.open = step < 1.0;
                let tab = if step < 0.5 { Tab::Home } else { Tab::Today };
                if self.open && tab != self.tab {
                    self.go(tab, now);
                }
                self.toast = Some((Toast::Info { title: "Đang đo độ mượt, đừng bấm gì".into(), detail: format!("Phần {} trên {}", way + 1, probe::WAYS.len()) }, now + 0.3));
                ctx.request_repaint();
            } else if self.toast.as_ref().is_some_and(|t| matches!(&t.0, Toast::Info { title, .. } if title.starts_with("Đang đo"))) {
                (self.open, self.toast) = (false, Some((Toast::Info { title: "Đo xong rồi, cảm ơn nhé".into(), detail: "Cứ dùng bình thường".into() }, now + 5.0)));
            }
        }
        let alarm = matches!(self.toast, Some((Toast::Alarm { .. }, _)));
        // Over a game or a film nothing shows, not even a reminder: it beeps, and waits until the end.
        // Only the hotkey still brings the notch up.
        let away = full && self.set.hide_on_fullscreen;
        if away && !self.away {
            (self.open, self.pinned, self.resting, self.warm) = (false, false, true, 0);
            if let Some((t @ (Toast::Alarm { .. } | Toast::File { .. }), _)) = self.toast.take() {
                self.hub.lock().toasts.push_front(t);
            }
        }
        self.away = away;
        let hidden = away && !self.open;
        // Asking Windows about every screen is slow enough to cost a frame, so not while moving.
        if self.placed.1 != hidden || self.set_dirty || (self.cut.is_none() && now - self.placed.0 > 0.5) {
            self.win.place(self.set.monitor, WINDOW, hidden);
            self.placed = (now, hidden);
        }

        let lyric = self.lyric_now();
        let room = self.verse_room();
        self.ticker.show(lyric.as_deref(), now, |t| {
            let g = ctx.fonts(|f| verse(f, t, SHELL, room));
            (g.size().x, g.rows.len())
        });
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ctx, |ui| {
            // Drawing each tab once, unseen, readies every letter so the first opening doesn't stutter.
            if self.warm < 10 && self.demo.is_none() {
                let keep = self.tab;
                self.tab = store::TABS.get(self.warm).copied().unwrap_or(Tab::Settings);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()).id_salt("warm").invisible());
                self.draw_open(&mut c, now);
                self.tab = keep;
                self.warm += 1;
                ctx.request_repaint();
            }
            let goal = if self.open { self.panel() } else { self.closed_size(ui, lyric.as_ref()) };
            // Opening swells a touch past its size and settles; closing goes straight home.
            let (w, damp) = if self.open { (20.0, 0.8) } else { (23.0, 1.0) };
            let steps = (dt / 0.002).ceil().max(1.0);
            for _ in 0..steps as u32 {
                let h = dt / steps;
                self.vel += ((goal - self.size) * w * w - self.vel * 2.0 * damp * w) * h;
                self.size += self.vel * h;
            }
            let mut moving = (goal - self.size).length() > 0.3 || self.vel.length() > 3.0;
            if !moving {
                (self.size, self.vel) = (goal, Vec2::ZERO);
            }
            if self.open && self.reveal == 0.0 {
                self.opened = now;
            }
            self.reveal = if self.open { self.reveal + dt / 0.26 } else { self.reveal - dt / 0.13 }.clamp(0.0, 1.0);
            moving |= self.reveal != if self.open { 1.0 } else { 0.0 };
            self.size = self.size.clamp(vec2(40.0, 5.0), WINDOW - vec2(2.0 * FLARE + 4.0, 4.0));
            let s = self.size;
            let round = |h: f32| egui::remap_clamp(h, 24.0..=140.0, 10.0..=22.0).min(h * 0.6);
            let flare = FLARE.min(s.y * 0.4);
            let hook = self.hook();
            self.pet_whims(ctx, now, alarm || hidden, body_of(cx, self.panel()));
            // Starting up touches a good deal that is never needed again. Handed back once, with the notch at rest;
            // the tabs are then gone through unseen, so that opening finds its own part still there.
            if self.tidy_at.is_some_and(|t| now >= t && !self.open && !moving && self.toast.is_none() && !self.pet.acting(now) && (!self.playing() || now > t + 120.0)) {
                (self.tidy_at, self.resting, self.warm) = (None, true, 0);
                ctx.request_repaint();
            }
            self.renew(now, hidden || full || moving || alarm);
            // An alarm brings the pet out even while the notch is closed, unless it is hidden for good.
            let show = match self.set.pet {
                PetWhen::Never => false,
                PetWhen::Open => self.open || alarm || self.pet.greeting(now) || self.pet.visiting(now),
                PetWhen::Always => true,
            } && !hidden && !full;
            self.pet.become_kind(self.set.pet_kind, now);
            let mut grab = None;
            if self.pet.out > 0.6 && !self.pet.flying() {
                let r = ui.interact(Rect::from_center_size(self.pet.pos, vec2(34.0, 34.0)), egui::Id::new("pet"), egui::Sense::click_and_drag());
                if r.clicked() {
                    self.pet.delight(now);
                }
                self.pet_held = r.dragged();
                grab = r.interact_pointer_pos().filter(|_| r.dragged());
                if r.hovered() {
                    self.pet_seen = now;
                    ctx.set_cursor_icon(if r.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                }
            }
            if self.open || self.playing() || self.pet.greeting(now) || self.pet.visiting(now) {
                self.pet_seen = now;
            }
            if show || self.pet.out > 0.0 {
                let (mood, mouse) = (self.mood(now), real.or(ctx.input(|i| i.pointer.hover_pos())));
                self.pet.step(dt, now, hook, show, mood, mouse, grab);
                // Drawn first, so it slides out from behind the notch. In flight it passes in front.
                if !self.pet.flying() {
                    self.pet.draw(ui.painter(), hook, now);
                }
            }
            let pet = (show || self.pet.out > 0.0).then_some(hook.x);
            // Recutting the window makes it judder. While moving, one hole big enough for
            // the whole motion stays put and the smooth edge is painted inside it.
            // Open, it has room for every tab. A pinned notch nobody points at lets go of the empty part.
            let roomy = self.open && (hovering || !self.pinned);
            if moving || roomy {
                let need = if self.open { TALLEST } else { s.max(goal) } + vec2(24.0, 14.0);
                let cut = self.cut.map_or(need, |c| c.max(need)).min(WINDOW - vec2(2.0 * FLARE, 0.0));
                if self.cut != Some(cut) || self.cut_pet != pet.map(|_| self.pet.kind) {
                    self.cut_pet = pet.map(|_| self.pet.kind);
                    let (line, half) = (outline(cx, cut.x, cut.y, FLARE, 11.0), (cut.x / 2.0 - 58.0).max(0.0) / 2.0);
                    self.win.shape(&line, bay(&line, pet.map(|_| cx + half), half, pet::room(self.pet.kind)), ctx.pixels_per_point());
                    self.cut = Some(cut);
                }
            } else {
                self.cut = None;
                let line = outline(cx, s.x + 2.0, s.y + 1.0, flare, round(s.y));
                self.win.shape(&line, bay(&line, pet, 0.0, pet::room(self.pet.kind)), ctx.pixels_per_point());
            }
            paint_notch(ui.painter(), cx, s.x, s.y, flare, round(s.y));
            let glow = ctx.animate_bool_with_time(egui::Id::new("glow"), self.art.is_some() && (if self.open { self.tab == Tab::Music } else { self.toast.is_none() && lyric.is_some() }), 0.3);
            if glow > 0.0 {
                paint_glow(ui.painter(), cx, s.x, s.y, round(s.y), self.accent().gamma_multiply(0.26 * glow));
            }
            let body = Rect::from_min_size(Pos2::new(cx - s.x / 2.0, 0.0), s);
            let clip = ui.clip_rect().intersect(body);
            let still = !moving && self.reveal == 0.0 && now - self.face.1 > 0.5;
            self.words_at = (still && !hidden && matches!(self.toast, Some((Toast::Info { .. } | Toast::Alarm { .. } | Toast::File { .. }, _)))).then_some(body);
            let shown = ease((self.reveal - 0.2) / 0.8);
            self.cover_at.set(None);
            if self.reveal > 0.2 {
                let p = self.panel();
                let full = Rect::from_min_size(Pos2::new(cx - p.x / 2.0, -8.0 * (1.0 - shown)), p);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink2(PAD)).id_salt("open"));
                c.set_clip_rect(clip);
                c.set_opacity(shown);
                self.draw_open(&mut c, now);
            }
            let rest = 1.0 - (self.reveal * 4.0).min(1.0);
            let kind = self.face_kind(lyric.is_some());
            if kind != self.face.0 {
                self.face = (kind, now);
            }
            if self.toast.is_some() || self.gone.as_ref().is_some_and(|g| now - g.1 > FADE) {
                self.gone = None;
            }
            if let (Some((t, at)), true) = (&self.gone, rest > 0.0) {
                // The last message fades where it stood while the notch closes in around it.
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt("gone"));
                c.set_clip_rect(clip);
                c.set_opacity(rest * (1.0 - ((now - at) / FADE) as f32));
                let full = toast_size(ui, t);
                self.draw_toast(&mut c, Rect::from_center_size(Pos2::new(cx, full.y / 2.0), full), t);
            }
            // Something new waits for the old to clear, then fades in as the notch takes its shape.
            let wait = if self.gone.is_some() { FADE * 0.6 } else { 0.0 };
            let rest = if self.demo.is_some() { rest } else { rest * ease(((now - self.face.1 - wait) / 0.2) as f32) };
            if rest > 0.0 {
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt("closed"));
                c.set_clip_rect(clip);
                c.set_opacity(rest);
                let row = Rect::from_min_size(body.min, vec2(s.x, s.y.min(goal.y).min(42.0)));
                self.draw_closed(&mut c, row, lyric.as_ref(), now);
            }
            if let (Some(to), Some(a)) = (self.cover_at.get().filter(|_| self.flying()), &self.art) {
                // One cover throughout: it grows out of the closed notch into its place, and back.
                let from = Rect::from_center_size(body.min + vec2(17.0, 12.5), Vec2::splat(16.0));
                let k = ease(self.reveal);
                let r = Rect::from_min_max(from.min.lerp(to.min, k), from.max.lerp(to.max, k));
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body).id_salt("fly"));
                c.set_clip_rect(clip);
                egui::Image::new(&a.1).corner_radius((r.width() * 0.09).max(4.0) as u8).paint_at(&c, r);
            }
            if self.pet.flying() {
                self.pet.draw(ui.painter(), hook, now);
            }
            // Pinned open with the mouse elsewhere, only the pet stirs.
            self.quick = self.open && (!self.pinned || touched) || moving || now - self.ticker.since < 0.4 || now - self.line_at < 0.5 || now - self.turn.0 < 0.45 || now - self.face.1 < 0.4 || self.toast.is_some() && !self.guiding || self.gone.is_some() || self.pet_held || self.pet.greeting(now) || self.pet.acting(now) || self.pet.flying()
                || ctx.input(|i| i.pointer.any_down() || i.pointer.is_moving() || i.smooth_scroll_delta != Vec2::ZERO);
            self.flowing = moving || now - self.turn.0 < 0.45 || now - self.face.1 < 0.4 || self.gone.is_some();
            if self.flowing {
                ctx.request_repaint();
            }
        });
        self.flowing |= self.schedule(ctx, now, hidden) == 0.0;
        if let Some(mut p) = self.probe.take() {
            p.cut(std::mem::take(&mut self.win.spent));
            p.pace = self.win.pacer.about();
            p.end(now, self.hz, || format!("{:?} open {} size {:.0}x{:.0} toast {} music {} pet {:.1} quick {}", self.tab, self.open, self.size.x, self.size.y, self.toast.is_some(), self.playing(), self.pet.out, self.quick));
            self.probe = Some(p);
        }
        self.run_demo(ctx, now);
    }
}

impl App {
    /// Sleeps until something on screen will actually look different.
    fn schedule(&self, ctx: &Context, now: f64, hidden: bool) -> f64 {
        let mut wait = 60.0 - Local::now().second() as f64 + 0.05;
        if self.timer.is_some_and(|t| t.running()) {
            wait = wait.min(if hidden { 1.0 } else { 0.25 });
        }
        if !self.open && !hidden && Local::now().second() < PULSE as u32 && self.late_face().is_some() {
            wait = 0.0;
        }
        if self.set.nag_every_min > 0 && !self.open {
            wait = wait.min((self.nag_at - now).max(1.0));
        }
        if let Some((_, until)) = &self.toast {
            wait = wait.min((until - now).max(0.02));
        }
        if self.data_dirty.is_some() || !hidden && self.hub.lock().toasts.len() > 0 {
            wait = wait.min(1.05);
        }
        let l = self.hub.lock();
        if l.media.as_ref().is_some_and(|m| m.playing) && !hidden && (self.open || self.set.music_in_notch) {
            // About 60 a second for the closed notch's bars. The open panel wakes for the next line, which then
            // asks for its own frames while it glides.
            let pos = l.sung();
            let next = l.lyrics.get(lrc::current(&l.lyrics, pos).map_or(0, |i| i + 1)).map_or(9.0, |n| (n.at - pos).max(0.0));
            wait = wait.min(if self.open { next.clamp(0.004, 0.1) } else { 0.0 });
        }
        if self.set.pet_visits && self.set.pet != PetWhen::Never && !self.open {
            wait = wait.min((self.visit_at - now).max(0.05));
        }
        if self.pet.out > 0.0 && !hidden {
            wait = wait.min(if !self.open && self.pet.resting() && now - self.pet_seen > 14.0 { 0.07 } else { 0.0 });
        }
        if let Some(t) = self.save_at {
            wait = wait.min((t - now).max(0.02));
        }
        if self.set.auto_update && !self.renewed && matches!(l.update, Update::Ready(_)) {
            wait = wait.min(3.0);
        }
        if let Some(t) = self.tidy_at {
            wait = wait.min((t - now).max(1.0));
        }
        if let Some(t) = self.greet_at {
            wait = wait.min((t - now).max(0.1));
        }
        if l.lyrics_loading && self.open {
            wait = wait.min(0.1);
        }
        ctx.request_repaint_after(Duration::from_secs_f64(wait));
        wait
    }
}

// ---------- made-up state, for screenshots ----------

struct Demo {
    dir: PathBuf,
    step: usize,
    at: Option<f64>,
    asked: bool,
}

const SHOTS: [(&str, Option<Tab>); 35] = [
    ("01-ranh", None), ("02-loi-nhac", None), ("03-am-luong", None), ("04-hen-gio", None),
    ("05-nha", Some(Tab::Home)), ("06-nhac", Some(Tab::Music)), ("07-hom-nay", Some(Tab::Today)), ("08-hen-gio", Some(Tab::Timer)),
    ("09-ke-file", Some(Tab::Shelf)), ("10-cai-dat", Some(Tab::Settings)), ("11-chao", None), ("12-nhac-khong-bao-gio", Some(Tab::Music)), ("13-them-lich", Some(Tab::Today)), ("14-an-loi", Some(Tab::Music)), ("15-viec-tre", None), ("16-viec-tre-khi-nghe-nhac", None), ("17-viec-tre-hom-nay", Some(Tab::Today)), ("18-noi-lich", Some(Tab::Settings)), ("19-da-noi", Some(Tab::Settings)), ("20-an-nhac", None), ("21-tai-xong", None),
    ("22-cai-tab", Some(Tab::Settings)), ("23-cai-dom", Some(Tab::Settings)), ("24-cai-nhac", Some(Tab::Settings)), ("25-cai-lich", Some(Tab::Settings)), ("26-cai-viec", Some(Tab::Settings)), ("27-cai-bao", Some(Tab::Settings)), ("28-nha-khong-nuoc", Some(Tab::Home)), ("29-cai-vom", Some(Tab::Settings)), ("30-cai-tab-khong-nuoc", Some(Tab::Settings)), ("31-noi-them-lich", Some(Tab::Settings)), ("32-da-noi-them-lich", Some(Tab::Settings)),
    ("33-meo", Some(Tab::Home)), ("34-chon-meo", Some(Tab::Settings)), ("35-meo-hen-gio", Some(Tab::Timer)),
];

impl Demo {
    fn fill(app: &mut App, dir: PathBuf) -> Self {
        let wall = Local::now().naive_local();
        let day = wall.date();
        for (t, h, done) in [("Nộp báo cáo tuần", Some(2), false), ("Gọi thợ sửa máy lạnh", Some(5), false), ("Mua cà phê", None, false), ("Trả sách thư viện", None, true)] {
            app.data.tasks.push(store::Task { title: t.into(), due: h.map(|h| wall + chrono::Duration::hours(h)), done, reminded: false });
        }
        app.data.water.insert(day, 5);
        app.data.focus.insert(day, 75);
        app.data.shelf = ["bao-cao-tuan.docx", "anh-san-pham.png", "hop-dong-ban-cuoi.pdf"].iter().map(|f| PathBuf::from("/tmp/demo").join(f)).collect();
        let mut l = app.hub.lock();
        let px = (0..128 * 128).flat_map(|i| {
            let (x, y) = ((i % 128) as f32, (i / 128) as f32);
            let ring = ((x - 88.0).powi(2) + (y - 48.0).powi(2)).sqrt() < 30.0;
            if ring { [240, 196, 92, 255] } else { [(150.0 - y * 0.7) as u8, (44.0 + y * 0.2) as u8, (46.0 + x * 0.3) as u8, 255] }
        }).collect::<Vec<u8>>();
        l.art = Some(std::sync::Arc::new(egui::ColorImage::from_rgba_unmultiplied([128, 128], &px)));
        l.media = Some(Media { title: "Tên bài hát mẫu hơi dài thôi".into(), artist: "Nghệ sĩ mẫu".into(), album: String::new(), app: "Demo".into(), playing: true, dur: 214.0, can_seek: true });
        (l.pos, l.pos_at) = (62.0, Some(std::time::Instant::now()));
        l.lyrics = (0..30).map(|i| lrc::Line { at: i as f64 * 12.0, text: if i % 3 == 0 { format!("Dòng lời mẫu số {} viết dài hẳn ra để xem câu dài có hiện đủ chữ hay không", i + 1) } else { format!("Dòng lời mẫu số {}", i + 1) } }).collect();
        (l.volume, l.output, l.headset) = (0.62, "Tai nghe mẫu".into(), Some(80));
        let ev = |d: i64, h: u32, m: u32, len: i64, title: &str, all_day: bool| {
            let start = (day + chrono::Duration::days(d)).and_hms_opt(h, m, 0).unwrap();
            crate::core::ics::Event { title: title.into(), place: String::new(), start, end: start + chrono::Duration::minutes(len), all_day, link: String::new() }
        };
        l.events = std::sync::Arc::new(vec![ev(-6, 9, 0, 60, "Giao ban", false), ev(0, 0, 0, 1440, "Sinh nhật Mai", true), ev(0, 19, 30, 60, "Học tiếng Nhật", false), ev(1, 9, 0, 60, "Giao ban", false), ev(2, 14, 0, 60, "Khám răng", false)]);
        l.power = Some(Power { percent: 78, plugged: true });
        l.mic = vec!["Zoom".into()];
        let d = |n: &str, c, a, b, r| (n.to_string(), c, a, b, r);
        l.weather = Some(crate::net::Weather { place: "Đà Nẵng".into(), temp: 24.0, feels: 26.0, humidity: 81.0, code: 2, days: vec![d("T3", 2, 21.0, 26.0, 20.0), d("T4", 61, 20.0, 24.0, 70.0), d("T5", 80, 20.0, 23.0, 65.0), d("T6", 3, 20.0, 25.0, 30.0), d("T7", 0, 21.0, 28.0, 5.0)] });
        drop(l);
        Demo { dir, step: 0, at: None, asked: false }
    }
}

impl App {
    fn run_demo(&mut self, ctx: &Context, now: f64) {
        let Some(mut d) = self.demo.take() else { return };
        ctx.request_repaint();
        let shot = ctx.input(|i| i.events.iter().find_map(|e| if let Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(img) = shot {
            let [w, h] = img.size;
            // Stands in for the desktop behind the notch.
            let out: Vec<u8> = img.pixels.iter().enumerate().flat_map(|(i, p)| {
                let y = (i / w) as f32 / h as f32;
                let bg = [96.0 + 40.0 * y, 122.0 + 30.0 * y, 128.0 + 10.0 * y];
                let a = 1.0 - p.a() as f32 / 255.0;
                [p.r() as f32 + bg[0] * a, p.g() as f32 + bg[1] * a, p.b() as f32 + bg[2] * a].map(|c| c.min(255.0) as u8)
            }).collect();
            let _ = std::fs::create_dir_all(&d.dir);
            if let Err(e) = image::save_buffer(d.dir.join(format!("{}.png", SHOTS[d.step].0)), &out, w as u32, h as u32, image::ColorType::Rgb8) {
                eprintln!("{e}");
            }
            d.step += 1;
            (d.at, d.asked) = (None, false);
        }
        if d.step >= SHOTS.len() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            self.demo = Some(d);
            return;
        }
        if d.at.is_none() {
            d.at = Some(now);
            let (_, tab) = SHOTS[d.step];
            self.open = tab.is_some();
            if let Some(t) = tab {
                self.go(t, now);
            }
            self.set.lyrics_in_notch = d.step == 1;
            if let Some(m) = &mut self.hub.lock().media {
                m.playing = d.step != 0;
            }
            self.hub.lock().mic = vec![];
            if d.step == 10 {
                self.hub.lock().media = None;
                self.greet(now - 2.4);
            }
            self.set.pet = if d.step < 4 { PetWhen::Never } else { PetWhen::Always };
            self.toast = (d.step == 2).then_some((Toast::Volume { level: 0.62, muted: false }, now + 99.0));
            if d.step == 20 {
                self.toast = Some((Toast::File { path: "/tmp/Tài liệu ôn thi cuối kỳ môn Kinh tế vi mô bản đầy đủ (1).pdf".into(), size: "24 MB".into(), more: 2 }, now + 99.0));
            }
            self.timer = matches!(d.step, 3 | 7 | 32).then(|| Timer::start(Mode::Focus, 1500.0, now - 517.0));
        }
        if d.step == 11 {
            let mut l = self.hub.lock();
            l.media = Some(Media { title: "Tên bài hát mẫu".into(), artist: "Nghệ sĩ mẫu".into(), album: String::new(), app: "Demo".into(), playing: true, dur: 0.0, can_seek: false });
            l.counted = true;
            l.versions = vec![l.lyrics.clone(); 3];
        }
        if d.step == 14 && !self.data.tasks.iter().any(|t| t.title == "Gửi ảnh cho khách") {
            let wall = Local::now().naive_local();
            self.data.tasks.push(store::Task { title: "Gửi ảnh cho khách".into(), due: Some(wall - chrono::Duration::minutes(20)), done: false, reminded: true });
            self.set.pet = PetWhen::Open;
        }
        self.hub.lock().power = Some(if d.step == 27 { Power { percent: 45, plugged: false } } else { Power { percent: 78, plugged: true } });
        self.set.pet_kind = if d.step >= 32 { store::PetKind::Cat } else { store::PetKind::Dom };
        self.section.0 = match d.step {
            17 | 18 | 30 | 31 => Section::Calendar,
            21..=26 => Section::ALL[d.step - 20],
            28 => Section::About,
            29 => Section::Tabs,
            33 => Section::Pet,
            _ => Section::General,
        };
        if d.step == 24 {
            self.set.calendars.clear();
            self.more_google = true;
        }
        (self.set.water, self.set.water_every_min) = (d.step != 27 && d.step != 29, if d.step == 21 { 60 } else { 0 });
        self.hub.lock().link_wait = d.step == 17;
        if d.step == 30 || d.step == 31 {
            self.set.calendars = vec!["0".into()];
            self.more_google = false;
            let mut l = self.hub.lock();
            (l.bridge_wait, l.bridge) = (d.step == 30, (d.step == 31).then(|| std::sync::Arc::new(Bridge { url: String::new(), key: String::new() })));
        }
        self.set.music_in_notch = d.step != 19;
        if d.step == 19 {
            self.data.tasks.clear();
        }
        if d.step == 18 {
            self.set.calendars = vec!["0".into()];
        }
        if d.step >= 14 {
            self.task_in.clear();
            let mut l = self.hub.lock();
            l.google = None;
            if let Some(m) = &mut l.media {
                m.playing = d.step == 15 || d.step == 19;
            }
        }
        if d.step == 12 || d.step == 13 {
            let mut l = self.hub.lock();
            l.google.get_or_insert_with(|| std::sync::Arc::new(Account::new(Default::default(), String::new(), String::new(), String::new())));
            self.task_in = "mai 9h-10h30 họp nhóm".into();
            self.set.show_lyrics = d.step == 12;
        }
        if !d.asked && now - d.at.unwrap() > 0.8 {
            d.asked = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        self.demo = Some(d);
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_ticker_keeps_its_size() {
        let mut t = Ticker::default();
        let say = |t: &mut Ticker, s: &str, now| t.show(Some(s), now, |s| (s.len() as f32 * 10.0, 1));
        say(&mut t, "0123456789", 1.0);
        assert_eq!((t.wide, t.since), (100.0, 1.0));
        say(&mut t, "0123456789", 2.0);
        assert_eq!(t.since, 1.0, "the same line stays put");
        say(&mut t, "01234", 3.0);
        assert_eq!((t.wide, t.old.as_str()), (100.0, "0123456789"));
        say(&mut t, "012345678901234567890123456789", 4.0);
        assert_eq!(t.wide, 300.0);
        say(&mut t, "0", 5.0);
        assert_eq!(t.wide, 10.0);
        t.show(None, 6.0, |_| (0.0, 1));
        assert!(t.text.is_empty());
    }
    #[test]
    fn frames_are_evened_out() {
        for fps in [60.0f32, 144.0] {
            let (mut beat, mut real, mut used, mut worst) = (1.0 / 60.0, 0.0, 0.0, 0.0f32);
            for i in 0..600 {
                let dt = (1.0 + 0.25 * (i as f32 * 2.4).sin()) / fps;
                let got = steady(&mut beat, dt);
                if i > 60 {
                    (real, used, worst) = (real + dt, used + got, worst.max((got * fps - 1.0).abs()));
                }
            }
            assert!(worst < 0.04, "{fps}: {worst}");
            assert!((used / real - 1.0).abs() < 0.01, "time neither gained nor lost");
        }
        assert_eq!(steady(&mut 0.0166, 0.05), 0.05, "a real hitch is not hidden");
    }
}
