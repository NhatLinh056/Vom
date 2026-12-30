use super::{icon_of, name_of, pet, short, style::*, App};
use crate::{core::{lunar, task_text, timer::{Mode, Timer}}, google, live::{AudioCmd, MediaCmd, Toast}, net, platform, store::{self, PetKind, PetWhen, Tab, Task}, update::{self, Update}};
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, Key, Layout, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, Vec2};
use std::path::PathBuf;

/// Numbered steps to follow on a page outside.
fn steps(ui: &mut Ui, list: &[&str]) {
    for (i, t) in list.iter().enumerate() {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 19.0), Sense::hover());
        let c = pos2(r.left() + 8.0, r.center().y);
        ui.painter().circle_filled(c, 7.5, RAISED);
        ui.painter().text(c, Align2::CENTER_CENTER, i + 1, strong(10.5), GOLD);
        line(ui, pos2(r.left() + 22.0, r.center().y), Align2::LEFT_CENTER, t, plain(12.0), SHELL, r.width() - 22.0);
    }
}

fn fields(ui: &mut Ui, widths: &[f32], gap: f32, mut f: impl FnMut(usize, &mut Ui)) {
    let area = ui.available_rect_before_wrap();
    let mut x = area.left();
    let (began, side) = ui.ctx().data(|d| d.get_temp::<(f64, f32)>(egui::Id::new("entered"))).unwrap_or((-9.0, 0.0));
    let age = ui.input(|i| i.time) - began;
    let n = widths.len();
    for (i, w) in widths.iter().enumerate() {
        // The column nearest where the content comes from leads.
        let turn = if side < 0.0 { n - 1 - i } else { i };
        let k = ease(((age - 0.03 * turn as f64) / 0.32) as f32);
        let r = Rect::from_min_max(pos2(x, area.top()), pos2((x + w).min(area.right()), area.bottom())).translate(vec2(0.0, 9.0 * (1.0 - k)));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt(("col", i)).layout(Layout::top_down(Align::Min)));
        c.multiply_opacity(k);
        f(i, &mut c);
        x += w + gap;
    }
}

fn month_start(offset: i32) -> NaiveDate {
    let first = Local::now().date_naive().with_day(1).unwrap();
    if offset >= 0 { first + Months::new(offset as u32) } else { first - Months::new(-offset as u32) }
}

/// Calendar rows the month needs.
pub(super) fn weeks(offset: i32) -> u32 {
    let a = month_start(offset);
    let days = ((a + Months::new(1)) - a).num_days() as u32;
    (a.weekday().num_days_from_monday() + days).div_ceil(7)
}

fn note(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).font(plain(11.5)).color(DIM));
}

fn head(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).font(strong(12.0)).color(SHELL));
}

fn input(ui: &mut Ui, text: &mut String, hint: &str, w: f32) -> egui::Response {
    ui.add(TextEdit::singleline(text).hint_text(RichText::new(hint).color(DIM)).desired_width(w).margin(vec2(8.0, 3.0)))
}

fn entered(ui: &Ui, r: &egui::Response) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

fn mmss(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The groups of the settings page.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Section { General, Tabs, Pet, Music, Calendar, Tasks, Notices, About }

impl Section {
    pub const ALL: [Section; 8] = [Self::General, Self::Tabs, Self::Pet, Self::Music, Self::Calendar, Self::Tasks, Self::Notices, Self::About];
    fn face(self) -> (Icon, &'static str) {
        match self {
            Self::General => (Icon::Gear, "Chung"),
            Self::Tabs => (Icon::Home, "Các tab"),
            Self::Pet => (Icon::Lantern, "Pet"),
            Self::Music => (Icon::Note, "Nhạc"),
            Self::Calendar => (Icon::Calendar, "Lịch Google"),
            Self::Tasks => (Icon::Clock, "Việc, hẹn giờ"),
            Self::Notices => (Icon::Bell, "Thông báo"),
            Self::About => (Icon::Info, "Về Vòm"),
        }
    }
}

/// Settings that belong together: what they are about, then a card holding them.
fn group<T>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> T) -> T {
    if !title.is_empty() {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 15.0), Sense::hover());
        line(ui, r.left_center() + vec2(2.0, 0.0), Align2::LEFT_CENTER, title, strong(11.5), GOLD, r.width());
    }
    let out = egui::Frame::new().fill(PANEL).corner_radius(10).inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        // Boxes to type in would not show on the card's own colour.
        ui.visuals_mut().extreme_bg_color = BLACK;
        ui.spacing_mut().item_spacing.y = 3.0;
        add(ui)
    }).inner;
    ui.add_space(4.0);
    out
}

/// One row of the settings: what it is on the left, its control on the right.
fn setting(ui: &mut Ui, label: &str, control: impl FnOnce(&mut Ui)) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::hover());
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt(label).layout(Layout::right_to_left(Align::Center)));
    c.spacing_mut().item_spacing.x = 3.0;
    control(&mut c);
    line(ui, r.left_center(), Align2::LEFT_CENTER, label, plain(12.5), SHELL, (c.min_rect().left() - r.left() - 8.0).max(40.0));
}

/// A number to press up and down, or drag.
fn stepper(ui: &mut Ui, v: &mut u32, range: std::ops::RangeInclusive<u32>, step: u32, unit: &str) -> bool {
    let was = *v;
    // From an odd place the first press goes to the nearest round one.
    if ui.add(egui::Button::new("+").min_size(vec2(22.0, 20.0))).clicked() {
        *v = (*v / step + 1) * step;
    }
    let speed = ((range.end() - range.start()) as f64 / 260.0).clamp(0.06, 1.0);
    ui.add_sized(vec2(62.0, 20.0), egui::DragValue::new(v).speed(speed).range(range.clone()).suffix(unit));
    if ui.add(egui::Button::new("−").min_size(vec2(22.0, 20.0))).clicked() {
        *v = v.saturating_sub(1) / step * step;
    }
    *v = (*v).clamp(*range.start(), *range.end());
    *v != was
}

fn number(ui: &mut Ui, label: &str, v: &mut u32, range: std::ops::RangeInclusive<u32>, step: u32, unit: &str) -> bool {
    let mut change = false;
    setting(ui, label, |ui| change = stepper(ui, v, range, step, unit));
    change
}

/// A reminder that can be off, kept as 0, or come every so many minutes.
fn timed(ui: &mut Ui, label: &str, v: &mut u32, range: std::ops::RangeInclusive<u32>, usual: u32) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click());
    let mut on = *v > 0;
    let mut change = knob(ui, r, resp, &mut on, label);
    if change {
        *v = if on { usual } else { 0 };
    } else if on {
        let room = Rect::from_min_max(r.min, r.max - vec2(35.0, 0.0));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(room).id_salt(label).layout(Layout::right_to_left(Align::Center)));
        c.spacing_mut().item_spacing.x = 3.0;
        change = stepper(&mut c, v, range, 5, " phút");
    }
    change
}

/// One of several to choose from, marked with a dot. True when newly chosen.
fn pick(ui: &mut Ui, on: bool, text: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click());
    let c = r.right_center() - vec2(13.5, 0.0);
    let k = ui.ctx().animate_bool_with_time(resp.id, on, 0.15);
    ui.painter().circle_stroke(c, 6.5, Stroke::new(1.5_f32, if on { GOLD } else { DIM }));
    ui.painter().circle_filled(c, 3.6 * k, GOLD);
    line(ui, r.left_center(), Align2::LEFT_CENTER, text, plain(12.5), if on || resp.hovered() { SHELL } else { DIM }, r.width() - 36.0);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, text));
    resp.clicked() && !on
}

/// A pet to choose, sitting there itself. It cheers up under the cursor.
fn pet_card(ui: &mut Ui, on: bool, kind: PetKind, name: &str, what: &str, wide: f32, now: f64) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(wide, 60.0), Sense::click());
    let k = ui.ctx().animate_bool_with_time(resp.id, on, 0.18);
    let warm = ui.ctx().animate_bool_with_time(resp.id.with("over"), resp.hovered(), 0.12);
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    p.rect_filled(r, 9.0, BLACK.lerp_to_gamma(SHELL, 0.04 + 0.05 * warm));
    pet::portrait(&p, kind, pos2(r.left() + 30.0, r.top() - 1.0), now, resp.hovered());
    let left = r.left() + 59.0;
    line(ui, pos2(left, r.center().y - 9.0), Align2::LEFT_CENTER, name, strong(14.0), if on { GOLD } else { SHELL }, r.right() - left - 6.0);
    line(ui, pos2(left, r.center().y + 9.0), Align2::LEFT_CENTER, what, plain(11.0), DIM, r.right() - left - 6.0);
    ui.painter().rect_stroke(r, 9.0, Stroke::new(1.5_f32, GOLD.gamma_multiply(k)), egui::StrokeKind::Inside);
    ui.ctx().request_repaint();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, name));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on
}

/// A heading that folds what follows away, and back. True while it is unfolded.
fn fold(ui: &mut Ui, open: &mut bool, text: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    *open ^= resp.clicked();
    let k = ui.ctx().animate_bool_with_time_and_easing(resp.id, *open, 0.15, ease);
    if resp.hovered() {
        ui.painter().rect_filled(r.expand2(vec2(6.0, 0.0)), 8, RAISED);
    }
    let c = if resp.hovered() || *open { SHELL } else { DIM };
    line(ui, r.left_center(), Align2::LEFT_CENTER, text, plain(12.5), c, r.width() - 76.0);
    let x = r.right() - 5.0;
    line(ui, pos2(x - 10.0, r.center().y), Align2::RIGHT_CENTER, if *open { "Thu gọn" } else { "Mở" }, plain(11.0), DIM, 60.0);
    // The arrow turns over as it opens.
    let tip = 2.5 * (1.0 - 2.0 * k);
    ui.painter().line(vec![pos2(x - 4.0, r.center().y - tip), pos2(x, r.center().y + tip), pos2(x + 4.0, r.center().y - tip)], Stroke::new(1.5_f32, c));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::CollapsingHeader, true, *open, text));
    *open
}

fn chip(ui: &Ui, r: Rect, t: Tab, on: bool, hot: bool) {
    let k = ui.ctx().animate_bool_with_time(ui.id().with(("chip", t)), on, 0.15);
    ui.painter().rect_filled(r, 8, if hot { Color32::from_rgb(62, 54, 47) } else { RAISED.gamma_multiply(k) });
    let c = egui::lerp(egui::Rgba::from(DIM.gamma_multiply(0.45))..=egui::Rgba::from(GOLD), k).into();
    icon(ui.painter(), r.center() - vec2(0.0, 7.0), 6.5, icon_of(t), c);
    line(ui, r.center() + vec2(0.0, 12.0), Align2::CENTER_CENTER, name_of(t), plain(9.0), if on { SHELL } else { DIM.gamma_multiply(0.6) }, r.width() + 2.0);
}

impl App {
    pub(super) fn draw_tab(&mut self, ui: &mut Ui, now: f64) {
        match self.tab {
            Tab::Home => self.home(ui, now),
            Tab::Music => self.music(ui),
            Tab::Today => self.today(ui, now),
            Tab::Timer => self.timer_tab(ui, now),
            Tab::Shelf => self.shelf(ui, now),
            Tab::Settings => self.settings(ui, now),
        }
    }

    fn cover(&self, ui: &mut Ui, size: f32) {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        self.cover_at.set(Some(r));
        match &self.art {
            Some(_) if self.flying() => {}
            Some(a) => egui::Image::new(&a.1).corner_radius((size * 0.09) as u8).paint_at(ui, r),
            None => {
                ui.painter().rect_filled(r, CornerRadius::same((size * 0.09) as u8), PANEL);
                icon(ui.painter(), r.center(), size * 0.13, Icon::Play, DIM);
            }
        }
    }

    fn controls(&self, ui: &mut Ui, playing: bool) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (i, name, cmd) in [(Icon::Prev, "Bài trước", MediaCmd::Prev), (if playing { Icon::Pause } else { Icon::Play }, if playing { "Tạm dừng" } else { "Phát" }, MediaCmd::Toggle), (Icon::Next, "Bài sau", MediaCmd::Next)] {
                if icon_button(ui, i, 26.0, name, false).clicked() {
                    let _ = self.hub.media_tx.send(cmd);
                }
            }
        });
    }

    fn home(&mut self, ui: &mut Ui, now: f64) {
        let today = Local::now().date_naive();
        if self.tet.0 != today {
            self.tet = (today, lunar::next_tet(today));
        }
        let (n, y) = self.tet.1;
        // With nothing playing the middle column goes, and tasks get the room.
        let media = self.hub.lock().media.clone();
        let widths: &[f32] = if media.is_some() { &[114.0, 152.0, 130.0] } else { &[132.0, 280.0] };
        fields(ui, widths, 16.0, |i, ui| match if media.is_none() && i == 1 { 2 } else { i } {
            0 => {
                let l = lunar::from_solar(today);
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
                let w = line(ui, r.left_center() - vec2(1.0, 0.0), Align2::LEFT_CENTER, &today.day().to_string(), strong(40.0), SHELL, 60.0);
                let x = r.left() + w + 6.0;
                line(ui, pos2(x, r.top() + 14.0), Align2::LEFT_CENTER, ["Thứ Hai", "Thứ Ba", "Thứ Tư", "Thứ Năm", "Thứ Sáu", "Thứ Bảy", "Chủ Nhật"][today.weekday().num_days_from_monday() as usize], strong(12.5), SHELL, 80.0);
                line(ui, pos2(x, r.top() + 29.0), Align2::LEFT_CENTER, &format!("tháng {}", today.month()), plain(11.5), DIM, 80.0);
                let tet = if n == 0 { format!("Mùng một Tết {}", lunar::year_name(y)) } else { format!("Còn {n} ngày đến Tết {}", lunar::year_name(y)) };
                resp.on_hover_text(&tet);
                row(ui, &format!("Âm {}/{}{} {}", l.day, l.month, if l.leap { " nhuận" } else { "" }, lunar::year_name(l.year)), plain(11.5), GOLD).on_hover_text(tet);
                let l = self.hub.lock();
                if let Some(w) = &l.weather {
                    let more: Vec<String> = std::iter::once(format!("{}, cảm giác {:.0}°, ẩm {:.0}%", w.place, w.feels, w.humidity)).chain(w.days.iter().skip(1).map(|d| format!("{}  {:.0}/{:.0}°  {}, mưa {:.0}%", d.0, d.2, d.3, net::sky(d.1), d.4))).collect();
                    row(ui, &format!("{:.0}°  {}", w.temp, net::sky(w.code)), strong(13.0), SHELL).on_hover_text(more.join("\n"));
                } else if !l.weather_err.is_empty() {
                    row(ui, "Chưa lấy được thời tiết", plain(11.5), DIM).on_hover_text(&l.weather_err);
                } else if self.set.city.is_empty() {
                    drop(l);
                    if ui.button("Chọn thành phố").clicked() {
                        self.section.0 = Section::Tabs;
                        self.go(Tab::Settings, now);
                    }
                }
            }
            1 => {
                let m = &media;
                let playing = m.as_ref().is_some_and(|m| m.playing);
                ui.horizontal_top(|ui| {
                    self.cover(ui, 50.0);
                    ui.vertical(|ui| {
                        let (t, a) = m.as_ref().map_or(("Chưa có nhạc", "Bật ở app nào cũng được"), |m| (&m.title, &m.artist));
                        song_name(ui, t, a, 12.5, 50.0);
                    });
                });
                if let Some(m) = m {
                    if m.dur > 0.0 {
                        self.seek_row(ui, m.dur);
                    } else {
                        ui.add_space(2.0);
                    }
                    self.controls(ui, playing);
                }
            }
            _ => {
                let wall = Local::now().naive_local();
                let events = self.hub.lock().events.clone();
                let next = events.iter().find(|e| !e.all_day && e.end > wall && e.start < wall + chrono::Duration::hours(24));
                if let Some(e) = next {
                    let day = if e.start.date() > today { "mai " } else { "" };
                    row(ui, &format!("{day}{} {}", e.start.format("%H:%M"), e.title), plain(12.0), GREEN).on_hover_text(&e.title);
                }
                let mut open: Vec<&Task> = self.data.tasks.iter().filter(|t| !t.done).collect();
                open.sort_by_key(|t| (t.due.is_none(), t.due));
                for t in open.iter().take(if next.is_some() { 1 } else { 2 } + if self.set.water { 0 } else { 2 }) {
                    let due = t.due.map(|d| d.format("%H:%M ").to_string()).unwrap_or_default();
                    row(ui, &format!("{due}{}", t.title), plain(12.0), if t.late(wall) { RED } else { SHELL }).on_hover_text(&t.title);
                }
                if open.is_empty() && next.is_none() {
                    note(ui, "Không còn việc nào.");
                }
                if self.set.water {
                    ui.add_space(4.0);
                    self.water(ui, now);
                }
            }
        });
    }

    /// How far the song is, on a bar to drag, with the time gone and the whole length at its ends.
    fn seek_row(&mut self, ui: &mut Ui, dur: f64) {
        let v = self.seek.unwrap_or((self.hub.lock().position() / dur) as f32);
        let accent = self.accent();
        let end = mmss(dur);
        // Both ends as wide as the longer time, so the bar stays put while the seconds change.
        let w = ui.fonts(|f| f.layout_no_wrap(end.clone(), plain(11.0), DIM)).size().x + 1.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (r, _) = ui.allocate_exact_size(vec2(w, 18.0), Sense::hover());
            line(ui, r.left_center(), Align2::LEFT_CENTER, &mmss(v as f64 * dur), plain(11.0), DIM, 60.0);
            let (at, done) = drag_bar(ui, "seek", ui.available_width() - w - 6.0, v, accent);
            self.seek = at.filter(|_| !done);
            if done {
                let t = at.unwrap_or(v) as f64 * dur;
                let _ = self.hub.media_tx.send(MediaCmd::Seek(t));
                self.hub.lock().seek_to(t);
            }
            let (r, _) = ui.allocate_exact_size(vec2(w, 18.0), Sense::hover());
            line(ui, r.right_center(), Align2::RIGHT_CENTER, &end, plain(11.0), DIM, 60.0);
        });
    }

    fn water(&mut self, ui: &mut Ui, now: f64) {
        let (have, goal) = (self.data.water_today(), self.set.water_goal);
        ui.horizontal(|ui| {
            head(ui, "Nước");
            note(ui, &format!("{have}/{goal} ly"));
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let w = ((ui.available_width() - 3.0 * goal as f32) / goal.max(1) as f32).min(14.0);
            for i in 0..goal {
                let (r, resp) = ui.allocate_exact_size(vec2(w, 16.0), Sense::click());
                let shape = CornerRadius { nw: 1, ne: 1, sw: 4, se: 4 };
                ui.painter().rect_filled(r, shape, if resp.hovered() { Color32::from_rgb(78, 67, 56) } else { RAISED });
                // Glasses fill from the bottom, left to right.
                let k = ui.ctx().animate_bool_with_time_and_easing(resp.id, i < have, 0.18 + 0.05 * i as f32, ease);
                if k > 0.0 {
                    let top = r.bottom() - r.height() * k;
                    ui.painter().with_clip_rect(Rect::from_min_max(pos2(r.left(), top), r.max).intersect(ui.clip_rect())).rect_filled(r, shape, GREEN);
                }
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
        let (m, vol, muted, out) = {
            let l = self.hub.lock();
            (l.media.clone(), l.volume, l.muted, l.output.clone())
        };
        let accent = self.accent();
        let line = { let l = self.hub.lock(); self.line_now(&l) };
        fields(ui, &[204.0, 208.0], 16.0, |i, ui| {
            if i == 1 {
                return self.lyrics(ui, line, accent);
            }
            ui.horizontal_top(|ui| {
                self.cover(ui, 56.0);
                let at = ui.max_rect().right_top() + vec2(-11.0, 14.0);
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width() - if m.is_some() { 24.0 } else { 0.0 });
                    let (t, a) = m.as_ref().map_or(("Chưa có nhạc", "Bật ở app nào cũng được"), |m| (&m.title, &m.artist));
                    song_name(ui, t, a, 13.5, 56.0);
                });
                if m.is_none() {
                    return;
                }
                let on = self.set.music_in_notch;
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(at, Vec2::splat(22.0))).id_salt("eye"));
                if icon_button(&mut c, if on { Icon::Eye } else { Icon::EyeOff }, 22.0, if on { "Đang hiện nhạc khi notch thu nhỏ. Bấm để ẩn" } else { "Đang ẩn nhạc khi notch thu nhỏ. Bấm để hiện" }, false).clicked() {
                    self.set.music_in_notch = !on;
                    self.set_dirty = true;
                }
            });
            if let Some(m) = m.as_ref().filter(|m| m.dur > 0.0) {
                self.seek_row(ui, m.dur);
            } else if m.is_some() && self.set.show_lyrics {
                self.lyric_tools(ui);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                self.controls(ui, m.as_ref().is_some_and(|m| m.playing));
                ui.add_space(8.0);
                if icon_button(ui, if muted { Icon::Mute } else { Icon::Speaker }, 22.0, if muted { "Bật tiếng" } else { "Tắt tiếng" }, false).clicked() {
                    let _ = self.hub.audio_tx.send(AudioCmd::FlipMute);
                }
                // Between letting go and Windows agreeing, keep showing what was asked for.
                let now = ui.input(|i| i.time);
                let want = self.loud.filter(|w| now - w.1 < 0.6 && (muted || (w.0 - vol).abs() > 0.006)).map(|w| w.0);
                if let (Some(v), _) = drag_bar(ui, "volume", 50.0, want.unwrap_or(if muted { 0.0 } else { vol }), GOLD) {
                    if self.loud.is_none_or(|w| w.0 != v || now - w.1 > 0.6) {
                        let _ = self.hub.audio_tx.send(AudioCmd::Volume(v));
                    }
                    self.loud = Some((v, now));
                }
                let on = self.set.show_lyrics;
                if icon_button(ui, Icon::Lines, 22.0, if on { "Ẩn lời bài hát" } else { "Hiện lời bài hát" }, on).clicked() {
                    self.set.show_lyrics = !on;
                    self.set_dirty = true;
                }
            }).response.on_hover_text(&out);
        });
    }

    /// Moves the lyrics when they and the voice disagree.
    fn lyric_tools(&self, ui: &mut Ui) {
        let mut l = self.hub.lock();
        if l.lyrics.is_empty() || l.versions.len() < 2 {
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            note(ui, "Lời");
            if ui.button(RichText::new(format!("Bản {}/{}", l.version + 1, l.versions.len())).font(plain(11.0))).on_hover_text("Lời không đúng bản đang nghe thì thử bản khác").clicked() {
                l.next_version();
            }
        });
    }

    fn lyrics(&mut self, ui: &mut Ui, cur: Option<usize>, accent: Color32) {
        if !self.set.show_lyrics {
            return note(ui, "Lời đang ẩn.");
        }
        let mut l = self.hub.lock();
        if l.media.is_none() {
            return;
        }
        if l.lyrics.is_empty() {
            let t = if !self.set.lyrics { "Lời bài hát đang tắt trong Cài đặt." } else if l.lyrics_loading { "Đang tìm lời…" } else if l.plain_lyrics.is_empty() { "Không tìm thấy lời cho bài này." } else { "" };
            if t.is_empty() {
                let list = ScrollArea::vertical().show(ui, |ui| ui.label(RichText::new(&l.plain_lyrics).font(plain(12.5))));
                if list.content_size.y > list.inner_rect.height() + 1.0 {
                    self.scrolls.push((list.inner_rect, true, true));
                }
            } else {
                note(ui, t);
            }
            return;
        }
        let area = ui.available_rect_before_wrap();
        let step = 28.0;
        // Every line whole, on as many rows as it needs, one under the other.
        let lay = |x: &crate::core::lrc::Line| {
            let text = if x.text.is_empty() { "· · ·".into() } else { x.text.clone() };
            ui.fonts(|f| f.layout(text, strong(15.0), Color32::PLACEHOLDER, area.width()))
        };
        // Only a few lines are in sight, so where each one goes is worked out once per song.
        let key = (l.song, l.version, l.lyrics.len(), self.cjk, ui.ctx().pixels_per_point().to_bits());
        if self.verses.0 != key {
            let mut end = 0.0;
            let spots = l.lyrics.iter().map(|x| {
                let half = lay(x).size().y / 2.0;
                end += half * 2.0 + 8.0;
                (end - 8.0 - half, half)
            }).collect();
            self.verses = (key, spots);
        }
        let spots = &self.verses.1;
        // Glides to the line being sung, wherever it was; from far away it starts a few lines off.
        let to = cur.map_or(0.0, |i| i as f32);
        let id = egui::Id::new("lyric line");
        let from = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(to);
        if (from - to).abs() > 4.0 {
            ui.ctx().data_mut(|d| d.insert_temp(id, to + (from - to).signum() * 4.0));
        }
        let k = glide(ui.ctx(), id, to, 9.0);
        let at_line = k;
        let p = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        // Scroll or drag to look around, press a line to go there. The wheel stays here even at either end:
        // someone reading on does not expect the page to turn.
        let resp = ui.interact(area, ui.id().with("lyrics"), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::PointingHand);
        self.scrolls.push((area, true, true));
        let now = ui.input(|i| i.time);
        if k != to {
            self.line_at = now;
        }
        if resp.hovered() || resp.dragged() {
            let by = ui.input(|i| i.smooth_scroll_delta.y) / 2.0 + resp.drag_delta().y;
            if by != 0.0 {
                let at = k + self.peek.0 - by / step;
                self.peek = (at.clamp(0.0, l.lyrics.len() as f32 - 1.0) - k, now);
            }
        }
        if now - self.peek.1 > 3.0 {
            self.peek.0 = 0.0;
        }
        let k = k + ui.ctx().animate_value_with_time(ui.id().with("peek"), self.peek.0, 0.12);
        let at = |i: f32| spots[(i.max(0.0) as usize).min(spots.len() - 1)].0;
        let mid = egui::lerp(at(k.floor())..=at(k.ceil()), k.max(0.0).fract());
        let row_y = |i: usize| area.top() + area.height() * 0.42 + spots[i].0 - mid;
        let over = resp.hover_pos().and_then(|m| (0..spots.len()).find(|i| (row_y(*i) - m.y).abs() <= spots[*i].1 + 4.0));
        let seeks = l.media.as_ref().is_some_and(|m| m.can_seek);
        if let (Some(i), true) = (over, resp.clicked() || resp.secondary_clicked()) {
            if let Some(t) = l.press_line(i, resp.secondary_clicked()) {
                let _ = self.hub.media_tx.send(MediaCmd::Seek(t));
            }
            self.peek = (0.0, -9.0);
        }
        for (i, x) in l.lyrics.iter().enumerate() {
            let (y, half) = (row_y(i), spots[i].1);
            if y + half < area.top() || y - half > area.bottom() {
                continue;
            }
            let fade = (1.0 - ((y - area.center().y).abs() / (area.height() * 0.62)).powi(2)).clamp(0.0, 1.0);
            // Lines grow and light up as they come into place, instead of switching.
            let lit = if cur.is_some() { (1.0 - (i as f32 - at_line).abs()).clamp(0.0, 1.0) } else { 0.0 };
            let rest = if Some(i) == over { SHELL } else { DIM };
            let c: Color32 = egui::lerp(egui::Rgba::from(rest)..=egui::Rgba::from(accent), lit).into();
            let c = c.gamma_multiply(fade);
            let mut text: egui::Shape = egui::epaint::TextShape::new(pos2(0.0, -half), lay(x), c).with_override_text_color(c).into();
            text.transform(egui::emath::TSTransform::new(vec2(area.left(), y), 0.92 + 0.08 * lit));
            p.add(text);
        }
        // What a press does, or why the music stayed where it was.
        let app = l.media.as_ref().map_or("", |m| &m.app);
        let told = l.refused.filter(|t| t.elapsed().as_secs_f32() < 5.0).is_some();
        let hint = if told { format!("{} không cho tua nhạc", if app.is_empty() || app.len() > 16 { "App nhạc" } else { app }) } else if over.is_some() && over != cur { if seeks { "Bấm để nghe từ câu này" } else { "Bấm để lời nhảy tới đây" }.into() } else { String::new() };
        if !hint.is_empty() {
            let g = ui.fonts(|f| f.layout_no_wrap(hint, plain(11.0), if told { SHELL } else { GOLD }));
            let r = Rect::from_min_size(area.right_bottom() - g.size() - vec2(16.0, 6.0), g.size() + vec2(16.0, 6.0));
            ui.painter().rect_filled(r, 9, PANEL);
            ui.painter().galley(r.min + vec2(8.0, 3.0), g, SHELL);
        }
    }

    fn today(&mut self, ui: &mut Ui, now: f64) {
        fields(ui, &[200.0, 212.0], 16.0, |i, ui| if i == 0 { self.tasks(ui, now) } else { self.calendar(ui) });
    }

    fn tasks(&mut self, ui: &mut Ui, now: f64) {
        let today = Local::now().date_naive();
        let day = self.day.unwrap_or(today);
        let events = self.hub.lock().events.clone();
        let (signed, adding) = { let l = self.hub.lock(); (l.google.is_some() || l.bridge.is_some(), l.adding) };
        let wall = Local::now().naive_local();
        let r = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let hint = if signed && self.to_google { "Ví dụ: ngày, giờ, nội dung" } else { "Ví dụ: ngày, giờ, việc cần làm" };
            let r = input(ui, &mut self.task_in, hint, if signed { 156.0 } else { 184.0 });
            if signed && icon_button(ui, Icon::Calendar, 24.0, if self.to_google { "Đang gửi lên Google Calendar. Bấm để chỉ lưu thành việc" } else { "Đang lưu thành việc. Bấm để gửi lên Google Calendar" }, self.to_google).clicked() {
                self.to_google ^= true;
            }
            r
        }).inner;
        // Read after the field has taken this frame's letters: the last few can come together with Enter.
        let typed = task_text::parse(&self.task_in, wall, self.day);
        // Without a time there is nothing to put in a calendar, so it stays a task.
        let event = typed.start.filter(|_| signed && self.to_google).map(|s| (s, typed.end.unwrap_or(s + chrono::Duration::hours(1))));
        if entered(ui, &r) && !self.task_in.trim().is_empty() && !adding {
            match event {
                Some((s, e)) => self.hub.google_add(std::mem::take(&mut self.task_in), typed.title.clone(), s, e),
                None => {
                    self.data.tasks.push(Task { title: typed.title.clone(), due: typed.start, done: false, reminded: false });
                    self.task_in.clear();
                    self.touch(now);
                }
            }
            r.request_focus();
        }
        if adding {
            note(ui, "Đang gửi lên Google…");
        } else if let (Some((s, e)), false) = (event, self.task_in.trim().is_empty()) {
            // Says what Enter will do before anything leaves the machine.
            let day = match (s.date() - today).num_days() { 0 => "hôm nay".into(), 1 => "mai".into(), _ => format!("{} {}", net::weekday(s.date()), s.format("%d/%m")) };
            row(ui, &format!("Enter: lên Google {day}, {}-{}", s.format("%H:%M"), e.format("%H:%M")), plain(11.0), GREEN);
        } else if signed && self.to_google && !self.task_in.trim().is_empty() {
            note(ui, "Chưa có giờ nên sẽ lưu thành việc.");
        }
        ui.add_space(2.0);
        // Another day picked in the calendar shows only what falls on it.
        let mut order: Vec<usize> = (0..self.data.tasks.len()).filter(|&i| day == today || self.data.tasks[i].due.is_some_and(|d| d.date() == day)).collect();
        order.sort_by_key(|&i| { let t = &self.data.tasks[i]; (t.done, t.due.is_none(), t.due) });
        let (mut flip, mut drop, mut later) = (None, None, None);
        let list = ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if day != today {
                head(ui, &format!("{}, {}", net::weekday(day), day.format("%d/%m")));
            }
            let found: Vec<_> = events.iter().filter(|e| e.on(day)).collect();
            if day != today && found.is_empty() && order.is_empty() {
                note(ui, "Ngày này trống.");
            }
            for e in found {
                let over = e.end <= Local::now().naive_local();
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 20.0), if e.link.is_empty() { Sense::hover() } else { Sense::click() });
                ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(3.0, 3.0), vec2(3.0, 14.0)), 2, if over { RAISED } else { GREEN });
                let w = line(ui, r.right_center() - vec2(26.0, 0.0), Align2::RIGHT_CENTER, &if e.all_day { "cả ngày".into() } else { e.start.format("%H:%M").to_string() }, plain(11.0), if over { DIM } else { GREEN }, 60.0);
                line(ui, r.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, &e.title, plain(12.5), if over { DIM } else { SHELL }, r.width() - w - 48.0);
                let when = if e.all_day { "Cả ngày".to_string() } else { format!("{} đến {}", e.start.format("%H:%M"), e.end.format("%H:%M")) };
                let resp = resp.on_hover_text(format!("{}\n{when}{}{}", e.title, if e.place.is_empty() { String::new() } else { format!("\n{}", e.place) }, if e.link.is_empty() { "" } else { "\nBấm để mở trên Google" }));
                if resp.clicked() && e.link.starts_with("https://") {
                    let _ = open::that_detached(&e.link);
                }
            }
            for i in order {
                let t = &self.data.tasks[i];
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 22.0), Sense::click());
                if ui.clip_rect().contains_rect(r) {
                    self.perches.borrow_mut().push(r);
                }
                let late = t.late(wall);
                if late {
                    ui.painter().rect_filled(r.shrink2(vec2(0.0, 1.0)), 7, RED.gamma_multiply(0.16));
                }
                let c = r.left_center() + vec2(9.0, 0.0);
                ui.painter().circle_stroke(c, 6.0, Stroke::new(1.5_f32, if t.done { GREEN } else if resp.hovered() { GOLD } else if late { RED } else { DIM }));
                let k = ui.ctx().animate_bool_with_time_and_easing(ui.id().with(("done", i, t.title.len())), t.done, 0.25, ease);
                if k > 0.0 {
                    ui.painter().circle_filled(c, 3.4 * k, GREEN);
                }
                let mut right = r.right() - if late { 44.0 } else { 26.0 };
                if let Some(d) = t.due {
                    let day = match (d.date() - today).num_days() { 0 => String::new(), 1 => "mai ".into(), _ => d.format("%d/%m ").to_string() };
                    right -= line(ui, pos2(right, r.center().y), Align2::RIGHT_CENTER, &format!("{day}{}", d.format("%H:%M")), plain(11.0), if late { RED } else { GOLD }, 100.0) + 8.0;
                }
                let w = line(ui, r.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, &t.title, plain(12.5), if t.done { DIM } else { SHELL }, right - r.left() - 22.0);
                if k > 0.0 {
                    let a = r.left_center() + vec2(22.0, 1.0);
                    ui.painter().line_segment([a, a + vec2(w * k, 0.0)], Stroke::new(1.0_f32, DIM));
                }
                let x = Rect::from_center_size(r.right_center() - vec2(12.0, 0.0), Vec2::splat(22.0));
                if late {
                    let z = Rect::from_center_size(r.right_center() - vec2(32.0, 0.0), vec2(18.0, 22.0));
                    let zr = ui.interact(z, ui.id().with(("later", i)), Sense::click()).on_hover_text("Nhắc lại sau 15 phút");
                    icon(ui.painter(), z.center(), 5.6, Icon::Clock, if zr.hovered() { GOLD } else { DIM });
                    if zr.clicked() {
                        later = Some(i);
                    }
                }
                let xr = ui.interact(x, ui.id().with(("del", i)), Sense::click());
                if resp.hovered() || xr.hovered() {
                    icon(ui.painter(), x.center(), 7.0, Icon::Cross, if xr.hovered() { RED } else { DIM });
                }
                if xr.clicked() { drop = Some(i) } else if resp.clicked() { flip = Some(i) }
            }
        });
        self.keeps_wheel(&list);
        if let Some(i) = flip {
            self.data.tasks[i].done ^= true;
            if self.data.tasks[i].done {
                self.pet.delight(now);
            }
            self.touch(now);
        }
        if let Some(i) = later {
            self.data.tasks[i].snooze(wall);
            self.touch(now);
        }
        if let Some(i) = drop {
            self.data.tasks.remove(i);
            self.touch(now);
        }
    }

    fn calendar(&mut self, ui: &mut Ui) {
        let today = Local::now().date_naive();
        let first = month_start(self.month);
        ui.horizontal(|ui| {
            if ui.add(egui::Label::new(RichText::new(format!("Tháng {}, {}", first.month(), first.year())).font(strong(13.0))).sense(Sense::click())).on_hover_text("Về tháng này").clicked() {
                (self.month, self.day) = (0, None);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, Icon::Next, 22.0, "Tháng sau", false).clicked() { self.month = (self.month + 1).min(600) }
                if icon_button(ui, Icon::Prev, 22.0, "Tháng trước", false).clicked() { self.month = (self.month - 1).max(-600) }
            });
        });
        let area = ui.available_rect_before_wrap();
        let cell = vec2(area.width() / 7.0, (area.height() - 16.0) / weeks(self.month) as f32);
        for (i, d) in ["T2", "T3", "T4", "T5", "T6", "T7", "CN"].iter().enumerate() {
            line(ui, pos2(area.left() + cell.x * (i as f32 + 0.5), area.top() + 6.0), Align2::CENTER_CENTER, d, plain(11.0), if i == 6 { RED } else { DIM }, cell.x);
        }
        let events = self.hub.lock().events.clone();
        let start: NaiveDate = first - Days::new(first.weekday().num_days_from_monday() as u64);
        for k in 0..42u64 {
            let d = start + Days::new(k);
            if d.month() != first.month() {
                continue;
            }
            let c = area.min + vec2(cell.x * ((k % 7) as f32 + 0.5), 16.0 + cell.y * ((k / 7) as f32 + 0.5));
            let is_today = d == today;
            let hit = Rect::from_center_size(c, vec2(cell.x - 4.0, cell.y));
            let resp = ui.interact(hit, ui.id().with(d), Sense::click());
            let picked = ui.ctx().animate_bool_with_time(resp.id, self.day == Some(d), 0.15);
            if picked > 0.0 {
                ui.painter().rect_stroke(hit.shrink(1.0), 6, Stroke::new(1.3_f32, GOLD.gamma_multiply(picked)), egui::StrokeKind::Inside);
            } else if resp.hovered() && !is_today {
                ui.painter().rect_filled(hit, 6, PANEL);
            }
            if resp.clicked() {
                self.day = if is_today || self.day == Some(d) { None } else { Some(d) };
            }
            if is_today {
                ui.painter().rect_filled(Rect::from_center_size(c, vec2(cell.x - 4.0, cell.y)), 6, GOLD);
            }
            let l = lunar::from_solar(d);
            let (main, sub) = if is_today { (BLACK, BLACK) } else if k % 7 == 6 { (RED, DIM) } else { (SHELL, DIM) };
            line(ui, c - vec2(0.0, 4.5), Align2::CENTER_CENTER, &d.day().to_string(), strong(11.0), main, cell.x);
            let moon = if l.day == 1 { format!("{}/{}", l.day, l.month) } else { l.day.to_string() };
            line(ui, c + vec2(0.0, 6.0), Align2::CENTER_CENTER, &moon, plain(8.5), if l.day == 1 || l.day == 15 { if is_today { BLACK } else { GOLD } } else { sub }, cell.x);
            if self.data.tasks.iter().any(|t| !t.done && t.due.is_some_and(|x| x.date() == d)) {
                ui.painter().circle_filled(c + vec2(cell.x * 0.5 - 4.0, -cell.y * 0.5 + 5.0), 1.6, if is_today { BLACK } else { GOLD });
            }
            if events.iter().any(|e| e.on(d)) {
                ui.painter().circle_filled(c + vec2(-cell.x * 0.5 + 4.0, -cell.y * 0.5 + 5.0), 1.6, if is_today { BLACK } else { GREEN });
            }
        }
    }

    fn timer_tab(&mut self, ui: &mut Ui, now: f64) {
        fields(ui, &[112.0, 270.0], 20.0, |i, ui| {
            if i == 0 {
                let (r, resp) = ui.allocate_exact_size(vec2(112.0, 112.0), Sense::click());
                let (c, rad) = (r.center(), 52.0);
                let width = 5.0 + ui.ctx().animate_bool(resp.id, resp.hovered()) * 1.5;
                ui.painter().circle_stroke(c, rad, Stroke::new(width, PANEL));
                let (face, label, frac, col) = match &self.timer {
                    Some(t) => (t.face(now), match (t.mode, t.running()) { (_, false) => "Đang dừng", (Mode::Focus, _) => "Tập trung", (Mode::Break, _) => "Nghỉ", (Mode::Countdown, _) => "Đếm ngược", _ => "Bấm giờ" }, t.progress(now), if t.mode == Mode::Break { GREEN } else { GOLD }),
                    None => (format!("{:02}:00", self.set.focus_min), "Bấm để chạy", 0.0, GOLD),
                };
                let n = (frac * 72.0).ceil() as usize;
                if n > 0 {
                    let pts: Vec<_> = (0..=n).map(|k| { let a = (k as f32 / n as f32 * frac - 0.25) * std::f32::consts::TAU; c + vec2(a.cos(), a.sin()) * rad }).collect();
                    ui.painter().line(pts, Stroke::new(width, col));
                }
                line(ui, c - vec2(0.0, 5.0), Align2::CENTER_CENTER, &face, strong(if face.len() > 5 { 19.0 } else { 26.0 }), SHELL, 96.0);
                line(ui, c + vec2(0.0, 16.0), Align2::CENTER_CENTER, label, plain(11.0), DIM, 90.0);
                if resp.clicked() {
                    match &mut self.timer {
                        Some(t) => t.toggle(now),
                        None => self.timer = Some(Timer::start(Mode::Focus, self.set.focus_min as f64 * 60.0, now)),
                    }
                }
                return;
            }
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
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for m in [1, 3, 5, 10, 15, 30, 60] {
                    if ui.button(m.to_string()).on_hover_text(format!("Đếm ngược {m} phút")).clicked() {
                        self.timer = Some(Timer::start(Mode::Countdown, m as f64 * 60.0, now));
                    }
                }
                note(ui, "phút");
            });
            ui.add_space(6.0);
            let (r, _) = ui.allocate_exact_size(vec2(270.0, 44.0), Sense::hover());
            line(ui, r.left_top() + vec2(0.0, 12.0), Align2::LEFT_CENTER, &format!("{} phút", self.data.focus_today()), strong(14.0), SHELL, 90.0);
            line(ui, r.left_top() + vec2(0.0, 29.0), Align2::LEFT_CENTER, "tập trung hôm nay", plain(11.0), DIM, 110.0);
            let today = Local::now().date_naive();
            let week: Vec<(NaiveDate, u32)> = (0..7).rev().map(|n| today - Days::new(n)).map(|d| (d, self.data.focus.get(&d).copied().unwrap_or(0))).collect();
            let top = week.iter().map(|x| x.1).max().unwrap_or(0).max(60) as f32;
            for (k, (d, v)) in week.iter().enumerate() {
                let x = r.left() + 124.0 + k as f32 * 22.0;
                let h = (*v as f32 / top * 26.0).max(2.0);
                ui.painter().rect_filled(Rect::from_min_max(pos2(x - 7.0, r.top() + 30.0 - h), pos2(x + 7.0, r.top() + 30.0)), 2, if *d == today { GOLD } else { RAISED });
                line(ui, pos2(x, r.top() + 38.0), Align2::CENTER_CENTER, &net::weekday(*d), plain(9.5), DIM, 22.0);
            }
        });
    }

    fn shelf(&mut self, ui: &mut Ui, now: f64) {
        let over = ui.input(|i| !i.raw.hovered_files.is_empty());
        if self.data.shelf.is_empty() || over {
            let r = ui.available_rect_before_wrap().shrink(2.0);
            ui.painter().rect_stroke(r, 14, Stroke::new(1.5_f32, if over { GOLD } else { RAISED }), egui::StrokeKind::Inside);
            line(ui, r.center() - vec2(0.0, 10.0), Align2::CENTER_CENTER, if over { "Thả ra để cất lên kệ" } else { "Kéo file vào notch để cất tạm" }, strong(13.0), if over { GOLD } else { SHELL }, r.width());
            line(ui, r.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, "File gốc vẫn ở chỗ cũ, kệ chỉ nhớ đường dẫn.", plain(11.5), DIM, r.width() - 16.0);
            return;
        }
        let (mut drop, mut copy): (Option<usize>, Option<Vec<PathBuf>>) = (None, None);
        ui.horizontal(|ui| {
            note(ui, "Kéo ra ngoài, hoặc chép rồi Ctrl+V");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Dọn kệ").clicked() { drop = Some(usize::MAX) }
                if ui.button("Chép tất cả").clicked() { copy = Some(self.data.shelf.clone()) }
            });
        });
        let list = ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (i, f) in self.data.shelf.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 32.0), Sense::click_and_drag());
                ui.painter().rect_filled(r, 9, if resp.hovered() { RAISED } else { PANEL });
                // Asked once per file: a drive that is slow to answer must not hold up every frame.
                let ext = f.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_else(|| {
                    let dir = ui.ctx().data_mut(|d| *d.get_temp_mut_or_insert_with(egui::Id::new(("dir", f)), || f.is_dir()));
                    if dir { "MỤC".into() } else { "FILE".into() }
                });
                line(ui, r.left_center() + vec2(24.0, 0.0), Align2::CENTER_CENTER, &ext, strong(10.0), GOLD, 40.0);
                line(ui, r.left_top() + vec2(48.0, 10.5), Align2::LEFT_CENTER, &f.file_name().unwrap_or_default().to_string_lossy(), plain(12.5), SHELL, r.width() - 180.0);
                line(ui, r.left_top() + vec2(48.0, 23.0), Align2::LEFT_CENTER, &f.parent().unwrap_or(f).to_string_lossy(), plain(10.0), DIM, r.width() - 180.0);
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(6.0, 5.0))).id_salt(i).layout(Layout::right_to_left(Align::Center)));
                if icon_button(&mut c, Icon::Cross, 20.0, "Bỏ khỏi kệ", false).clicked() { drop = Some(i) }
                if c.button("Chép").clicked() { copy = Some(vec![f.clone()]) }
                if c.button("Mở").clicked() || resp.double_clicked() { let _ = open::that_detached(f); }
                if resp.drag_started() && f.exists() {
                    if !self.win.drag_out(f) {
                        self.hub.lock().toast(Toast::Info { title: "Chưa kéo ra được".into(), detail: "Bấm Chép rồi Ctrl+V nhé".into() });
                    }
                    ui.ctx().stop_dragging();
                }
            }
        });
        self.keeps_wheel(&list);
        if let Some(i) = drop {
            if i == usize::MAX { self.data.shelf.clear() } else { self.data.shelf.remove(i); }
            self.touch(now);
        }
        if let Some(files) = copy {
            let ok = platform::copy_files(&files);
            self.hub.lock().toast(Toast::Info { title: if ok { format!("Đã chép {} file", files.len()) } else { "Chưa chép được, thử lại".into() }, detail: String::new() });
        }
    }

    /// Keeps the client ID and secret found in pasted text or Google's file. True if there was anything.
    pub fn take_client(&mut self, text: &str) -> bool {
        let (id, secret) = google::client(text);
        let any = id.is_some() || secret.is_some();
        (self.section.0, self.more_google) = (Section::Calendar, true);
        self.client_note = if any { String::new() } else { "Chưa đúng. Client ID kết thúc bằng .apps.googleusercontent.com".into() };
        if let Some(id) = id {
            self.set.google_id = id;
        }
        if let Some(s) = secret {
            self.set.google_secret_sealed = store::seal_key(&s);
        }
        any
    }

    /// Remembers a list that has more to show than fits: over it the wheel scrolls until the end is
    /// reached, and only then changes tabs.
    fn keeps_wheel<T>(&mut self, out: &egui::scroll_area::ScrollAreaOutput<T>) {
        let (at, end) = (out.state.offset.y, out.content_size.y - out.inner_rect.height());
        if end > 1.0 {
            self.scrolls.push((out.inner_rect, at > 1.0, at < end - 1.0));
        }
    }

    /// Signing in to Google: first the person's own client ID and secret, then the browser.
    fn google_setting(&mut self, ui: &mut Ui) -> bool {
        let mut dirty = false;
        let (on, waiting, cals, mut say) = { let l = self.hub.lock(); (l.google.is_some(), l.google_waiting, l.google_cals, l.google_err.clone()) };
        let (has_id, has_secret) = (!self.set.google_id.is_empty(), !self.set.google_secret_sealed.is_empty());
        let mut bad = !say.is_empty();
        ui.horizontal(|ui| {
            if on {
                if ui.button("Đăng xuất").clicked() {
                    self.hub.google_stop();
                    self.set.google_token_sealed.clear();
                    dirty = true;
                }
            } else if waiting {
                note(ui, "Đang chờ trình duyệt…");
                if ui.button("Hủy").clicked() {
                    self.hub.google_stop();
                }
            } else if has_id && has_secret {
                if ui.add(egui::Button::new(RichText::new("Đăng nhập Google").color(BLACK)).fill(GOLD)).clicked() {
                    self.hub.google_sign_in(self.set.google_id.clone(), store::open_key(&self.set.google_secret_sealed).unwrap_or_default());
                }
                if icon_button(ui, Icon::Cross, 20.0, "Xóa Client ID và secret", false).clicked() {
                    self.set.google_id.clear();
                    self.set.google_secret_sealed.clear();
                    dirty = true;
                }
            } else {
                let r = ui.add(TextEdit::singleline(&mut self.client_in).password(has_id).hint_text(RichText::new(if has_id { "Giờ dán Client secret" } else { "Dán Client ID rồi Enter" }).color(DIM)).desired_width(160.0).margin(vec2(8.0, 3.0)));
                if r.lost_focus() && !self.client_in.trim().is_empty() {
                    let typed = std::mem::take(&mut self.client_in);
                    dirty |= self.take_client(&typed);
                }
                if ui.button("Tạo mã").on_hover_text("Mở Google Cloud trong trình duyệt").clicked() {
                    let _ = open::that_detached(google::CONSOLE);
                }
            }
        });
        if !self.client_note.is_empty() {
            (say, bad) = (self.client_note.clone(), true);
        } else if say.is_empty() {
            say = if on { format!("Đã nối {cals} lịch, cập nhật 5 giây một lần. Thêm sự kiện ở tab Hôm nay.") } else { if has_id && has_secret { "Bấm đăng nhập, rồi cho phép trong trình duyệt." } else { "Cần tạo mã riêng trên Google, mất vài phút: bấm Tạo mã, tải file JSON về, kéo vào đây." }.into() };
        }
        ui.label(RichText::new(&say).font(plain(11.5)).color(if bad { RED } else { DIM }));
        if say == google::NOT_ENABLED && ui.button("Bật").clicked() {
            let _ = open::that_detached(google::ENABLE);
        }
        dirty
    }

    /// One button to connect. Google's page opens, the person copies one link, and Vòm picks it up.
    fn calendar_setting(&mut self, ui: &mut Ui, now: f64) -> bool {
        let mut dirty = false;
        let n = self.set.calendars.len();
        let (waiting, signed) = { let l = self.hub.lock(); (l.link_wait, l.google.is_some() || !self.set.google_token_sealed.is_empty()) };
        if signed && n == 0 {
            return group(ui, "Google Calendar", |ui| self.google_setting(ui));
        }
        // The steps on Google's page need the room.
        if !self.hub.lock().bridge_wait {
            dirty |= group(ui, "Google Calendar", |ui| self.link_setting(ui, waiting, now));
        }
        if waiting {
            return dirty;
        }
        if !signed {
            dirty |= group(ui, "Thêm sự kiện từ Vòm", |ui| self.bridge_setting(ui));
        }
        // The other way needs an app of one's own at Google: worth it to few, so folded away.
        let l = self.hub.lock();
        let other = l.bridge.is_none() && !l.bridge_wait;
        drop(l);
        if other {
            dirty |= group(ui, "", |ui| fold(ui, &mut self.more_google, "Nâng cao: ứng dụng riêng") && self.google_setting(ui));
        }
        dirty
    }

    /// Adding events through a script in the person's own account: pasted once, then nothing to open again.
    fn bridge_setting(&mut self, ui: &mut Ui) -> bool {
        let mut dirty = false;
        let (on, waiting, busy, err) = { let l = self.hub.lock(); (l.bridge.is_some(), l.bridge_wait, l.bridge_busy, l.bridge_err.clone()) };
        let (mut copy, mut show) = (false, false);
        if on {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, GREEN);
                ui.label(RichText::new("Đã nối. Thêm lịch ở tab Hôm nay").font(plain(12.0)).color(GREEN));
            });
            if ui.button("Ngắt kết nối").on_hover_text("Muốn gỡ hẳn thì xóa cả dự án trên script.google.com").clicked() {
                self.hub.bridge_stop();
                self.set.script_url_sealed.clear();
                self.set.script_key_sealed.clear();
                dirty = true;
            }
        } else if waiting {
            ui.horizontal(|ui| {
                note(ui, if busy { "Đang thử link…" } else { "Đang chờ link…" });
                ui.add(egui::Spinner::new().size(12.0));
                copy = ui.button("Chép lại").on_hover_text("Chép lại đoạn mã để dán").clicked();
                show = ui.button("Mở trang").clicked();
                if ui.button("Hủy").clicked() {
                    self.hub.bridge_stop();
                }
            });
            steps(ui, &[
                "Trang vừa mở: xóa hết, Ctrl+V, Ctrl+S.",
                "Triển khai > Triển khai mới > Ứng dụng web.",
                "Quyền truy cập: Bất kỳ ai. Bấm Triển khai.",
                "Cho phép. Có cảnh báo: Nâng cao > Đi tới.",
                "Sao chép link Ứng dụng web. Vòm tự nối.",
            ]);
        } else {
            copy = ui.add(egui::Button::new(RichText::new("Bật thêm sự kiện").color(BLACK)).fill(GOLD)).clicked();
            show = copy;
            note(ui, "Cài một lần khoảng 5 phút. Vòm chép sẵn mã, chỉ việc dán.");
        }
        if copy {
            // One key for as long as it takes, so a script already pasted stays good.
            let key = store::open_key(&self.set.script_key_sealed).map_or_else(crate::bridge::new_key, Ok);
            match key {
                Ok(k) => {
                    if self.set.script_key_sealed.is_empty() {
                        self.set.script_key_sealed = store::seal_key(&k);
                        dirty = true;
                    }
                    let ok = platform::copy_text(&crate::bridge::script(&k));
                    self.hub.await_script(k);
                    if !ok {
                        self.hub.lock().bridge_err = "Chưa chép được mã. Bấm Chép lại.".into();
                    }
                }
                Err(e) => (show, self.hub.lock().bridge_err) = (false, e),
            }
        }
        if show {
            let _ = open::that_detached(crate::bridge::NEW);
        }
        if !err.is_empty() {
            ui.label(RichText::new(err).font(plain(11.0)).color(RED));
        }
        dirty
    }

    fn link_setting(&mut self, ui: &mut Ui, waiting: bool, now: f64) -> bool {
        let mut dirty = false;
        let n = self.set.calendars.len();
        let mut connect = false;
        if waiting {
            ui.horizontal(|ui| {
                note(ui, "Đang chờ link…");
                ui.spinner();
                if ui.button("Mở lại trang").clicked() {
                    connect = true;
                }
                if ui.button("Hủy").clicked() {
                    self.hub.lock().link_wait = false;
                    self.cal_note.clear();
                }
            });
            steps(ui, &["Trang vừa mở: bấm tên lịch ở cột trái.", "Tìm \"Địa chỉ bí mật ở định dạng iCal\".", "Bấm sao chép ở đó. Vòm tự nối."]);
            ui.horizontal(|ui| {
                note(ui, "Không tự nhận?");
                let r = ui.add(TextEdit::singleline(&mut self.cal_in).password(true).hint_text(RichText::new("Dán link vào đây rồi Enter").color(DIM)).desired_width(170.0).margin(vec2(8.0, 3.0)));
                if r.lost_focus() && !self.cal_in.trim().is_empty() {
                    match net::calendar_link(&std::mem::take(&mut self.cal_in)) {
                        Ok(u) => {
                            self.hub.lock().link_wait = false;
                            self.add_calendar(&u, now);
                        }
                        Err(e) => self.cal_note = e,
                    }
                }
            });
        } else if n == 0 {
            connect = ui.add(egui::Button::new(RichText::new("Kết nối Google Calendar").color(BLACK)).fill(GOLD)).clicked();
            note(ui, "Chỉ cần sao chép một link, không phải đăng nhập.");
        } else {
            let (text, c) = {
                let l = self.hub.lock();
                if l.events_loading && l.events.is_empty() {
                    ("Đang tải lịch…".to_string(), GOLD)
                } else if !l.events_err.is_empty() {
                    (l.events_err.clone(), RED)
                } else {
                    let soon = l.events.iter().filter(|e| e.end > Local::now().naive_local()).count();
                    (format!("Đã nối, {soon} sự kiện sắp tới"), GREEN)
                }
            };
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, c);
                ui.label(RichText::new(text).font(plain(12.0)).color(c));
            });
            ui.horizontal(|ui| {
                connect = ui.button("Nối thêm lịch").clicked();
                if ui.button("Ngắt kết nối").clicked() {
                    self.set.calendars.clear();
                    self.cal_note.clear();
                    self.sync_calendar(now);
                    dirty = true;
                }
            });
        }
        if connect {
            self.cal_note.clear();
            self.hub.await_link();
            let _ = open::that_detached("https://calendar.google.com/calendar/u/0/r/settings");
        }
        if !self.cal_note.is_empty() {
            ui.label(RichText::new(&self.cal_note).font(plain(11.0)).color(RED));
        }
        dirty
    }

    /// Press a tab to show or hide it, drag it sideways to move it.
    fn tab_picker(&mut self, ui: &mut Ui) -> bool {
        let n = self.set.tabs.len();
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        let w = area.width() / n as f32;
        let mut change = false;
        let mut lifted = None;
        for (i, (t, on)) in self.set.tabs.clone().into_iter().enumerate() {
            let id = ui.id().with(("pick", t));
            let slot = ui.ctx().animate_value_with_time(id.with("x"), i as f32 * w, 0.16);
            let mut r = Rect::from_min_size(area.min + vec2(slot + 2.0, 0.0), vec2(w - 4.0, 40.0));
            let resp = ui.interact(r, id, Sense::click_and_drag());
            if let Some(p) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                r = Rect::from_center_size(pos2(p.x.clamp(area.left() + w / 2.0, area.right() - w / 2.0), r.center().y), r.size());
                lifted = Some((t, r, on));
                let to = (((p.x - area.left()) / w).floor().max(0.0) as usize).min(n - 1);
                change |= self.set.move_tab(t, to);
            } else {
                chip(ui, r, t, on, resp.hovered());
            }
            if resp.clicked() {
                change |= self.set.flip_tab(t);
            }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, name_of(t)));
        }
        if let Some((t, r, on)) = lifted {
            chip(ui, r.expand(1.5), t, on, true);
        }
        change
    }

    fn settings(&mut self, ui: &mut Ui, now: f64) {
        let area = ui.available_rect_before_wrap();
        // Groups on the left, the chosen one on the right.
        const SIDE: f32 = 116.0;
        let h = (area.height() / Section::ALL.len() as f32).min(28.0);
        for (i, s) in Section::ALL.into_iter().enumerate() {
            let r = Rect::from_min_size(area.min + vec2(0.0, i as f32 * h), vec2(SIDE, h - 2.0));
            let id = egui::Id::new(("section", i));
            let resp = ui.interact(r, id, Sense::click());
            let on = self.section.0 == s;
            let k = ui.ctx().animate_bool_with_time(id, on, 0.15);
            ui.painter().rect_filled(r, 8, RAISED.gamma_multiply(k.max(if resp.hovered() { 0.5 } else { 0.0 })));
            let (sign, name) = s.face();
            let c = if on { GOLD } else if resp.hovered() { SHELL } else { DIM };
            icon(ui.painter(), r.left_center() + vec2(14.0, 0.0), 5.8, sign, c);
            line(ui, r.left_center() + vec2(27.0, 0.0), Align2::LEFT_CENTER, name, if on { strong(12.0) } else { plain(12.0) }, c, SIDE - 29.0);
            if resp.clicked() && !on {
                self.section = (s, now);
            }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, on, name));
        }
        let k = ease(((now - self.section.1) / 0.18) as f32);
        let r = Rect::from_min_max(area.min + vec2(SIDE + 12.0, 0.0), area.max).translate(vec2(0.0, 7.0 * (1.0 - k)));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r).id_salt(("settings", self.section.0 as usize)));
        c.multiply_opacity(k);
        let out = ScrollArea::vertical().auto_shrink(false).show(&mut c, |ui| {
            // Room for the scroll bar, so it never lies on a switch.
            ui.set_max_width(ui.available_width() - 8.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            match self.section.0 {
                Section::General => self.set_general(ui),
                Section::Tabs => self.set_tabs(ui, now),
                Section::Pet => self.set_pet(ui, now),
                Section::Music => self.set_music(ui),
                Section::Calendar => self.calendar_setting(ui, now),
                Section::Tasks => self.set_tasks(ui),
                Section::Notices => self.set_notices(ui),
                Section::About => self.set_about(ui, now),
            }
        });
        self.keeps_wheel(&out);
        if out.inner {
            self.set_dirty = true;
            self.push_prefs();
        }
    }

    fn set_general(&mut self, ui: &mut Ui) -> bool {
        let mut dirty = false;
        let s = &mut self.set;
        group(ui, "Mở và chuyển tab", |ui| {
            dirty |= switch(ui, &mut s.open_on_hover, "Rê chuột vào là mở");
            dirty |= switch(ui, &mut s.wheel_tabs, "Cuộn chuột để chuyển tab");
            note(ui, "Phím Alt+` cũng mở và giữ notch.");
        });
        group(ui, "Trên máy này", |ui| {
            if switch(ui, &mut s.autostart, "Chạy cùng Windows") {
                dirty = true;
                if !platform::set_autostart(s.autostart) {
                    s.autostart ^= true;
                    self.hub.lock().toast(Toast::Alarm { title: "Windows không cho đổi mục này".into(), detail: String::new() });
                }
            }
            dirty |= switch(ui, &mut s.hide_on_fullscreen, "Ẩn khi game, phim toàn màn hình");
            let screens = platform::monitors() as u32;
            if screens > 1 {
                let mut m = s.monitor as u32 + 1;
                dirty |= number(ui, "Hiện ở màn hình số", &mut m, 1..=screens, 1, "");
                s.monitor = m as usize - 1;
            }
        });
        dirty
    }

    fn set_tabs(&mut self, ui: &mut Ui, now: f64) -> bool {
        let mut dirty = group(ui, "Bấm để ẩn hiện, kéo để đổi chỗ", |ui| self.tab_picker(ui));
        let s = &mut self.set;
        group(ui, "Trong tab Nhà", |ui| {
            setting(ui, "Thời tiết ở", |ui| {
                let r = input(ui, &mut s.city, "Đà Nẵng", 110.0);
                if r.lost_focus() && r.ctx.input(|i| i.key_pressed(Key::Enter) || i.pointer.any_pressed()) {
                    dirty = true;
                    self.weather_at = Some(now);
                    self.hub.fetch_weather(s.city.clone());
                }
            });
            // Everything about water is here, and gone with its switch.
            dirty |= switch(ui, &mut s.water, "Uống nước");
            if s.water {
                dirty |= number(ui, "Mỗi ngày", &mut s.water_goal, 1..=16, 1, " ly");
                dirty |= timed(ui, "Nhắc uống", &mut s.water_every_min, 5..=240, 60);
            }
        });
        dirty
    }

    fn set_pet(&mut self, ui: &mut Ui, now: f64) -> bool {
        let mut dirty = false;
        group(ui, "Chọn pet", |ui| {
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let wide = (ui.available_width() - 8.0) / 2.0;
                for (kind, name, what) in [(PetKind::Dom, "Đóm", "Đèn lồng"), (PetKind::Cat, "Mây", "Mèo cam")] {
                    if pet_card(ui, self.set.pet_kind == kind, kind, name, what, wide, now) {
                        self.set.pet_kind = kind;
                        dirty = true;
                    }
                }
            });
            ui.add_space(3.0);
        });
        group(ui, "Hiện lúc nào", |ui| {
            for (w, t) in [(PetWhen::Open, "Khi mở notch"), (PetWhen::Always, "Luôn luôn"), (PetWhen::Never, "Không hiện")] {
                if pick(ui, self.set.pet == w, t) {
                    self.set.pet = w;
                    dirty = true;
                }
            }
        });
        if self.set.pet != PetWhen::Never {
            dirty |= group(ui, "Ghé chơi", |ui| switch(ui, &mut self.set.pet_visits, "Khoảng một tiếng ghé một lần"));
        }
        dirty
    }

    fn set_notices(&mut self, ui: &mut Ui) -> bool {
        let s = &mut self.set;
        group(ui, "Hiện trên notch khi", |ui| {
            let mut dirty = switch(ui, &mut s.popups, "Đổi âm lượng, độ sáng, sạc, tai nghe");
            dirty |= switch(ui, &mut s.downloads, "Tải file xong");
            dirty | switch(ui, &mut s.privacy_dots, "Micro, camera đang bật (chấm nhỏ)")
        })
    }

    fn set_music(&mut self, ui: &mut Ui) -> bool {
        let s = &mut self.set;
        let mut dirty = group(ui, "Khi notch thu nhỏ", |ui| {
            let mut dirty = switch(ui, &mut s.music_in_notch, "Hiện nhạc đang phát");
            if s.lyrics && s.music_in_notch {
                dirty |= switch(ui, &mut s.lyrics_in_notch, "Hiện câu đang hát");
            }
            dirty
        });
        dirty |= group(ui, "Lời bài hát", |ui| switch(ui, &mut s.lyrics, "Tìm lời trên LRCLIB"));
        dirty
    }

    fn set_tasks(&mut self, ui: &mut Ui) -> bool {
        let s = &mut self.set;
        let mut dirty = group(ui, "Việc cần làm", |ui| timed(ui, "Nhắc lại việc trễ", &mut s.nag_every_min, 5..=120, 15));
        dirty |= group(ui, "Hẹn giờ tập trung", |ui| {
            let a = number(ui, "Mỗi phiên", &mut s.focus_min, 1..=180, 5, " phút");
            a | number(ui, "Nghỉ giữa hai phiên", &mut s.break_min, 1..=60, 1, " phút")
        });
        dirty
    }

    fn set_about(&mut self, ui: &mut Ui, now: f64) -> bool {
        let dirty = group(ui, "Cập nhật", |ui| self.set_update(ui));
        if now - self.ram.1 > 2.0 {
            self.ram = (crate::platform::memory().0, now);
        }
        group(ui, "Vòm trên máy này", |ui| {
            note(ui, &format!("Vẽ bằng {}, đang dùng {:.0} MB RAM. Dữ liệu chỉ nằm trên máy này.", self.card, self.ram.0));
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
        dirty
    }

    fn set_update(&mut self, ui: &mut Ui) -> bool {
        let dirty = switch(ui, &mut self.set.auto_update, "Tự lên bản mới");
        let state = self.hub.lock().update.clone();
        let say = match &state {
            Update::Unknown => format!("Đang dùng bản {}.", short(update::VERSION)),
            Update::Busy => "Đang tìm bản mới…".into(),
            Update::Latest => format!("Bản {} là bản mới nhất.", short(update::VERSION)),
            Update::Ready(v) => format!("Bản {} đã tải xong, Vòm tự mở lại lúc rảnh.", short(v)),
            Update::Failed(e) => format!("Chưa cập nhật được. {e}"),
        };
        note(ui, &say);
        ui.horizontal(|ui| {
            match state {
                Update::Ready(_) => if ui.button("Mở lại ngay").clicked() { update::restart(); }
                Update::Busy => {}
                _ => if ui.button("Tìm bản mới").clicked() { self.hub.go(|h| update::check(&h)) }
            }
            if matches!(self.hub.lock().update, Update::Failed(_)) && ui.button("Trang tải").clicked() {
                let _ = open::that_detached(update::PAGE);
            }
        });
        dirty
    }
}
