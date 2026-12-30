//! Lacquerware: black ground, eggshell text, gold leaf for what's live, vermilion for what's urgent.
use egui::{epaint::CornerRadius, vec2, Align2, Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Mesh, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};
use std::sync::Arc;

pub const BLACK: Color32 = Color32::from_rgb(8, 7, 7);
pub const PANEL: Color32 = Color32::from_rgb(27, 23, 21);
pub const RAISED: Color32 = Color32::from_rgb(44, 38, 34);
pub const SHELL: Color32 = Color32::from_rgb(240, 232, 217);
pub const DIM: Color32 = Color32::from_rgb(184, 172, 156);
pub const GOLD: Color32 = Color32::from_rgb(224, 179, 84);
pub const RED: Color32 = Color32::from_rgb(232, 93, 62);
pub const GREEN: Color32 = Color32::from_rgb(126, 184, 160);

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}
pub fn plain(size: f32) -> FontId {
    FontId::proportional(size)
}

/// Fonts are mapped, not read: the pages belong to the file, are shared with every program using it,
/// and Windows can drop them at will. Reading them costs their full size twice, since egui copies.
fn read(paths: &[&str]) -> Option<FontData> {
    let file = paths.iter().find_map(|p| std::fs::File::open(p).ok())?;
    // Safety: installed fonts are locked by Windows while in use. The map lives as long as the app.
    let map = Box::leak(Box::new(unsafe { memmap2::Mmap::map(&file).ok()? }));
    Some(FontData::from_static(map))
}

pub fn install(ctx: &Context, cjk: bool) {
    let mut f = FontDefinitions::default();
    let mut body = vec![];
    let mut bold = vec![];
    let mut add = |name: &str, d: Option<FontData>, to: &mut [&mut Vec<String>]| {
        if let Some(d) = d {
            f.font_data.insert(name.into(), Arc::new(d));
            to.iter_mut().for_each(|t| t.push(name.into()));
        }
    };
    // One step heavier than usual: light letters on black look thinner than they are.
    add("ui", read(&["C:\\Windows\\Fonts\\seguisb.ttf", "C:\\Windows\\Fonts\\segoeui.ttf", "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"]), &mut [&mut body]);
    add("ui-bold", read(&["C:\\Windows\\Fonts\\segoeuib.ttf", "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf"]), &mut [&mut bold]);
    if cjk {
        // Tens of megabytes, so only once a song title needs them.
        add("jp", read(&["C:\\Windows\\Fonts\\YuGothR.ttc", "C:\\Windows\\Fonts\\msgothic.ttc"]), &mut [&mut body, &mut bold]);
        add("kr", read(&["C:\\Windows\\Fonts\\malgun.ttf"]), &mut [&mut body, &mut bold]);
        add("cn", read(&["C:\\Windows\\Fonts\\msyh.ttc"]), &mut [&mut body, &mut bold]);
    }
    let base = f.families[&FontFamily::Proportional].clone();
    body.extend(base.iter().cloned());
    bold.extend(body.iter().cloned());
    f.families.insert(FontFamily::Proportional, body);
    f.families.insert(FontFamily::Name("strong".into()), bold);
    ctx.set_fonts(f);
}

pub fn is_cjk(s: &str) -> bool {
    s.chars().any(|c| matches!(c as u32, 0x1100..=0x11FF | 0x3000..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF))
}

pub fn theme(ctx: &Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = vec2(6.0, 4.0);
        s.spacing.button_padding = vec2(8.0, 2.0);
        s.spacing.interact_size.y = 21.0;
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.text_styles.insert(egui::TextStyle::Body, plain(12.5));
        s.text_styles.insert(egui::TextStyle::Button, plain(12.0));
        s.text_styles.insert(egui::TextStyle::Small, plain(11.0));
        let v = &mut s.visuals;
        v.override_text_color = Some(SHELL);
        v.panel_fill = Color32::TRANSPARENT;
        v.extreme_bg_color = PANEL;
        v.selection.bg_fill = Color32::from_rgb(105, 80, 30);
        v.selection.stroke = Stroke::new(1.0_f32, GOLD);
        v.slider_trailing_fill = true;
        let r = CornerRadius::same(7);
        for (w, bg) in [(&mut v.widgets.noninteractive, PANEL), (&mut v.widgets.inactive, RAISED), (&mut v.widgets.hovered, Color32::from_rgb(62, 54, 47)), (&mut v.widgets.active, Color32::from_rgb(78, 67, 56)), (&mut v.widgets.open, RAISED)] {
            w.corner_radius = r;
            w.bg_fill = bg;
            w.weak_bg_fill = bg;
            w.bg_stroke = Stroke::NONE;
            w.expansion = 0.0;
        }
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(120, 100, 66));
    });
}

/// The notch silhouette: flush with the top edge, flaring out into it, round at the bottom.
/// Clockwise from the top left.
pub fn outline(cx: f32, w: f32, h: f32, flare: f32, r: f32) -> Vec<Pos2> {
    let (l, rt) = (cx - w / 2.0, cx + w / 2.0);
    let r = r.min(h / 2.0).min(w / 2.0);
    let flare = flare.min(h - r);
    let mut v = vec![];
    let mut arc = |c: Pos2, rad: f32, a: f32, b: f32| {
        for i in 0..=10 {
            let t = (a + (b - a) * i as f32 / 10.0).to_radians();
            v.push(c + vec2(t.cos(), t.sin()) * rad);
        }
    };
    arc(Pos2::new(rt + flare, flare), flare, 270.0, 180.0);
    arc(Pos2::new(rt - r, h - r), r, 0.0, 90.0);
    arc(Pos2::new(l + r, h - r), r, 90.0, 180.0);
    arc(Pos2::new(l - flare, flare), flare, 0.0, -90.0);
    v
}

/// The notch in one piece, every edge softened over one real pixel.
pub fn paint_notch(p: &egui::Painter, cx: f32, w: f32, h: f32, flare: f32, r: f32) {
    let v = outline(cx, w, h, flare, r);
    let (n, half) = (v.len(), 0.5 / p.ctx().pixels_per_point());
    let mut m = Mesh::default();
    for i in 0..n {
        let d = v[(i + 1).min(n - 1)] - v[i.saturating_sub(1)];
        let out = vec2(d.y, -d.x).normalized() * half;
        m.colored_vertex(v[i] - out, BLACK);
        m.colored_vertex(v[i] + out, Color32::TRANSPARENT);
    }
    let at = |i: usize, outer: u32| i as u32 * 2 + outer;
    for i in 1..n {
        m.add_triangle(at(i - 1, 0), at(i - 1, 1), at(i, 0));
        m.add_triangle(at(i - 1, 1), at(i, 0), at(i, 1));
    }
    // Left and right mirror each other, so the inside is a ladder of level rungs.
    for i in 1..n / 2 {
        let (a, b, c, d) = (at(i - 1, 0), at(n - i, 0), at(i, 0), at(n - 1 - i, 0));
        m.add_triangle(a, b, c);
        m.add_triangle(b, c, d);
    }
    p.add(m);
}

/// The cover's colour rising faintly from the bottom edge.
pub fn paint_glow(p: &egui::Painter, cx: f32, w: f32, h: f32, r: f32, color: Color32) {
    let (l, rt) = (cx - w / 2.0, cx + w / 2.0);
    let r = r.min(h / 2.0);
    let mut m = Mesh::default();
    let rows = 56;
    for i in 0..=rows {
        let y = h * i as f32 / rows as f32;
        // Follow the rounded bottom corners.
        let over = (y - (h - r)).max(0.0);
        let inset = r - (r * r - over * over).max(0.0).sqrt();
        let k = (i as f32 / rows as f32).powi(2);
        let c = color.gamma_multiply(k);
        m.colored_vertex(Pos2::new(l + inset, y), c);
        m.colored_vertex(Pos2::new(rt - inset, y), c);
        if i > 0 {
            let n = i as u32 * 2;
            m.add_triangle(n - 2, n - 1, n);
            m.add_triangle(n - 1, n, n + 1);
        }
    }
    p.add(m);
}

/// A switch with its label, the whole row clickable.
pub fn switch(ui: &mut Ui, on: &mut bool, text: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click());
    knob(ui, r, resp, on, text)
}

/// The sliding knob at the right end of `r`, with what it is for in the rest of the row.
pub fn knob(ui: &Ui, r: Rect, mut resp: Response, on: &mut bool, text: &str) -> bool {
    if resp.clicked() {
        *on ^= true;
        resp.mark_changed();
    }
    let k = ui.ctx().animate_bool_with_time(resp.id, *on, 0.15);
    let t = Rect::from_min_size(Pos2::new(r.right() - 27.0, r.center().y - 7.5), vec2(27.0, 15.0));
    let bg: Color32 = egui::lerp(egui::Rgba::from(if resp.hovered() { Color32::from_rgb(78, 67, 56) } else { RAISED })..=egui::Rgba::from(GOLD), k).into();
    ui.painter().rect_filled(t, 7, bg);
    ui.painter().circle_filled(Pos2::new(t.left() + 7.5 + 12.0 * k, t.center().y), 5.2, if *on { BLACK } else { DIM });
    line(ui, r.left_center(), Align2::LEFT_CENTER, text, plain(12.5), SHELL, t.left() - r.left() - 8.0);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, text));
    resp.changed()
}

/// One line of text cut with an ellipsis to fit `width`. Returns the width used.
pub fn line(ui: &Ui, pos: Pos2, align: Align2, text: &str, font: FontId, color: Color32, width: f32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(text.replace(['\n', '\r', '\t'], " "), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let g = ui.fonts(|f| f.layout_job(job));
    let r = align.anchor_size(pos, g.size());
    ui.painter().galley(r.min, g, color);
    r.width()
}

/// A line of a song for the closed notch, centred on x = 0: whole on one row if it fits in `room`, else on
/// two rows of about the same length.
pub fn verse(f: &egui::text::Fonts, text: &str, color: Color32, room: f32) -> Arc<egui::Galley> {
    let lay = |size: f32, width: f32, rows: usize| {
        let mut job = egui::text::LayoutJob::simple(text.replace(['\n', '\r', '\t'], " "), strong(size), color, width);
        job.halign = egui::Align::Center;
        job.wrap.max_rows = rows;
        f.layout_job(job)
    };
    let one = lay(13.5, f32::INFINITY, 1);
    let w = one.size().x;
    if w <= room {
        return one;
    }
    let even = lay(13.0, (w * 0.56).min(room), 3);
    if even.rows.len() <= 2 { even } else { lay(if w < room * 1.8 { 13.0 } else { 11.0 }, room, 2) }
}

/// `verse` centred on `pos` and left alone by the pixel grid, for text that moves.
pub fn drift(ui: &Ui, pos: Pos2, text: &str, color: Color32, room: f32) {
    let g = ui.fonts(|f| verse(f, text, color, room));
    ui.painter().galley(pos - vec2(0.0, g.size().y / 2.0), g, color);
}

/// A song's name and artist beside its cover, level with the cover's middle. A long name takes two rows,
/// and pointing at one that is longer still shows it whole.
pub fn song_name(ui: &mut Ui, title: &str, artist: &str, size: f32, height: f32) {
    let w = ui.available_width();
    let lay = |text: &str, font: FontId, color: Color32, rows: usize| {
        let mut job = egui::text::LayoutJob::simple(text.replace(['\n', '\r', '\t'], " "), font, color, w);
        (job.wrap.max_rows, job.wrap.break_anywhere) = (rows, rows == 1);
        ui.fonts(|f| f.layout_job(job))
    };
    let (a, b) = (lay(title, strong(size), SHELL, 2), lay(artist, plain(size - 1.5), DIM, 1));
    let a = if a.elided { lay(title, strong(size - 1.5), SHELL, 2) } else { a };
    let cut = a.elided || b.elided;
    let (r, resp) = ui.allocate_exact_size(vec2(w, height), Sense::hover());
    let y = r.center().y - (a.size().y + b.size().y + 1.0) / 2.0;
    let under = y + a.size().y + 1.0;
    ui.painter().galley(Pos2::new(r.left(), y), a, SHELL);
    ui.painter().galley(Pos2::new(r.left(), under), b, DIM);
    if cut {
        resp.on_hover_text(format!("{title}\n{artist}"));
    }
}

/// Truncated label that takes its own row.
pub fn row(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    let h = font.size * 1.4;
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    line(ui, r.left_center(), Align2::LEFT_CENTER, text, font, color, r.width());
    resp
}

pub fn bar(ui: &Ui, r: Rect, v: f32, color: Color32) {
    let rad = CornerRadius::same((r.height() / 2.0) as u8);
    ui.painter().rect_filled(r, rad, RAISED);
    let w = (r.width() * v.clamp(0.0, 1.0)).max(if v > 0.0 { r.height() } else { 0.0 });
    // Not snapped to whole pixels, or a slow bar would tick along instead of flowing.
    let fill = egui::epaint::RectShape::filled(Rect::from_min_size(r.min, vec2(w, r.height())), rad, color);
    ui.painter().add(fill.with_round_to_pixels(false));
}

/// Follows `to` instead of jumping: `rate` 20 covers most of the way in a tenth of a second. Settles exactly.
pub fn glide(ctx: &Context, id: egui::Id, to: f32, rate: f32) -> f32 {
    let dt = ctx.input(|i| i.stable_dt).min(0.034);
    let at = ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(to);
    let next = chase(at, to, rate, dt);
    ctx.data_mut(|d| d.insert_temp(id, next));
    if next != to {
        ctx.request_repaint();
    }
    next
}

/// Like `glide`, but it gathers speed and slows down like something with weight. Asked for a new place on
/// the way, it carries on from the speed it has, so key after key becomes one long movement.
pub fn swing(ctx: &Context, id: egui::Id, to: f32, rate: f32) -> f32 {
    let dt = ctx.input(|i| i.stable_dt).min(0.034);
    let (at, vel) = ctx.data(|d| d.get_temp::<(f32, f32)>(id)).unwrap_or((to, 0.0));
    let next = sway(at, vel, to, rate, dt);
    ctx.data_mut(|d| d.insert_temp(id, next));
    if next != (to, 0.0) {
        ctx.request_repaint();
    }
    next.0
}

/// A critically damped spring, solved exactly, so it lands the same at any frame rate and never overshoots
/// from rest.
fn sway(at: f32, vel: f32, to: f32, rate: f32, dt: f32) -> (f32, f32) {
    let off = at - to;
    let push = vel + rate * off;
    let fall = (-rate * dt).exp();
    let (off, vel) = ((off + push * dt) * fall, (vel - rate * push * dt) * fall);
    if off.abs() < 0.0006 && vel.abs() < 0.02 { (to, 0.0) } else { (to + off, vel) }
}

fn chase(at: f32, to: f32, rate: f32, dt: f32) -> f32 {
    if (to - at).abs() < 0.0008 { to } else { to + (at - to) * (-rate * dt).exp() }
}

/// A bar you can press or drag. Returns the new value while it is being moved, and whether it was let go.
pub fn drag_bar(ui: &mut Ui, name: &str, w: f32, v: f32, color: Color32) -> (Option<f32>, bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 18.0), Sense::click_and_drag());
    let id = ui.id().with(name);
    let at = resp.interact_pointer_pos().map(|p| ((p.x - r.left()) / r.width()).clamp(0.0, 1.0));
    let big = ui.ctx().animate_bool_with_time_and_easing(id.with("big"), resp.hovered() || at.is_some(), 0.14, ease);
    // Under the finger it keeps up within a frame or two; left alone it eases to wherever it should be.
    let v = swing(ui.ctx(), id.with("at"), at.unwrap_or(v).clamp(0.0, 1.0), if at.is_some() { 95.0 } else { 26.0 }).clamp(0.0, 1.0);
    let track = Rect::from_center_size(r.center(), vec2(w, 4.0 + 2.5 * big));
    bar(ui, track, v, color);
    if big > 0.0 {
        let c = Pos2::new((track.left() + w * v).clamp(track.left() + 3.0, track.right() - 3.0), track.center().y);
        ui.painter().circle_filled(c, 5.5 * big, SHELL);
    }
    (at, resp.drag_stopped() || resp.clicked())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Prev,
    Cross,
    Pin,
    Gear,
    Speaker,
    Mute,
    Home,
    Note,
    Check,
    Clock,
    Tray,
    Calendar,
    Lines,
    Eye,
    EyeOff,
    Ears,
    Bell,
    Info,
    Lantern,
}

pub fn icon(p: &egui::Painter, c: Pos2, s: f32, i: Icon, col: Color32) {
    let tri = |c: Pos2, d: f32| p.add(egui::Shape::convex_polygon(vec![c + vec2(-0.45 * d, -0.6) * s, c + vec2(0.6 * d, 0.0) * s, c + vec2(-0.45 * d, 0.6) * s], col, Stroke::NONE));
    let bar = |x: f32, w: f32, h: f32| p.rect_filled(Rect::from_center_size(c + vec2(x * s, 0.0), vec2(w * s, h * s)), CornerRadius::same(1), col);
    let st = Stroke::new((s * 0.2).max(1.3), col);
    let path = |pts: &[(f32, f32)], closed: bool| {
        let v = pts.iter().map(|&(x, y)| c + vec2(x, y) * s).collect();
        p.add(if closed { egui::Shape::closed_line(v, st) } else { egui::Shape::line(v, st) });
    };
    match i {
        Icon::Play => { tri(c, 1.0); }
        Icon::Pause => { bar(-0.3, 0.3, 1.2); bar(0.3, 0.3, 1.2); }
        Icon::Next => { tri(c - vec2(0.15 * s, 0.0), 1.0); bar(0.6, 0.2, 1.2); }
        Icon::Prev => { tri(c + vec2(0.15 * s, 0.0), -1.0); bar(-0.6, 0.2, 1.2); }
        Icon::Cross => {
            for d in [vec2(0.45, 0.45), vec2(0.45, -0.45)] {
                p.line_segment([c - d * s, c + d * s], st);
            }
        }
        Icon::Pin => {
            p.circle_filled(c - vec2(0.0, 0.25 * s), 0.38 * s, col);
            p.line_segment([c, c + vec2(0.0, 0.7 * s)], st);
        }
        Icon::Gear => {
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * s * 0.5, c + d * s * 0.85], Stroke::new(s * 0.28, col));
            }
            p.circle_stroke(c, s * 0.45, Stroke::new(s * 0.28, col));
        }
        Icon::Home => {
            path(&[(-0.85, 0.0), (0.0, -0.8), (0.85, 0.0)], false);
            path(&[(-0.6, -0.1), (-0.6, 0.75), (0.6, 0.75), (0.6, -0.1)], false);
        }
        Icon::Note => {
            p.circle_filled(c + vec2(-0.42, 0.55) * s, 0.3 * s, col);
            p.circle_filled(c + vec2(0.5, 0.38) * s, 0.3 * s, col);
            path(&[(-0.18, 0.55), (-0.18, -0.6), (0.74, -0.8), (0.74, 0.38)], false);
        }
        Icon::Check => {
            path(&[(-0.75, -0.65), (0.75, -0.65), (0.75, 0.75), (-0.75, 0.75)], true);
            path(&[(-0.38, 0.05), (-0.08, 0.35), (0.42, -0.25)], false);
        }
        Icon::Clock => {
            p.circle_stroke(c, 0.8 * s, st);
            path(&[(0.0, -0.42), (0.0, 0.05), (0.35, 0.22)], false);
        }
        Icon::Tray => {
            path(&[(-0.85, 0.1), (-0.85, 0.7), (0.85, 0.7), (0.85, 0.1)], false);
            path(&[(0.0, -0.8), (0.0, 0.25)], false);
            path(&[(-0.35, -0.08), (0.0, 0.27), (0.35, -0.08)], false);
        }
        Icon::Calendar => {
            path(&[(-0.75, -0.6), (0.75, -0.6), (0.75, 0.75), (-0.75, 0.75)], true);
            path(&[(-0.75, -0.15), (0.75, -0.15)], false);
            path(&[(-0.35, -0.9), (-0.35, -0.45)], false);
            path(&[(0.35, -0.9), (0.35, -0.45)], false);
        }
        Icon::Lines => {
            for (y, w) in [(-0.6, 0.45), (-0.05, 0.8), (0.5, 0.6)] {
                path(&[(-0.8, y), (-0.8 + 2.0 * w, y)], false);
            }
        }
        Icon::Eye | Icon::EyeOff => {
            let lid = |up: f32| (0..=8).map(|k| { let x = k as f32 / 4.0 - 1.0; (x * 0.95, up * 0.62 * (1.0 - x * x)) }).collect::<Vec<_>>();
            path(&lid(-1.0), false);
            path(&lid(1.0), false);
            p.circle_filled(c, 0.26 * s, col);
            if i == Icon::EyeOff {
                path(&[(-0.75, 0.75), (0.75, -0.75)], false);
            }
        }
        Icon::Ears => {
            p.line((0..=10).map(|k| { let a = std::f32::consts::PI * (1.0 + k as f32 / 10.0); c + vec2(a.cos() * 0.75, a.sin() * 0.8 + 0.1) * s }).collect(), st);
            for x in [-0.68, 0.68] {
                p.rect_filled(Rect::from_center_size(c + vec2(x, 0.42) * s, vec2(0.42, 0.7) * s), CornerRadius::same(1), col);
            }
        }
        Icon::Bell => {
            path(&[(-0.75, 0.45), (-0.5, 0.15), (-0.5, -0.25), (-0.3, -0.65), (0.0, -0.78), (0.3, -0.65), (0.5, -0.25), (0.5, 0.15), (0.75, 0.45)], true);
            p.circle_filled(c + vec2(0.0, 0.75) * s, 0.2 * s, col);
        }
        Icon::Info => {
            p.circle_stroke(c, 0.8 * s, st);
            p.circle_filled(c - vec2(0.0, 0.38 * s), 0.13 * s, col);
            path(&[(0.0, -0.05), (0.0, 0.42)], false);
        }
        Icon::Lantern => {
            path(&[(0.0, -0.95), (0.0, -0.6)], false);
            path(&[(-0.35, -0.6), (0.35, -0.6), (0.7, -0.2), (0.7, 0.15), (0.35, 0.5), (-0.35, 0.5), (-0.7, 0.15), (-0.7, -0.2)], true);
            path(&[(0.0, 0.5), (0.0, 0.95)], false);
        }
        Icon::Speaker | Icon::Mute => {
            p.rect_filled(Rect::from_center_size(c - vec2(0.5 * s, 0.0), vec2(0.35, 0.5) * s), CornerRadius::ZERO, col);
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-0.4, -0.25) * s, c + vec2(0.05, -0.65) * s, c + vec2(0.05, 0.65) * s, c + vec2(-0.4, 0.25) * s], col, Stroke::NONE));
            if i == Icon::Speaker {
                let arc = (-4..=4).map(|k| { let a = k as f32 * 0.22; c + vec2(a.cos(), a.sin()) * 0.55 * s }).collect();
                p.line(arc, st);
            } else {
                p.line_segment([c + vec2(0.3, -0.3) * s, c + vec2(0.8, 0.3) * s], st);
                p.line_segment([c + vec2(0.3, 0.3) * s, c + vec2(0.8, -0.3) * s], st);
            }
        }
    }
}

/// A battery as full as it is, in the right end of `r`, with a bolt before it while it charges.
pub fn battery(p: &egui::Painter, r: Rect, full: f32, plugged: bool, col: Color32) {
    let y = r.center().y;
    let body = Rect::from_center_size(Pos2::new(r.right() - 10.0, y), vec2(16.0, 9.0));
    p.rect_stroke(body, 2.5, Stroke::new(1.2_f32, col), egui::StrokeKind::Inside);
    p.rect_filled(Rect::from_center_size(Pos2::new(body.right() + 1.3, y), vec2(1.4, 3.6)), 0.7, col);
    let inner = body.shrink(2.3);
    p.rect_filled(Rect::from_min_size(inner.min, vec2(inner.width() * full.clamp(0.1, 1.0), inner.height())), 1.0, col);
    if plugged {
        let at = |x: f32, dy: f32| Pos2::new(body.left() - 5.0 + x, y + dy);
        p.add(egui::Shape::line(vec![at(1.3, -4.2), at(-1.6, 0.5), at(1.6, -0.5), at(-1.3, 4.2)], Stroke::new(1.4_f32, col)));
    }
}

pub fn icon_button(ui: &mut Ui, i: Icon, size: f32, name: &str, on: bool) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(r, CornerRadius::same((size * 0.3) as u8), RAISED);
    }
    icon(ui.painter(), r.center(), size * 0.27, i, if on { GOLD } else if resp.hovered() { SHELL } else { DIM });
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    resp.on_hover_text(name)
}

/// A liveable accent colour from cover art; gold when the cover is grey.
pub fn accent(img: &egui::ColorImage) -> Color32 {
    let (mut sum, mut weight) = ([0f32; 3], 0f32);
    for p in img.pixels.iter().step_by(37) {
        let c = [p.r() as f32, p.g() as f32, p.b() as f32];
        let (hi, lo) = (c.iter().cloned().fold(0.0, f32::max), c.iter().cloned().fold(255.0, f32::min));
        let w = ((hi - lo) / 255.0).powi(2);
        (0..3).for_each(|i| sum[i] += c[i] * w);
        weight += w;
    }
    if weight < 0.5 {
        return GOLD;
    }
    let c = sum.map(|x| x / weight);
    let hi = c.iter().cloned().fold(1.0, f32::max);
    // Bright enough to read on black.
    let c = c.map(|x| (x / hi * 225.0) * 0.8 + 45.0);
    Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8)
}

/// Fast start, soft landing.
pub fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bars_swing_smoothly() {
        for fps in [60.0f32, 165.0] {
            let (mut at, mut vel, mut peak, mut jolt) = (0.2f32, 0.0f32, 0.0f32, 0.0f32);
            // The volume key held down: two more each 33 ms, then let go.
            for i in 0..(1.2 * fps) as u32 {
                let t = i as f32 / fps;
                let to = 0.2 + 0.02 * ((t / 0.033).floor() + 1.0).min(15.0);
                let was = vel;
                (at, vel) = sway(at, vel, to, 24.0, 1.0 / fps);
                (peak, jolt) = (peak.max(at), jolt.max((vel - was).abs()));
            }
            assert!((at, vel) == (0.5, 0.0) && peak < 0.504, "{fps} {at} {vel} {peak}");
            assert!(jolt < 0.25, "speed changes gently: {fps} {jolt}");
        }
        let (mut a, mut b) = ((0.0, 0.0), (0.0, 0.0));
        (0..10).for_each(|_| a = sway(a.0, a.1, 1.0, 20.0, 0.01));
        (0..20).for_each(|_| b = sway(b.0, b.1, 1.0, 20.0, 0.005));
        assert!((a.0 - b.0).abs() < 1e-4);
    }
    #[test]
    fn chasing_is_smooth_at_any_frame_rate() {
        for fps in [30.0f32, 60.0, 144.0] {
            let (mut at, mut last, mut n) = (0.2f32, 1.0f32, 0);
            while at != 0.8 {
                let next = chase(at, 0.8, 18.0, 1.0 / fps);
                assert!(next > at && next <= 0.8 && next - at <= last + 0.0008, "never back, never past, never speeding up");
                (last, at, n) = (next - at, next, n + 1);
            }
            assert!((n as f32 / fps) < 0.45, "{fps} {n}");
        }
    }
}
