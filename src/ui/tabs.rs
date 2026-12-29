use super::{style::*, App, Tab};
use crate::{core::{calc, lrc, lunar, task_text, timer::{Mode, Timer}}, live::{MediaCmd, Toast}, net, platform, store::{self, Task}};
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, Key, Layout, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2};
use std::path::PathBuf;

fn fields(ui: &mut Ui, widths: &[f32], gap: f32, mut f: impl FnMut(usize, &mut Ui)) {
    let area = ui.available_rect_before_wrap();
    let mut x = area.left();
    for (i, w) in widths.iter().enumerate() {
        let r = Rect::from_min_max(pos2(x, area.top()), pos2((x + w).min(area.right()), area.bottom()));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt(("col", i)).layout(Layout::top_down(Align::Min)));
        f(i, &mut c);
        x += w + gap;
    }
}

fn note(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).font(plain(12.5)).color(DIM));
}

fn head(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).font(strong(13.0)).color(SHELL));
}

fn input(ui: &mut Ui, text: &mut String, hint: &str, w: f32) -> egui::Response {
    ui.add(TextEdit::singleline(text).hint_text(RichText::new(hint).color(DIM)).desired_width(w).margin(vec2(9.0, 5.0)))
}

fn entered(ui: &Ui, r: &egui::Response) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

fn bytes(n: u64) -> String {
    const G: f64 = (1u64 << 30) as f64;
    let n = n as f64;
    let (v, u) = if n >= G { (n / G, "GB") } else if n >= G / 1024.0 { (n * 1024.0 / G, "MB") } else { (n / 1024.0, "KB") };
    format!("{v:.1} {u}").replace('.', ",")
}

fn mmss(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

impl App {
    pub(super) fn draw_tab(&mut self, ui: &mut Ui, now: f64, frame: &eframe::Frame) {
        match self.tab {
            Tab::Home => self.home(ui, now),
            Tab::Music => self.music(ui),
            Tab::Today => self.today(ui, now),
            Tab::Timer => self.timer_tab(ui, now),
            Tab::Shelf => self.shelf(ui, now, frame),
            Tab::Clips => self.clips(ui, now),
            Tab::Ask => self.ask(ui),
            Tab::System => self.system(ui),
            Tab::Notes => self.notes(ui, now),
            Tab::Settings => self.settings(ui, now),
        }
    }

    fn cover(&self, ui: &mut Ui, size: f32) {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        match &self.art {
            Some(a) => egui::Image::new(&a.1).corner_radius((size * 0.09) as u8).paint_at(ui, r),
            None => {
                ui.painter().rect_filled(r, CornerRadius::same((size * 0.09) as u8), PANEL);
                icon(ui.painter(), r.center(), size * 0.13, Icon::Play, DIM);
            }
        }
    }

    fn controls(&self, ui: &mut Ui, playing: bool) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, name, cmd) in [(Icon::Prev, "Bài trước", MediaCmd::Prev), (if playing { Icon::Pause } else { Icon::Play }, if playing { "Tạm dừng" } else { "Phát" }, MediaCmd::Toggle), (Icon::Next, "Bài sau", MediaCmd::Next)] {
                if icon_button(ui, i, 32.0, name, false).clicked() {
                    let _ = self.hub.media_tx.send(cmd);
                }
            }
        });
    }

    fn home(&mut self, ui: &mut Ui, now: f64) {
        let today = Local::now().date_naive();
        fields(ui, &[196.0, 222.0, 194.0], 24.0, |i, ui| match i {
            0 => {
                let l = lunar::from_solar(today);
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 84.0), Sense::hover());
                let w = line(ui, r.left_top() - vec2(3.0, 14.0), Align2::LEFT_TOP, &today.day().to_string(), strong(68.0), SHELL, 100.0);
                let x = r.left() + w + 6.0;
                line(ui, pos2(x, r.top() + 24.0), Align2::LEFT_CENTER, ["Thứ Hai", "Thứ Ba", "Thứ Tư", "Thứ Năm", "Thứ Sáu", "Thứ Bảy", "Chủ Nhật"][today.weekday().num_days_from_monday() as usize], strong(14.0), SHELL, 100.0);
                line(ui, pos2(x, r.top() + 44.0), Align2::LEFT_CENTER, &format!("tháng {}, {}", today.month(), today.year()), plain(12.5), DIM, 110.0);
                row(ui, &format!("Âm lịch {}/{}{} {}", l.day, l.month, if l.leap { " nhuận" } else { "" }, lunar::year_name(l.year)), plain(13.0), GOLD);
                let (n, y) = lunar::next_tet(today);
                row(ui, &if n == 0 { format!("Mùng một Tết {}", lunar::year_name(y)) } else { format!("Còn {n} ngày đến Tết {}", lunar::year_name(y)) }, plain(12.5), DIM);
                ui.add_space(8.0);
                let l = self.hub.lock();
                if let Some(w) = &l.weather {
                    row(ui, &format!("{:.0}°  {}", w.temp, net::sky(w.code)), strong(18.0), SHELL);
                    row(ui, &format!("{}, cảm giác {:.0}°, ẩm {:.0}%", w.place, w.feels, w.humidity), plain(12.0), DIM);
                    ui.add_space(2.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for d in w.days.iter().skip(1).take(4) {
                            let (r, resp) = ui.allocate_exact_size(vec2(48.0, 34.0), Sense::hover());
                            line(ui, r.left_top(), Align2::LEFT_TOP, &d.0, plain(11.5), DIM, 46.0);
                            line(ui, r.left_top() + vec2(0.0, 15.0), Align2::LEFT_TOP, &format!("{:.0}/{:.0}", d.2, d.3), plain(12.0), SHELL, 46.0);
                            resp.on_hover_text(format!("{}, khả năng mưa {:.0}%", net::sky(d.1), d.4));
                        }
                    });
                } else if !l.weather_err.is_empty() {
                    note(ui, &l.weather_err);
                } else if self.set.city.is_empty() {
                    drop(l);
                    if ui.button("Chọn thành phố").clicked() {
                        self.tab = Tab::Settings;
                    }
                }
            }
            1 => {
                let m = self.hub.lock().media.clone();
                match m {
                    Some(m) => {
                        self.cover(ui, 112.0);
                        ui.add_space(4.0);
                        row(ui, &m.title, strong(15.0), SHELL);
                        row(ui, &m.artist, plain(12.5), DIM);
                        self.controls(ui, m.playing);
                    }
                    None => {
                        head(ui, "Chưa có nhạc");
                        note(ui, "Bật nhạc ở Spotify, trình duyệt hay app nào cũng được, bài đang phát sẽ hiện ở đây.");
                    }
                }
            }
            _ => {
                head(ui, "Việc tiếp theo");
                let mut open: Vec<&Task> = self.data.tasks.iter().filter(|t| !t.done).collect();
                open.sort_by_key(|t| (t.due.is_none(), t.due));
                for t in open.iter().take(3) {
                    let due = t.due.map(|d| d.format("%H:%M  ").to_string()).unwrap_or_default();
                    row(ui, &format!("{due}{}", t.title), plain(13.0), SHELL);
                }
                if open.is_empty() {
                    note(ui, "Không còn việc nào.");
                }
                ui.add_space(12.0);
                self.water(ui, now);
                ui.add_space(12.0);
                head(ui, "Tập trung hôm nay");
                row(ui, &format!("{} phút", self.data.focus_today()), plain(13.0), GOLD);
            }
        });
    }

    fn water(&mut self, ui: &mut Ui, now: f64) {
        let (have, goal) = (self.data.water_today(), self.set.water_goal);
        ui.horizontal(|ui| {
            head(ui, "Nước");
            note(ui, &format!("{have}/{goal} ly"));
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let w = ((190.0 - 4.0 * goal as f32) / goal.max(1) as f32).min(18.0);
            for i in 0..goal {
                let (r, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
                let c = if i < have { GREEN } else if resp.hovered() { Color32::from_rgb(78, 67, 56) } else { RAISED };
                ui.painter().rect_filled(r, CornerRadius { nw: 2, ne: 2, sw: 6, se: 6 }, c);
                if resp.on_hover_text(format!("{} ly", i + 1)).clicked() {
                    // Pressing the last full glass empties it, for miscounts.
                    let n = if i + 1 == have { i } else { i + 1 };
                    self.data.water.insert(Local::now().date_naive(), n);
                    self.water_at = now;
                    self.touch(now);
                }
            }
        });
    }

    fn music(&mut self, ui: &mut Ui) {
        let (m, pos, vol, muted, out) = {
            let l = self.hub.lock();
            (l.media.clone(), l.position(), l.volume, l.muted, l.output.clone())
        };
        let accent = self.accent();
        fields(ui, &[290.0, 346.0], 24.0, |i, ui| {
            if i == 0 {
                if let Some(m) = &m {
                    ui.horizontal_top(|ui| {
                        self.cover(ui, 108.0);
                        ui.vertical(|ui| {
                            row(ui, &m.title, strong(17.0), SHELL);
                            row(ui, &m.artist, plain(13.0), DIM);
                            row(ui, &m.app, plain(11.5), DIM);
                            ui.add_space(4.0);
                            self.controls(ui, m.playing);
                        });
                    });
                    ui.add_space(8.0);
                    if m.dur > 0.0 {
                        let v = self.seek.unwrap_or((pos / m.dur) as f32);
                        let (at, done) = drag_bar(ui, 290.0, v, accent);
                        self.seek = at.filter(|_| !done);
                        if let (Some(v), true) = (at.or(Some(v)), done) {
                            let t = v as f64 * m.dur;
                            let _ = self.hub.media_tx.send(MediaCmd::Seek(t));
                            let mut l = self.hub.lock();
                            (l.pos, l.pos_at) = (t, Some(std::time::Instant::now()));
                        }
                        let (r, _) = ui.allocate_exact_size(vec2(290.0, 14.0), Sense::hover());
                        line(ui, r.left_center(), Align2::LEFT_CENTER, &mmss(v as f64 * m.dur), plain(11.5), DIM, 80.0);
                        line(ui, r.right_center(), Align2::RIGHT_CENTER, &mmss(m.dur), plain(11.5), DIM, 80.0);
                    }
                } else {
                    head(ui, "Chưa có nhạc");
                    note(ui, "Bật nhạc ở app nào cũng được, Vòm sẽ tự nhận.");
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if icon_button(ui, if muted { Icon::Mute } else { Icon::Speaker }, 26.0, if muted { "Bật tiếng" } else { "Tắt tiếng" }, false).clicked() {
                        platform::toggle_mute();
                    }
                    if let (Some(v), _) = drag_bar(ui, 210.0, if muted { 0.0 } else { vol }, GOLD) {
                        platform::set_volume(v);
                    }
                    note(ui, &format!("{:.0}%", vol * 100.0));
                });
                row(ui, &out, plain(11.5), DIM);
            } else {
                self.lyrics(ui, pos, accent);
            }
        });
    }

    fn lyrics(&mut self, ui: &mut Ui, pos: f64, accent: Color32) {
        let l = self.hub.lock();
        if l.media.is_none() {
            return;
        }
        if l.lyrics.is_empty() {
            let t = if !self.set.lyrics { "Lời bài hát đang tắt trong Cài đặt." } else if l.lyrics_loading { "Đang tìm lời…" } else if l.plain_lyrics.is_empty() { "Không tìm thấy lời cho bài này." } else { "" };
            if t.is_empty() {
                ScrollArea::vertical().show(ui, |ui| ui.label(RichText::new(&l.plain_lyrics).font(plain(14.0))));
            } else {
                note(ui, t);
            }
            return;
        }
        let cur = lrc::current(&l.lyrics, pos);
        let area = ui.available_rect_before_wrap();
        let step = 31.0;
        // Glide over the first third of a second of each line.
        let k = cur.map_or(0.0, |i| i as f32 - (1.0 - ((pos - l.lyrics[i].at) / 0.35).clamp(0.0, 1.0) as f32).powi(3));
        let p = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        for (i, x) in l.lyrics.iter().enumerate() {
            let y = area.top() + area.height() * 0.42 + (i as f32 - k) * step;
            if y < area.top() - step || y > area.bottom() + step {
                continue;
            }
            let fade = (1.0 - ((y - area.center().y).abs() / (area.height() * 0.55)).powi(2)).clamp(0.0, 1.0);
            let (f, c) = if Some(i) == cur { (strong(18.0), accent) } else { (plain(15.0), DIM) };
            let mut job = egui::text::LayoutJob::simple_singleline(if x.text.is_empty() { "· · ·".into() } else { x.text.clone() }, f, c.gamma_multiply(fade));
            job.wrap = egui::text::TextWrapping::truncate_at_width(area.width());
            let g = p.layout_job(job);
            p.galley(pos2(area.left(), y - g.size().y / 2.0), g, c);
        }
    }

    fn today(&mut self, ui: &mut Ui, now: f64) {
        fields(ui, &[356.0, 280.0], 24.0, |i, ui| if i == 0 { self.tasks(ui, now) } else { self.calendar(ui) });
    }

    fn tasks(&mut self, ui: &mut Ui, now: f64) {
        let r = input(ui, &mut self.task_in, "Thêm việc, ví dụ: mai 9h nộp bài", 338.0);
        if entered(ui, &r) && !self.task_in.trim().is_empty() {
            let (title, due) = task_text::parse(&self.task_in, Local::now().naive_local());
            self.data.tasks.push(Task { title, due, done: false, reminded: false });
            self.task_in.clear();
            self.touch(now);
            r.request_focus();
        }
        ui.add_space(4.0);
        let today = Local::now().date_naive();
        let mut order: Vec<usize> = (0..self.data.tasks.len()).collect();
        order.sort_by_key(|&i| { let t = &self.data.tasks[i]; (t.done, t.due.is_none(), t.due) });
        let (mut flip, mut drop) = (None, None);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for i in order {
                let t = &self.data.tasks[i];
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 27.0), Sense::click());
                let c = r.left_center() + vec2(9.0, 0.0);
                ui.painter().circle_stroke(c, 7.0, Stroke::new(1.5_f32, if t.done { GREEN } else if resp.hovered() { GOLD } else { DIM }));
                if t.done {
                    ui.painter().circle_filled(c, 4.0, GREEN);
                }
                let mut right = r.right() - 26.0;
                if let Some(d) = t.due {
                    let day = match (d.date() - today).num_days() { 0 => String::new(), 1 => "mai ".into(), _ => d.format("%d/%m ").to_string() };
                    let late = !t.done && d < Local::now().naive_local();
                    right -= line(ui, pos2(right, r.center().y), Align2::RIGHT_CENTER, &format!("{day}{}", d.format("%H:%M")), plain(12.0), if late { RED } else { GOLD }, 100.0) + 8.0;
                }
                line(ui, r.left_center() + vec2(26.0, 0.0), Align2::LEFT_CENTER, &t.title, plain(14.0), if t.done { DIM } else { SHELL }, right - r.left() - 26.0);
                let x = Rect::from_center_size(r.right_center() - vec2(12.0, 0.0), Vec2::splat(22.0));
                let xr = ui.interact(x, ui.id().with(("del", i)), Sense::click());
                if resp.hovered() || xr.hovered() {
                    icon(ui.painter(), x.center(), 7.0, Icon::Cross, if xr.hovered() { RED } else { DIM });
                }
                if xr.clicked() { drop = Some(i) } else if resp.clicked() { flip = Some(i) }
            }
        });
        if let Some(i) = flip {
            self.data.tasks[i].done ^= true;
            self.touch(now);
        }
        if let Some(i) = drop {
            self.data.tasks.remove(i);
            self.touch(now);
        }
    }

    fn calendar(&mut self, ui: &mut Ui) {
        let today = Local::now().date_naive();
        let first = today.with_day(1).unwrap();
        let first = if self.month >= 0 { first + Months::new(self.month as u32) } else { first - Months::new(-self.month as u32) };
        ui.horizontal(|ui| {
            if ui.add(egui::Label::new(RichText::new(format!("Tháng {}, {}", first.month(), first.year())).font(strong(13.0))).sense(Sense::click())).on_hover_text("Về tháng này").clicked() {
                self.month = 0;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, Icon::Next, 22.0, "Tháng sau", false).clicked() { self.month = (self.month + 1).min(600) }
                if icon_button(ui, Icon::Prev, 22.0, "Tháng trước", false).clicked() { self.month = (self.month - 1).max(-600) }
            });
        });
        let area = ui.available_rect_before_wrap();
        let cell = vec2(area.width() / 7.0, (area.height() - 16.0) / 6.0);
        for (i, d) in ["T2", "T3", "T4", "T5", "T6", "T7", "CN"].iter().enumerate() {
            line(ui, pos2(area.left() + cell.x * (i as f32 + 0.5), area.top() + 6.0), Align2::CENTER_CENTER, d, plain(11.0), if i == 6 { RED } else { DIM }, cell.x);
        }
        let start: NaiveDate = first - Days::new(first.weekday().num_days_from_monday() as u64);
        for k in 0..42u64 {
            let d = start + Days::new(k);
            if d.month() != first.month() {
                continue;
            }
            let c = area.min + vec2(cell.x * ((k % 7) as f32 + 0.5), 16.0 + cell.y * ((k / 7) as f32 + 0.5));
            let is_today = d == today;
            if is_today {
                ui.painter().rect_filled(Rect::from_center_size(c, vec2(cell.x - 4.0, cell.y)), 6, GOLD);
            }
            let l = lunar::from_solar(d);
            let (main, sub) = if is_today { (BLACK, BLACK) } else if k % 7 == 6 { (RED, DIM) } else { (SHELL, DIM) };
            line(ui, c - vec2(0.0, 6.0), Align2::CENTER_CENTER, &d.day().to_string(), strong(12.5), main, cell.x);
            let moon = if l.day == 1 { format!("{}/{}", l.day, l.month) } else { l.day.to_string() };
            line(ui, c + vec2(0.0, 7.0), Align2::CENTER_CENTER, &moon, plain(9.5), if l.day == 1 || l.day == 15 { if is_today { BLACK } else { GOLD } } else { sub }, cell.x);
            if self.data.tasks.iter().any(|t| !t.done && t.due.is_some_and(|x| x.date() == d)) {
                ui.painter().circle_filled(c + vec2(cell.x * 0.5 - 7.0, -cell.y * 0.5 + 5.0), 2.2, if is_today { BLACK } else { GOLD });
            }
        }
    }

    fn timer_tab(&mut self, ui: &mut Ui, now: f64) {
        fields(ui, &[250.0, 386.0], 24.0, |i, ui| {
            if i == 0 {
                let (r, resp) = ui.allocate_exact_size(vec2(210.0, 210.0), Sense::click());
                let (c, rad) = (r.center(), 94.0);
                ui.painter().circle_stroke(c, rad, Stroke::new(7.0_f32, PANEL));
                let (face, label, frac, col) = match &self.timer {
                    Some(t) => (t.face(now), match (t.mode, t.running()) { (_, false) => "Đang dừng, bấm để chạy", (Mode::Focus, _) => "Tập trung", (Mode::Break, _) => "Nghỉ", (Mode::Countdown, _) => "Đếm ngược", _ => "Bấm giờ" }, t.progress(now), if t.mode == Mode::Break { GREEN } else { GOLD }),
                    None => (format!("{:02}:00", self.set.focus_min), "Bấm để bắt đầu", 0.0, GOLD),
                };
                let n = (frac * 90.0).ceil() as usize;
                let pts: Vec<_> = (0..=n).map(|k| { let a = (k as f32 / n.max(1) as f32 * frac - 0.25) * std::f32::consts::TAU; c + vec2(a.cos(), a.sin()) * rad }).collect();
                if n > 0 {
                    ui.painter().line(pts, Stroke::new(7.0_f32, col));
                }
                line(ui, c - vec2(0.0, 6.0), Align2::CENTER_CENTER, &face, strong(if face.len() > 5 { 34.0 } else { 46.0 }), SHELL, 180.0);
                line(ui, c + vec2(0.0, 30.0), Align2::CENTER_CENTER, label, plain(12.5), DIM, 160.0);
                if resp.clicked() {
                    match &mut self.timer {
                        Some(t) => t.toggle(now),
                        None => self.timer = Some(Timer::start(Mode::Focus, self.set.focus_min as f64 * 60.0, now)),
                    }
                }
            } else {
                ui.horizontal(|ui| {
                    if ui.button(format!("Tập trung {}", self.set.focus_min)).clicked() {
                        self.timer = Some(Timer::start(Mode::Focus, self.set.focus_min as f64 * 60.0, now));
                    }
                    if ui.button(format!("Nghỉ {}", self.set.break_min)).clicked() {
                        self.timer = Some(Timer::start(Mode::Break, self.set.break_min as f64 * 60.0, now));
                    }
                    if ui.button("Bấm giờ").clicked() {
                        self.timer = Some(Timer::start(Mode::Stopwatch, 0.0, now));
                    }
                    if self.timer.is_some() && ui.button(RichText::new("Hủy").color(RED)).clicked() {
                        self.timer = None;
                    }
                });
                ui.add_space(4.0);
                note(ui, "Đếm ngược (phút)");
                ui.horizontal(|ui| {
                    for m in [1, 3, 5, 10, 15, 30, 45, 60] {
                        if ui.button(m.to_string()).clicked() {
                            self.timer = Some(Timer::start(Mode::Countdown, m as f64 * 60.0, now));
                        }
                    }
                });
                ui.add_space(12.0);
                head(ui, &format!("Đã tập trung {} phút hôm nay", self.data.focus_today()));
                let (r, _) = ui.allocate_exact_size(vec2(260.0, 48.0), Sense::hover());
                let today = Local::now().date_naive();
                let week: Vec<(NaiveDate, u32)> = (0..7).rev().map(|n| today - Days::new(n)).map(|d| (d, self.data.focus.get(&d).copied().unwrap_or(0))).collect();
                let top = week.iter().map(|x| x.1).max().unwrap_or(0).max(60) as f32;
                for (k, (d, v)) in week.iter().enumerate() {
                    let x = r.left() + 14.0 + k as f32 * 37.0;
                    let h = (*v as f32 / top * 30.0).max(2.0);
                    ui.painter().rect_filled(Rect::from_min_max(pos2(x - 12.0, r.top() + 32.0 - h), pos2(x + 12.0, r.top() + 32.0)), 3, if *d == today { GOLD } else { RAISED });
                    line(ui, pos2(x, r.top() + 41.0), Align2::CENTER_CENTER, &net::weekday(*d), plain(11.0), DIM, 30.0);
                }
                ui.add_space(10.0);
                self.water(ui, now);
            }
        });
    }

    fn shelf(&mut self, ui: &mut Ui, now: f64, frame: &eframe::Frame) {
        let over = ui.input(|i| !i.raw.hovered_files.is_empty());
        if self.data.shelf.is_empty() || over {
            let r = ui.available_rect_before_wrap().shrink(2.0);
            ui.painter().rect_stroke(r, 14, Stroke::new(1.5_f32, if over { GOLD } else { RAISED }), egui::StrokeKind::Inside);
            line(ui, r.center() - vec2(0.0, 10.0), Align2::CENTER_CENTER, if over { "Thả ra để cất lên kệ" } else { "Kéo file vào notch để cất tạm" }, strong(15.0), if over { GOLD } else { SHELL }, r.width());
            line(ui, r.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, "File gốc vẫn nằm nguyên chỗ cũ, kệ chỉ nhớ đường dẫn.", plain(12.5), DIM, r.width());
            return;
        }
        let (mut drop, mut copy): (Option<usize>, Option<Vec<PathBuf>>) = (None, None);
        ui.horizontal(|ui| {
            note(ui, "Kéo file ra ngoài, hoặc chép rồi Ctrl+V ở thư mục khác.");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Dọn kệ").clicked() { drop = Some(usize::MAX) }
                if ui.button("Chép tất cả").clicked() { copy = Some(self.data.shelf.clone()) }
            });
        });
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (i, f) in self.data.shelf.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 40.0), Sense::click_and_drag());
                ui.painter().rect_filled(r, 9, if resp.hovered() { RAISED } else { PANEL });
                let ext = f.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or(if f.is_dir() { "MỤC".into() } else { "FILE".into() });
                line(ui, r.left_center() + vec2(30.0, 0.0), Align2::CENTER_CENTER, &ext, strong(11.0), GOLD, 46.0);
                line(ui, r.left_top() + vec2(62.0, 13.0), Align2::LEFT_CENTER, &f.file_name().unwrap_or_default().to_string_lossy(), plain(13.5), SHELL, r.width() - 240.0);
                line(ui, r.left_top() + vec2(62.0, 29.0), Align2::LEFT_CENTER, &f.parent().unwrap_or(f).to_string_lossy(), plain(11.0), DIM, r.width() - 240.0);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(8.0, 6.0))).id_salt(i).layout(Layout::right_to_left(Align::Center)));
                if icon_button(&mut c, Icon::Cross, 24.0, "Bỏ khỏi kệ", false).clicked() { drop = Some(i) }
                if c.button("Chép").clicked() { copy = Some(vec![f.clone()]) }
                if c.button("Mở").clicked() || resp.double_clicked() { let _ = open::that_detached(f); }
                if resp.drag_started() && f.exists() {
                    if !self.win.drag_out(frame, f) {
                        self.hub.lock().toast(Toast::Info { title: "Chưa kéo ra được".into(), detail: "Bấm Chép rồi Ctrl+V nhé".into() });
                    }
                    ui.ctx().stop_dragging();
                }
            }
        });
        if let Some(i) = drop {
            if i == usize::MAX { self.data.shelf.clear() } else { self.data.shelf.remove(i); }
            self.touch(now);
        }
        if let Some(files) = copy {
            let ok = platform::copy_files(&files);
            self.hub.lock().toast(Toast::Info { title: if ok { format!("Đã chép {} file", files.len()) } else { "Chưa chép được, thử lại".into() }, detail: String::new() });
        }
    }

    fn clips(&mut self, ui: &mut Ui, now: f64) {
        ui.horizontal(|ui| {
            input(ui, &mut self.clip_find, "Tìm trong clipboard", 300.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Xóa lịch sử").on_hover_text("Mục đã ghim vẫn giữ").clicked() {
                    self.hub.lock().clips.clear();
                }
                if ui.button("Chép chữ trên màn hình").on_hover_text("Khoanh một vùng, chữ trong đó vào clipboard").clicked() {
                    platform::snip_ocr(&self.hub);
                    (self.open, self.pinned) = (false, false);
                }
            });
        });
        ui.add_space(2.0);
        let find = self.clip_find.to_lowercase();
        let clips = self.hub.lock().clips.clone();
        let all: Vec<(bool, String)> = self.data.pinned_clips.iter().map(|c| (true, c.clone())).chain(clips.into_iter().filter(|c| !self.data.pinned_clips.contains(c)).map(|c| (false, c))).filter(|c| find.is_empty() || c.1.to_lowercase().contains(&find)).collect();
        if all.is_empty() {
            note(ui, if !self.set.clipboard { "Lịch sử clipboard đang tắt trong Cài đặt." } else if find.is_empty() { "Chép gì đó, nó sẽ nằm ở đây. Lịch sử mất khi thoát app, trừ mục đã ghim." } else { "Không có mục nào khớp." });
        }
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (i, (pinned, text)) in all.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 32.0), Sense::click());
                ui.painter().rect_filled(r, 8, if resp.hovered() { RAISED } else { PANEL });
                let one: String = text.trim().chars().take(200).collect();
                line(ui, r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, &one, plain(13.5), SHELL, r.width() - 60.0);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(6.0, 4.0))).id_salt(i).layout(Layout::right_to_left(Align::Center)));
                if icon_button(&mut c, Icon::Pin, 24.0, if *pinned { "Bỏ ghim" } else { "Ghim lại" }, *pinned).clicked() {
                    if *pinned { self.data.pinned_clips.retain(|x| x != text) } else { self.data.pinned_clips.insert(0, text.clone()) }
                    self.touch(now);
                } else if resp.on_hover_text("Bấm để chép lại").clicked() {
                    ui.ctx().copy_text(text.clone());
                    self.hub.lock().toast(Toast::Info { title: "Đã chép".into(), detail: String::new() });
                }
            }
        });
    }

    fn ask(&mut self, ui: &mut Ui) {
        let r = input(ui, &mut self.ask_in, "Gõ phép tính, 100 usd sang vnd, tên app, hoặc câu hỏi", 642.0);
        if std::mem::take(&mut self.focus_input) {
            r.request_focus();
        }
        let q = self.ask_in.trim().to_string();
        let math = calc::eval(&q);
        let money = calc::currency(&q);
        let low = q.to_lowercase();
        let apps: Vec<(String, PathBuf)> = if low.len() < 2 || math.is_some() { vec![] } else {
            let l = self.hub.lock();
            let mut v: Vec<_> = l.apps.iter().filter(|a| a.0.to_lowercase().contains(&low)).cloned().collect();
            v.sort_by_key(|a| (!a.0.to_lowercase().starts_with(&low), a.0.len()));
            v.truncate(6);
            v
        };
        let enter = entered(ui, &r);
        ui.add_space(4.0);
        if let Some(v) = math {
            let t = calc::pretty(v);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("= {t}")).font(strong(28.0)).color(GOLD));
                if ui.button("Chép").clicked() || enter {
                    ui.ctx().copy_text(t);
                }
            });
            return;
        }
        if !apps.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (i, a) in apps.iter().enumerate() {
                    if ui.button(RichText::new(&a.0).color(if i == 0 { GOLD } else { SHELL })).clicked() || (i == 0 && enter && money.is_none()) {
                        let _ = open::that_detached(&a.1);
                        self.ask_in.clear();
                        (self.open, self.pinned) = (false, false);
                    }
                }
            });
        }
        let (mut go, mut translate) = (enter && apps.is_empty(), false);
        ui.horizontal(|ui| {
            go |= ui.add_enabled(!q.is_empty(), egui::Button::new(if money.is_some() { "Đổi tiền" } else { "Hỏi Gemini" })).clicked();
            translate = money.is_none() && ui.add_enabled(!q.is_empty(), egui::Button::new("Dịch Việt ↔ Anh")).clicked();
        });
        if let (Some((a, from, to)), true) = (money, go) {
            self.hub.answer(move || net::convert(a, &from, &to).map(|v| format!("{} {from} = {} {to}", calc::pretty(a), calc::pretty(v))));
        } else if (go || translate) && !q.is_empty() {
            match store::open_key(&self.set.ai_key_sealed) {
                Some(key) => {
                    let model = self.set.ai_model.trim().to_string();
                    let p = if translate { format!("Dịch đoạn sau: nếu là tiếng Việt thì sang tiếng Anh, còn lại thì sang tiếng Việt. Chỉ trả bản dịch.\n\n{q}") } else { q };
                    self.hub.answer(move || net::ask(&key, &model, &p));
                }
                None => self.hub.set(|l| l.answer = Some(Err("Cần khóa Gemini API. Dán vào Cài đặt một lần là dùng được.".into()))),
            }
        }
        let (asking, answer) = { let l = self.hub.lock(); (l.asking, l.answer.clone()) };
        ui.add_space(4.0);
        if asking {
            note(ui, "Đang hỏi…");
        }
        if let Some(a) = answer {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match a {
                Ok(t) => {
                    ui.add(egui::Label::new(RichText::new(&t).font(plain(14.5))).selectable(true).wrap());
                    if ui.button("Chép").clicked() {
                        ui.ctx().copy_text(t);
                    }
                }
                Err(e) => { ui.label(RichText::new(e).color(RED)); }
            });
        }
    }

    fn system(&mut self, ui: &mut Ui) {
        let l = self.hub.lock();
        let s = &l.stats;
        fields(ui, &[300.0, 336.0], 24.0, |i, ui| {
            if i == 0 {
                ui.horizontal(|ui| { head(ui, "CPU"); note(ui, &format!("{:.0}%", s.cpu)) });
                let (r, _) = ui.allocate_exact_size(vec2(300.0, 62.0), Sense::hover());
                ui.painter().rect_filled(r, 8, PANEL);
                let pts: Vec<_> = s.cpu_hist.iter().enumerate().map(|(i, v)| pos2(r.right() - 6.0 - (s.cpu_hist.len() - 1 - i) as f32 * 288.0 / 59.0, r.bottom() - 6.0 - v.clamp(0.0, 100.0) / 100.0 * 50.0)).collect();
                if pts.len() > 1 {
                    ui.painter().line(pts, Stroke::new(1.8_f32, GOLD));
                }
                ui.add_space(6.0);
                for (name, used, total) in [("RAM", s.ram_used, s.ram_total), ("Ổ hệ thống", s.disk_total - s.disk_free.min(s.disk_total), s.disk_total)].into_iter().filter(|x| x.2 > 0) {
                    let f = if total > 0 { used as f32 / total as f32 } else { 0.0 };
                    ui.horizontal(|ui| { head(ui, name); note(ui, &format!("{} / {}", bytes(used), bytes(total))) });
                    let (r, _) = ui.allocate_exact_size(vec2(300.0, 8.0), Sense::hover());
                    bar(ui, r.shrink2(vec2(0.0, 1.0)), f, if f > 0.9 { RED } else { GOLD });
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| { head(ui, "Mạng"); note(ui, &format!("tải về {}/s, gửi đi {}/s", bytes(s.down), bytes(s.up))) });
            } else {
                head(ui, "Đang dùng máy nhiều nhất");
                for (n, c, m) in &s.top {
                    let (r, _) = ui.allocate_exact_size(vec2(330.0, 21.0), Sense::hover());
                    line(ui, r.left_center(), Align2::LEFT_CENTER, n, plain(13.0), SHELL, 170.0);
                    line(ui, pos2(r.left() + 235.0, r.center().y), Align2::RIGHT_CENTER, &format!("{c:.1}%").replace('.', ","), plain(12.5), GOLD, 60.0);
                    line(ui, r.right_center(), Align2::RIGHT_CENTER, &bytes(*m), plain(12.5), DIM, 80.0);
                }
                ui.add_space(8.0);
                head(ui, "Micro và camera");
                for (kind, who, c) in [("Micro", &l.mic, GOLD), ("Camera", &l.cam, GREEN)] {
                    let on = !who.is_empty();
                    row(ui, &if on { format!("{kind} đang bật: {}", who.join(", ")) } else { format!("{kind} đang tắt") }, plain(13.0), if on { c } else { DIM });
                }
            }
        });
    }

    fn notes(&mut self, ui: &mut Ui, now: f64) {
        let size = ui.available_size();
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let r = ui.add_sized(vec2(size.x - 8.0, size.y - 6.0), TextEdit::multiline(&mut self.data.notes).hint_text(RichText::new("Ghi gì cũng được, tự lưu.").color(DIM)).font(plain(14.5)).margin(vec2(12.0, 10.0)));
            if r.changed() {
                self.touch(now);
            }
        });
    }

    fn settings(&mut self, ui: &mut Ui, now: f64) {
        let mut dirty = false;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let screens = platform::monitors();
            ui.columns(2, |c| {
                let ui = &mut c[0];
                let s = &mut self.set;
                for (v, t) in [(&mut s.open_on_hover, "Rê chuột vào là mở"), (&mut s.hide_on_fullscreen, "Ẩn khi có app toàn màn hình"), (&mut s.popups, "Hiện âm lượng, độ sáng, sạc, tai nghe"), (&mut s.privacy_dots, "Chấm báo micro và camera"), (&mut s.clipboard, "Lưu lịch sử clipboard"), (&mut s.lyrics, "Tìm lời bài hát trên LRCLIB"), (&mut s.lyrics_in_notch, "Hiện câu đang hát trên notch")] {
                    dirty |= ui.checkbox(v, t).changed();
                }
                if ui.checkbox(&mut s.autostart, "Chạy cùng Windows").changed() {
                    dirty = true;
                    if !platform::set_autostart(s.autostart) {
                        s.autostart ^= true;
                        self.hub.lock().toast(Toast::Alarm { title: "Windows không cho đổi mục này".into(), detail: String::new() });
                    }
                }
                let ui = &mut c[1];
                let s = &mut self.set;
                let mut num = |ui: &mut Ui, label: &str, v: &mut u32, range: std::ops::RangeInclusive<u32>, unit: &str| {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| dirty |= ui.add(egui::DragValue::new(v).range(range).suffix(unit)).changed());
                    });
                };
                num(ui, "Phiên tập trung", &mut s.focus_min, 1..=180, " phút");
                num(ui, "Nghỉ", &mut s.break_min, 1..=60, " phút");
                num(ui, "Mục tiêu nước", &mut s.water_goal, 1..=16, " ly");
                num(ui, "Nhắc uống nước (0 là tắt)", &mut s.water_every_min, 0..=240, " phút");
                if screens > 1 {
                    let mut m = s.monitor as u32 + 1;
                    num(ui, "Màn hình", &mut m, 1..=screens as u32, "");
                    s.monitor = m as usize - 1;
                }
                ui.horizontal(|ui| {
                    ui.label("Thành phố");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let r = input(ui, &mut s.city, "Đà Nẵng", 170.0);
                        if r.lost_focus() && r.ctx.input(|i| i.key_pressed(Key::Enter) || i.pointer.any_pressed()) {
                            dirty = true;
                            self.weather_at = Some(now);
                            self.hub.fetch_weather(s.city.clone());
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label("Khóa Gemini");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let has = !s.ai_key_sealed.is_empty();
                        let r = ui.add(TextEdit::singleline(&mut self.key_in).password(true).hint_text(RichText::new(if has { "Đã lưu, dán để thay" } else { "Dán khóa rồi Enter" }).color(DIM)).desired_width(170.0).margin(vec2(9.0, 5.0)));
                        if r.lost_focus() && !self.key_in.trim().is_empty() {
                            s.ai_key_sealed = store::seal_key(self.key_in.trim());
                            self.key_in.clear();
                            dirty = true;
                        }
                        if has && icon_button(ui, Icon::Cross, 22.0, "Xóa khóa", false).clicked() {
                            s.ai_key_sealed.clear();
                            dirty = true;
                        }
                    });
                });
            });
            ui.add_space(6.0);
            note(ui, "Alt+` mở ô Hỏi. Dữ liệu chỉ nằm trên máy này, không tài khoản, không theo dõi.");
            ui.horizontal(|ui| {
                if ui.button("Mở thư mục dữ liệu").clicked() {
                    let _ = std::fs::create_dir_all(store::dir());
                    let _ = open::that_detached(store::dir());
                }
                if ui.button("Thoát Vòm").clicked() {
                    self.hub.set(|l| l.quit = true);
                }
            });
        });
        if dirty {
            self.set_dirty = true;
            self.push_prefs();
            if !self.set.clipboard {
                self.hub.lock().clips.clear();
            }
        }
    }
}

