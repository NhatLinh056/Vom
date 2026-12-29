pub mod style;
mod tabs;

use crate::{core::{lrc, timer::{Mode, Timer}}, live::{Hub, Media, Power, Toast}, platform, store::{self, Data, Settings}};
use chrono::{Local, Timelike};
use egui::{vec2, Align2, Color32, Context, Event, Key, Pos2, Rect, TextureHandle, Ui, Vec2};
use std::{path::PathBuf, time::Duration};
use style::*;

/// The window never changes size; the visible notch is a shape cut out of it.
pub const WINDOW: Vec2 = vec2(740.0, 340.0);
const OPEN: Vec2 = vec2(700.0, 322.0);
const FLARE: f32 = 9.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Home,
    Music,
    Today,
    Timer,
    Shelf,
    Clips,
    Ask,
    System,
    Notes,
    Settings,
}

const TABS: [(Tab, &str); 9] = [
    (Tab::Home, "Nhà"),
    (Tab::Music, "Nhạc"),
    (Tab::Today, "Hôm nay"),
    (Tab::Timer, "Hẹn giờ"),
    (Tab::Shelf, "Kệ file"),
    (Tab::Clips, "Clipboard"),
    (Tab::Ask, "Hỏi"),
    (Tab::System, "Máy"),
    (Tab::Notes, "Ghi chú"),
];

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
    ask_in: String,
    clip_find: String,
    key_in: String,
    month: i32,
    focus_input: bool,
    seek: Option<f32>,
    demo: Option<Demo>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, demo: Option<PathBuf>) -> Self {
        install(&cc.egui_ctx, false);
        theme(&cc.egui_ctx);
        let (hub, rx) = Hub::new(cc.egui_ctx.clone());
        let win = platform::Window::new(cc, &hub);
        let mut app = Self {
            win,
            set: if demo.is_some() { Settings::default() } else { store::load("settings.json") },
            data: if demo.is_some() { Data::default() } else { store::load("data.json") },
            hub,
            tab: Tab::Home,
            open: false,
            pinned: false,
            size: vec2(180.0, 30.0),
            vel: Vec2::ZERO,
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
            ask_in: String::new(),
            clip_find: String::new(),
            key_in: String::new(),
            month: 0,
            focus_input: false,
            seek: None,
            demo: None,
        };
        app.push_prefs();
        match demo {
            Some(dir) => app.demo = Some(Demo::fill(&mut app, dir)),
            None => app.hub.start(rx),
        }
        app
    }

    fn push_prefs(&self) {
        let mut l = self.hub.lock();
        (l.watch_clipboard, l.want_lyrics) = (self.set.clipboard, self.set.lyrics);
    }

    pub fn touch(&mut self, now: f64) {
        self.data_dirty.get_or_insert(now);
    }

    fn flush(&mut self) {
        if self.demo.is_some() {
            return;
        }
        let a = self.data_dirty.take().map_or(Ok(()), |_| store::save("data.json", &self.data));
        let b = if std::mem::take(&mut self.set_dirty) { store::save("settings.json", &self.set) } else { Ok(()) };
        let bad = a.is_err() || b.is_err();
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
        let mut rang = false;
        for t in self.data.tasks.iter_mut().filter(|t| !t.done && !t.reminded && t.due.is_some_and(|d| d <= wall)) {
            t.reminded = true;
            rang = true;
            self.hub.lock().toast(Toast::Alarm { title: t.title.clone(), detail: "Đến giờ rồi".into() });
        }
        if rang {
            platform::beep();
            self.touch(now);
        }
        let every = self.set.water_every_min as f64 * 60.0;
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
        if self.set_dirty || self.data_dirty.is_some_and(|t| now - t > 1.0) {
            self.flush();
        }
        if self.toast.as_ref().is_some_and(|t| now >= t.1) {
            self.toast = None;
        }
        let mut l = self.hub.lock();
        let live = self.toast.as_ref().is_some_and(|t| matches!(t.0, Toast::Volume { .. } | Toast::Brightness(_)));
        let newer = matches!(l.toasts.front(), Some(Toast::Volume { .. } | Toast::Brightness(_)));
        if self.toast.is_none() || (live && newer) {
            while let Some(t) = l.toasts.pop_front() {
                let alarm = matches!(t, Toast::Alarm { .. });
                if alarm || self.set.popups {
                    self.toast = Some((t, now + if alarm { 7.0 } else { 2.2 }));
                    break;
                }
            }
        }
    }

    fn sync_art(&mut self, ctx: &Context) {
        let l = self.hub.lock();
        match &l.art {
            Some(img) if self.art.as_ref().is_none_or(|a| a.0 != l.song) => {
                let tex = ctx.load_texture("cover", (**img).clone(), egui::TextureOptions::LINEAR);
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

    /// Size and contents of the notch when it is closed.
    fn closed_size(&self, ui: &Ui, lyric: Option<&str>) -> Vec2 {
        if self.toast.is_some() {
            return vec2(330.0, 46.0);
        }
        let l = self.hub.lock();
        let busy = self.timer.is_some() || l.media.as_ref().is_some_and(|m| m.playing);
        let base = if busy { vec2(230.0, 30.0) } else { vec2(150.0, 28.0) };
        match lyric {
            Some(t) if !t.is_empty() => {
                let w = ui.fonts(|f| f.layout_no_wrap(t.into(), plain(13.0), SHELL).size().x);
                vec2((w + 40.0).clamp(base.x, 520.0), 54.0)
            }
            _ => base,
        }
    }

    fn lyric_now(&self) -> Option<String> {
        let l = self.hub.lock();
        if !self.set.lyrics_in_notch || !l.media.as_ref().is_some_and(|m| m.playing) {
            return None;
        }
        lrc::current(&l.lyrics, l.position()).map(|i| l.lyrics[i].text.clone())
    }

    fn draw_closed(&self, ui: &mut Ui, r: Rect, lyric: Option<&str>, now: f64) {
        let p = ui.painter().clone();
        if let Some((t, _)) = &self.toast {
            let inner = r.shrink2(vec2(18.0, 0.0));
            match t {
                Toast::Volume { level, muted } => {
                    icon(&p, Pos2::new(inner.left() + 8.0, r.center().y), 9.0, if *muted { Icon::Mute } else { Icon::Speaker }, SHELL);
                    bar(ui, Rect::from_min_max(Pos2::new(inner.left() + 30.0, r.center().y - 3.0), Pos2::new(inner.right() - 44.0, r.center().y + 3.0)), if *muted { 0.0 } else { *level }, GOLD);
                    line(ui, inner.right_center(), Align2::RIGHT_CENTER, &if *muted { "Tắt".into() } else { format!("{:.0}%", level * 100.0) }, strong(13.0), SHELL, 44.0);
                }
                Toast::Brightness(b) => {
                    let used = line(ui, inner.left_center(), Align2::LEFT_CENTER, "Độ sáng", plain(13.0), DIM, 80.0);
                    bar(ui, Rect::from_min_max(Pos2::new(inner.left() + used + 12.0, r.center().y - 3.0), Pos2::new(inner.right() - 44.0, r.center().y + 3.0)), *b, GOLD);
                    line(ui, inner.right_center(), Align2::RIGHT_CENTER, &format!("{:.0}%", b * 100.0), strong(13.0), SHELL, 44.0);
                }
                Toast::Info { title, detail } | Toast::Alarm { title, detail } => {
                    let alarm = matches!(t, Toast::Alarm { .. });
                    let c = if alarm { RED } else { GOLD };
                    if detail.is_empty() {
                        line(ui, inner.center(), Align2::CENTER_CENTER, title, strong(13.5), c, inner.width());
                    } else {
                        line(ui, Pos2::new(r.center().x, r.top() + 15.0), Align2::CENTER_CENTER, title, strong(13.5), c, inner.width());
                        line(ui, Pos2::new(r.center().x, r.top() + 32.0), Align2::CENTER_CENTER, detail, plain(12.0), SHELL, inner.width());
                    }
                }
            }
            return;
        }
        let l = self.hub.lock();
        let mid = r.top() + 14.5;
        let (left, right) = (r.left() + 14.0, r.right() - 14.0);
        let playing = l.media.as_ref().is_some_and(|m| m.playing);
        let clock = Local::now().format("%H:%M").to_string();
        if let Some(t) = &self.timer {
            let c = if t.mode == Mode::Break { GREEN } else { GOLD };
            bar(ui, Rect::from_min_size(Pos2::new(left, mid - 2.0), vec2(56.0, 4.0)), t.progress(now), c);
            line(ui, Pos2::new(right, mid), Align2::RIGHT_CENTER, &t.face(now), strong(13.0), if t.running() { SHELL } else { DIM }, 80.0);
        } else if playing {
            let cover = Rect::from_center_size(Pos2::new(left + 9.0, mid), Vec2::splat(18.0));
            match &self.art {
                Some(a) => egui::Image::new(&a.1).corner_radius(4).paint_at(ui, cover),
                None => { p.rect_filled(cover, 4, RAISED); }
            }
            line(ui, Pos2::new(r.center().x, mid), Align2::CENTER_CENTER, &clock, strong(13.0), SHELL, 80.0);
            for i in 0..4 {
                let k = now as f32 * 5.0 + i as f32 * 1.7;
                let h = 4.0 + 5.0 * (k.sin() * (k * 0.63).cos()).abs() * 1.6;
                p.rect_filled(Rect::from_center_size(Pos2::new(right - 14.0 + i as f32 * 4.6, mid), vec2(2.6, h)), 1, self.accent());
            }
        } else {
            line(ui, Pos2::new(r.center().x, mid), Align2::CENTER_CENTER, &clock, strong(13.0), SHELL, 80.0);
            if let Some(b) = l.power.filter(|b| b.percent <= 20 && !b.plugged) {
                line(ui, Pos2::new(right, mid), Align2::RIGHT_CENTER, &format!("{}%", b.percent), plain(11.5), RED, 40.0);
            }
        }
        if self.set.privacy_dots {
            // Beside the clock when the left end is taken by the cover or the timer.
            let mut x = if playing || self.timer.is_some() { r.center().x - 36.0 } else { left + 2.0 };
            for (on, c) in [(!l.mic.is_empty(), GOLD), (!l.cam.is_empty(), GREEN)] {
                if on {
                    p.circle_filled(Pos2::new(x, mid), 3.2, c);
                    x += 10.0;
                }
            }
        }
        if let Some(t) = lyric.filter(|t| !t.is_empty()) {
            line(ui, Pos2::new(r.center().x, r.top() + 38.0), Align2::CENTER_CENTER, t, plain(13.0), self.accent(), r.width() - 32.0);
        }
    }

    fn draw_open(&mut self, ui: &mut Ui, now: f64, frame: &eframe::Frame) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            for (t, name) in TABS {
                let on = self.tab == t;
                let g = ui.fonts(|f| f.layout_no_wrap(name.into(), if on { strong(13.0) } else { plain(13.0) }, SHELL));
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 15.0, 24.0), egui::Sense::click());
                let c = if on { GOLD } else if resp.hovered() || resp.has_focus() { SHELL } else { DIM };
                line(ui, r.center(), Align2::CENTER_CENTER, name, if on { strong(13.0) } else { plain(13.0) }, c, r.width());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, name));
                if resp.clicked() {
                    self.tab = t;
                    self.focus_input = t == Tab::Ask;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, Icon::Gear, 24.0, "Cài đặt", self.tab == Tab::Settings).clicked() {
                    self.tab = Tab::Settings;
                }
                if icon_button(ui, Icon::Pin, 24.0, if self.pinned { "Bỏ ghim" } else { "Ghim, không tự đóng" }, self.pinned).clicked() {
                    self.pinned = !self.pinned;
                }
                let l = self.hub.lock();
                if let Some(b) = l.power {
                    let c = if b.plugged { GREEN } else if b.percent <= 20 { RED } else { DIM };
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(format!("{}%", b.percent)).font(plain(12.0)).color(c));
                }
            });
        });
        ui.add_space(8.0);
        self.draw_tab(ui, now, frame);
    }
}

fn t_label(secs: f64) -> String {
    format!("Đã hẹn {} phút", (secs / 60.0).round())
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.set_dirty = true;
        self.data_dirty = Some(0.0);
        self.flush();
    }

    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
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
        if settings {
            (self.open, self.pinned, self.tab) = (true, true, Tab::Settings);
        }
        if hotkey {
            if self.open && self.pinned {
                (self.open, self.pinned) = (false, false);
            } else {
                (self.open, self.pinned, self.tab, self.focus_input) = (true, true, Tab::Ask, true);
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }

        let cx = WINDOW.x / 2.0;
        let (hovering, dropped, dragging, pressed, dt) = ctx.input(|i| {
            let body = Rect::from_min_size(Pos2::new(cx - self.size.x / 2.0, 0.0), self.size).expand(1.0);
            let files: Vec<PathBuf> = i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect();
            (i.pointer.hover_pos().is_some_and(|p| body.contains(p)), files, !i.raw.hovered_files.is_empty(), i.pointer.any_pressed(), i.stable_dt.min(0.05))
        });
        if dragging || !dropped.is_empty() {
            (self.open, self.tab) = (true, Tab::Shelf);
        }
        for f in dropped {
            if !self.data.shelf.contains(&f) {
                self.data.shelf.push(f);
                self.touch(now);
            }
        }
        // Opening waits a beat so a cursor passing by doesn't set it off; closing forgives a slip.
        let typing = ctx.wants_keyboard_input() && ctx.input(|i| i.focused);
        let held = ctx.input(|i| i.pointer.any_down());
        let want = hovering || dragging || self.pinned || typing || held;
        if self.demo.is_none() {
            if self.open != want && (want == false || self.set.open_on_hover) {
                let since = *self.edge_since.get_or_insert(now);
                if now - since >= if want { 0.12 } else { 0.45 } {
                    self.open = want;
                    self.edge_since = None;
                }
                ctx.request_repaint_after(Duration::from_millis(60));
            } else {
                self.edge_since = None;
            }
            if hovering && pressed && !self.open {
                self.open = true;
            }
        }
        if self.open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            (self.open, self.pinned) = (false, false);
            ctx.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) });
        }
        let alarm = matches!(self.toast, Some((Toast::Alarm { .. }, _)));
        let hidden = full && self.set.hide_on_fullscreen && !self.open && !alarm;
        self.win.place(self.set.monitor, WINDOW, hidden);
        self.hub.lock().want_stats = self.open && self.tab == Tab::System;

        let lyric = self.lyric_now();
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ctx, |ui| {
            let goal = if self.open { OPEN } else { self.closed_size(ui, lyric.as_deref()) };
            let steps = (dt / 0.004).ceil().max(1.0);
            for _ in 0..steps as u32 {
                let (h, w) = (dt / steps, 24.0);
                self.vel += ((goal - self.size) * w * w - self.vel * 1.75 * w) * h;
                self.size += self.vel * h;
            }
            let moving = (goal - self.size).length() > 0.4 || self.vel.length() > 4.0;
            if !moving {
                (self.size, self.vel) = (goal, Vec2::ZERO);
            }
            self.size = self.size.clamp(vec2(60.0, 20.0), WINDOW - vec2(2.0 * FLARE + 2.0, 4.0));
            let s = self.size;
            let radius = egui::remap_clamp(s.y, 30.0..=OPEN.y, 13.0..=26.0);
            // One pixel of slack keeps the smooth painted edge inside the cut.
            self.win.shape(&outline(cx, s.x + 2.0, s.y + 1.0, FLARE, radius), ctx.pixels_per_point());
            paint_notch(ui.painter(), cx, s.x, s.y, FLARE, radius);
            let body = Rect::from_min_size(Pos2::new(cx - s.x / 2.0, 0.0), s);
            let clip = ui.clip_rect().intersect(body);
            if self.open {
                let full = Rect::from_min_size(Pos2::new(cx - OPEN.x / 2.0, 0.0), OPEN);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(full.shrink2(vec2(20.0, 12.0))));
                c.set_clip_rect(clip);
                c.set_opacity(egui::remap_clamp(s.y, OPEN.y * 0.55..=OPEN.y * 0.95, 0.0..=1.0));
                self.draw_open(&mut c, now, frame);
            } else {
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(body));
                c.set_clip_rect(clip);
                c.set_opacity(egui::remap_clamp((s - goal).length(), 0.0..=60.0, 1.0..=0.0));
                self.draw_closed(&mut c, body, lyric.as_deref(), now);
            }
            if moving {
                ctx.request_repaint();
            }
        });
        self.schedule(ctx, now, hidden);
        self.run_demo(ctx, now);
    }
}

impl App {
    /// Sleeps until something on screen will actually look different.
    fn schedule(&self, ctx: &Context, now: f64, hidden: bool) {
        let mut wait = 60.0 - Local::now().second() as f64 + 0.05;
        if self.timer.is_some_and(|t| t.running()) {
            wait = wait.min(if hidden { 1.0 } else { 0.25 });
        }
        if let Some((_, until)) = &self.toast {
            wait = wait.min((until - now).max(0.02));
        }
        if self.data_dirty.is_some() || self.hub.lock().toasts.len() > 0 {
            wait = wait.min(1.05);
        }
        let l = self.hub.lock();
        if l.media.as_ref().is_some_and(|m| m.playing) && !hidden {
            wait = wait.min(0.12);
        }
        if l.asking || l.lyrics_loading && self.open {
            wait = wait.min(0.1);
        }
        ctx.request_repaint_after(Duration::from_secs_f64(wait));
    }
}

// ---------- made-up state, for screenshots ----------

struct Demo {
    dir: PathBuf,
    step: usize,
    at: Option<f64>,
    asked: bool,
}

const SHOTS: [(&str, Option<Tab>); 14] = [
    ("01-dong", None), ("02-loi-nhac", None), ("03-am-luong", None), ("04-hen-gio", None),
    ("05-nha", Some(Tab::Home)), ("06-nhac", Some(Tab::Music)), ("07-hom-nay", Some(Tab::Today)), ("08-hen-gio", Some(Tab::Timer)),
    ("09-ke-file", Some(Tab::Shelf)), ("10-clipboard", Some(Tab::Clips)), ("11-hoi", Some(Tab::Ask)), ("12-may", Some(Tab::System)),
    ("13-ghi-chu", Some(Tab::Notes)), ("14-cai-dat", Some(Tab::Settings)),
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
        app.data.notes = "Ý tưởng cho cuối tuần:\n- dọn lại góc làm việc\n- thử quán bún mới đầu ngõ".into();
        app.data.shelf = ["bao-cao-tuan.docx", "anh-san-pham.png", "hop-dong-ban-cuoi.pdf"].iter().map(|f| PathBuf::from("/tmp/demo").join(f)).collect();
        app.data.pinned_clips = vec!["Số 12 ngõ 34, đường Hoa Sữa".into()];
        app.ask_in = "1250000 * 3 + 8%".into();
        let mut l = app.hub.lock();
        let px = (0..128 * 128).flat_map(|i| {
            let (x, y) = ((i % 128) as f32, (i / 128) as f32);
            let ring = ((x - 88.0).powi(2) + (y - 48.0).powi(2)).sqrt() < 30.0;
            if ring { [240, 196, 92, 255] } else { [(150.0 - y * 0.7) as u8, (44.0 + y * 0.2) as u8, (46.0 + x * 0.3) as u8, 255] }
        }).collect::<Vec<u8>>();
        l.art = Some(std::sync::Arc::new(egui::ColorImage::from_rgba_unmultiplied([128, 128], &px)));
        l.media = Some(Media { title: "Tên bài hát mẫu".into(), artist: "Nghệ sĩ mẫu".into(), app: "Demo".into(), playing: true, dur: 214.0 });
        (l.pos, l.pos_at) = (62.0, Some(std::time::Instant::now()));
        l.lyrics = (0..30).map(|i| lrc::Line { at: i as f64 * 12.0, text: format!("Dòng lời mẫu số {}", i + 1) }).collect();
        (l.volume, l.output) = (0.62, "Loa máy tính".into());
        l.power = Some(Power { percent: 78, plugged: true });
        l.mic = vec!["Zoom".into()];
        let hist = (0..60).map(|i| 22.0 + 14.0 * (i as f32 * 0.35).sin() + 9.0 * (i as f32 * 0.9).cos()).collect();
        l.stats = crate::live::Stats { cpu: 27.0, cpu_hist: hist, ram_used: 9_400 << 20, ram_total: 16 << 30, down: 3_400_000, up: 210_000, disk_free: 182 << 30, disk_total: 476 << 30,
            top: [("chrome", 9.4, 2100u64), ("Code", 6.1, 1240), ("Zoom", 4.8, 610), ("explorer", 1.2, 190), ("vom", 0.2, 70)].iter().map(|x| (x.0.to_string(), x.1, x.2 << 20)).collect() };
        for c in ["Cuộc họp dời sang 15:30 nhé", "https://example.com/tai-lieu", "SELECT * FROM don_hang WHERE ngay = '2026-12-29'"] {
            l.add_clip(c.into());
        }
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
            self.tab = tab.unwrap_or(self.tab);
            self.set.lyrics_in_notch = d.step == 1;
            self.toast = (d.step == 2).then_some((Toast::Volume { level: 0.62, muted: false }, now + 99.0));
            self.timer = (d.step == 3 || d.step == 7).then(|| Timer::start(Mode::Focus, 1500.0, now - 517.0));
        }
        if !d.asked && now - d.at.unwrap() > 0.8 {
            d.asked = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        self.demo = Some(d);
    }
}

