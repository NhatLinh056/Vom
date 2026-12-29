//! Đóm: a small lantern that hangs under the notch by a thread. Nothing is a canned animation;
//! it swings, stretches and settles because it is a weight on a springy string.
use super::style::*;
use egui::{pos2, vec2, Color32, Mesh, Painter, Pos2, Shape, Stroke, Vec2};
use std::f32::consts::TAU;

/// How far below the notch the pet can reach, and how far to each side.
pub const DROP: f32 = 66.0;
pub const REACH: f32 = 40.0;
const R: f32 = 13.5;
const THREAD: f32 = 17.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Calm,
    Music,
    /// Share of the session still to go: the lantern burns down with it.
    Focus(f32),
    Alarm,
    Asleep,
}

struct Spark {
    at: Pos2,
    vel: Vec2,
    life: f32,
}

pub struct Pet {
    pub pos: Pos2,
    vel: Vec2,
    /// 0 is tucked up behind the notch, 1 is hanging out in full.
    pub out: f32,
    tail: [(Pos2, Pos2); 4],
    look: Vec2,
    glow: f32,
    lids: f32,
    next_blink: f64,
    joy: f64,
    sparks: Vec<Spark>,
    hook: Pos2,
    seed: u32,
}

impl Default for Pet {
    fn default() -> Self {
        let p = pos2(0.0, -60.0);
        Self { pos: p, vel: Vec2::ZERO, out: 0.0, tail: [(p, p); 4], look: Vec2::ZERO, glow: 0.3, lids: 1.0, next_blink: 2.0, joy: -9.0, sparks: vec![], hook: p, seed: 7 }
    }
}

impl Pet {
    fn rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    pub fn delight(&mut self, now: f64) {
        self.joy = now + 1.6;
        let side = (self.rand() - 0.5) * 260.0;
        self.vel += vec2(side, -150.0);
        for _ in 0..9 {
            let (a, s) = (self.rand() * TAU, 35.0 + 60.0 * self.rand());
            self.sparks.push(Spark { at: self.pos, vel: vec2(a.cos(), a.sin() - 0.5) * s, life: 1.0 });
        }
    }

    /// Still enough that slow redraws won't show.
    pub fn resting(&self) -> bool {
        self.vel.length() < 3.0 && self.sparks.is_empty()
    }

    /// `hook` is where the thread leaves the notch.
    pub fn step(&mut self, dt: f32, now: f64, hook: Pos2, show: bool, mood: Mood, mouse: Option<Pos2>, held: Option<Pos2>) {
        let was = self.out;
        self.out = (self.out + if show { dt / 0.45 } else { -dt / 0.22 }).clamp(0.0, 1.0);
        let hook = hook - vec2(0.0, (1.0 - ease(self.out)) * (DROP + 6.0));
        if was == 0.0 {
            self.pos = hook + vec2(3.0, THREAD);
            self.vel = Vec2::ZERO;
            self.tail = [(self.pos, self.pos); 4];
        }
        // The notch carries it along; only part of each move is left behind as swing.
        let carried = if was == 0.0 { Vec2::ZERO } else { (hook - self.hook) * 0.8 };
        self.hook = hook;
        self.pos += carried;
        for (a, b) in &mut self.tail {
            *a += carried;
            *b += carried;
        }
        let t = now as f32;
        let steps = (dt / 0.002).ceil().max(1.0);
        let h = dt / steps;
        for i in 0..steps as u32 {
            if let Some(m) = held {
                let to = hook + (m - hook).clamp(vec2(-REACH + R, 4.0), vec2(REACH - R, DROP - R - 6.0));
                self.vel = (to - self.pos) * 24.0;
                self.pos += self.vel * h;
                continue;
            }
            let d = self.pos - hook;
            let len = d.length().max(0.5);
            let dir = d / len;
            let mut f = vec2(0.0, 900.0) - dir * (len - THREAD) * 210.0 - self.vel * 2.2 - dir * self.vel.dot(dir) * 9.0;
            // Leans into a cushion instead of swinging up against the notch.
            f.x -= (d.x.abs() - 7.0).max(0.0) * d.x.signum() * 420.0;
            let at = t + i as f32 * h;
            match mood {
                // A nod to each side per beat, a small hop on it.
                Mood::Music => f += vec2((at * TAU * 1.0).sin() * 105.0, -((at * TAU * 2.0).sin().max(0.0)).powi(6) * 520.0),
                Mood::Alarm => f += vec2((at * 62.0).sin() * 3800.0, 0.0),
                Mood::Asleep => f.x += (at * 0.9).sin() * 9.0,
                _ => f.x += (at * 1.3).sin() * 26.0 + (at * 0.37).sin() * 22.0,
            }
            self.vel += f * h;
            self.pos += self.vel * h;
        }
        // Stay inside the patch of window cut for it.
        let kept = pos2(self.pos.x.clamp(hook.x - REACH + R, hook.x + REACH - R), self.pos.y.clamp(hook.y + THREAD * 0.85, hook.y + DROP - R - 5.0));
        if kept.x != self.pos.x {
            self.vel.x = 0.0;
        }
        if kept.y != self.pos.y {
            self.vel.y = 0.0;
        }
        self.pos = kept;

        let foot = self.pos + self.turn(hook, vec2(0.0, R * 1.05));
        self.tail[0] = (foot, foot);
        for i in 1..4 {
            let (p, old) = self.tail[i];
            let next = p + (p - old) * 0.93 + vec2(0.0, 520.0) * dt * dt;
            self.tail[i] = (next, p);
        }
        for _ in 0..3 {
            for i in 1..4 {
                let a = self.tail[i - 1].0;
                let d = self.tail[i].0 - a;
                self.tail[i].0 = a + d / d.length().max(0.01) * 3.4;
            }
        }

        let near = mouse.map(|m| m - self.pos).filter(|d| d.length() < 420.0);
        let aim = near.map_or(vec2((t * 0.5).sin() * 0.5, 0.15), |d| d / d.length().max(24.0));
        let slow = |k: f32| 1.0 - (-dt * k).exp();
        self.look += (aim - self.look) * slow(9.0);
        let light = match mood {
            Mood::Calm => 0.78 + 0.05 * (t * 1.7).sin(),
            Mood::Music => 0.72 + 0.28 * (t * TAU * 2.0).sin().max(0.0),
            Mood::Focus(left) => 0.3 + 0.65 * left,
            Mood::Alarm => 0.65 + 0.35 * (t * 16.0).sin(),
            Mood::Asleep => 0.2 + 0.06 * (t * 1.4).sin(),
        };
        self.glow += (light - self.glow) * slow(7.0);
        let open = if mood == Mood::Asleep || (now > self.next_blink && now < self.next_blink + 0.11) { 0.0 } else { 1.0 };
        if now > self.next_blink + 0.11 {
            self.next_blink = now + 1.6 + 3.5 * self.rand() as f64;
        }
        self.lids += (open - self.lids) * slow(if mood == Mood::Asleep { 4.0 } else { 38.0 });
        for s in &mut self.sparks {
            s.vel = s.vel * (1.0 - 2.4 * dt) + vec2(0.0, 40.0) * dt;
            s.at += s.vel * dt;
            s.life -= dt * 1.25;
        }
        self.sparks.retain(|s| s.life > 0.0);
    }

    fn turn(&self, hook: Pos2, v: Vec2) -> Vec2 {
        let d = self.pos - hook;
        let l = d.length().max(1.0);
        let (s, c) = (-d.x / l, (d.y / l).max(0.2));
        vec2(v.x * c - v.y * s, v.x * s + v.y * c)
    }

    pub fn draw(&self, p: &Painter, hook: Pos2, now: f64) {
        if self.out <= 0.0 {
            return;
        }
        let hook = hook - vec2(0.0, (1.0 - ease(self.out)) * (DROP + 6.0));
        let joy = now < self.joy;
        // Thin when stretched, plump when squashed.
        let pull = (((self.pos - hook).length() - THREAD - 4.3) / 34.0).clamp(-0.16, 0.16);
        let at = |x: f32, y: f32| self.pos + self.turn(hook, vec2(x * (1.0 - pull), y * (1.0 + pull)) * R);
        let g = self.glow;
        let mix = |a: Color32, b: Color32, k: f32| -> Color32 { egui::lerp(egui::Rgba::from(a)..=egui::Rgba::from(b), k.clamp(0.0, 1.0)).into() };
        let heart = mix(Color32::from_rgb(120, 46, 34), Color32::from_rgb(255, 214, 128), g);
        let skin = mix(Color32::from_rgb(74, 24, 22), Color32::from_rgb(222, 74, 46), 0.25 + 0.75 * g);
        let ink = Color32::from_rgb(52, 18, 16);
        let brass = mix(Color32::from_rgb(120, 92, 44), GOLD, 0.4 + 0.6 * g);

        halo(p, self.pos, R * 2.1, Color32::from_rgb(255, 150, 70).gamma_multiply(0.34 * g * self.out));
        p.line_segment([hook, at(0.0, -1.0)], Stroke::new(1.3_f32, brass));
        let tail: Vec<Pos2> = self.tail.iter().map(|t| t.0).collect();
        p.add(Shape::line(tail.clone(), Stroke::new(2.6_f32, skin)));
        p.circle_filled(tail[1], 1.7, brass);

        let rim: Vec<Pos2> = (0..48).map(|i| i as f32 / 48.0 * TAU).map(|a| at(a.cos(), a.sin() * 0.86)).collect();
        let mut m = Mesh::default();
        m.colored_vertex(at(0.0, 0.18), heart);
        for (ring, k) in [(0.55, 0.42), (1.0, 1.0)] {
            for q in &rim {
                m.colored_vertex(self.pos + (*q - self.pos) * ring, mix(heart, skin, k));
            }
        }
        for i in 0..48u32 {
            let j = (i + 1) % 48;
            m.add_triangle(0, 1 + i, 1 + j);
            m.add_triangle(1 + i, 49 + i, 49 + j);
            m.add_triangle(1 + i, 49 + j, 1 + j);
        }
        p.add(m);
        p.add(Shape::closed_line(rim, Stroke::new(1.2_f32, skin)));
        for u in [-0.62f32, 0.62] {
            let rib = (0..=14).map(|i| (i as f32 / 14.0 - 0.5) * TAU * 0.5).map(|a| at(u * a.cos(), a.sin() * 0.86)).collect();
            p.add(Shape::line(rib, Stroke::new(1.0_f32, ink.gamma_multiply(0.28))));
        }
        for (y, w) in [(-0.9, 0.46), (0.9, 0.38)] {
            p.line_segment([at(-w, y), at(w, y)], Stroke::new(3.2_f32, brass));
        }

        let (lx, ly) = (self.look.x * 0.13, self.look.y * 0.1);
        for side in [-1.0f32, 1.0] {
            let c = (side * 0.35 + lx, -0.04 + ly);
            if joy {
                let arc = (0..=8).map(|i| std::f32::consts::PI * (1.0 + i as f32 / 8.0)).map(|a| at(c.0 + a.cos() * 0.15, c.1 + 0.06 + a.sin() * 0.17)).collect();
                p.add(Shape::line(arc, Stroke::new(1.7_f32, ink)));
            } else if self.lids < 0.25 {
                let arc = (0..=8).map(|i| std::f32::consts::PI * i as f32 / 8.0).map(|a| at(c.0 + a.cos() * 0.14, c.1 + a.sin() * 0.08)).collect();
                p.add(Shape::line(arc, Stroke::new(1.5_f32, ink)));
            } else {
                let eye = (0..18).map(|i| i as f32 / 18.0 * TAU).map(|a| at(c.0 + a.cos() * 0.125, c.1 + a.sin() * 0.19 * self.lids)).collect();
                p.add(Shape::convex_polygon(eye, ink, Stroke::NONE));
                p.circle_filled(at(c.0 + 0.04, c.1 - 0.08 * self.lids), 0.75, SHELL);
            }
            let cheek = at(side * 0.62 + lx * 0.6, 0.24 + ly);
            p.circle_filled(cheek, 1.9, Color32::from_rgb(255, 120, 96).gamma_multiply(0.5 * g));
        }
        let (mw, mh) = if joy { (0.13, 0.17) } else { (0.08, 0.07) };
        let mouth: Vec<Pos2> = (0..=8).map(|i| std::f32::consts::PI * i as f32 / 8.0).map(|a| at(lx + a.cos() * mw, 0.2 + ly + a.sin() * mh)).collect();
        p.add(if joy { Shape::convex_polygon(mouth, ink, Stroke::NONE) } else { Shape::line(mouth, Stroke::new(1.3_f32, ink)) });

        for s in &self.sparks {
            let k = s.life.min(1.0);
            p.circle_filled(s.at, 0.6 + 1.5 * k, mix(RED, GOLD, k).gamma_multiply(k));
        }
    }
}

fn halo(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(c, col);
    for (ring, k) in [(0.45, 0.62), (0.72, 0.22), (1.0, 0.0)] {
        for i in 0..36 {
            let a = i as f32 / 36.0 * TAU;
            m.colored_vertex(c + vec2(a.cos(), a.sin()) * r * ring, col.gamma_multiply(k));
        }
    }
    for i in 0..36u32 {
        let j = (i + 1) % 36;
        m.add_triangle(0, 1 + i, 1 + j);
        for b in [1, 37] {
            m.add_triangle(b + i, b + 36 + i, b + 36 + j);
            m.add_triangle(b + i, b + 36 + j, b + j);
        }
    }
    p.add(m);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(mood: Mood, dt: f32, secs: f32) -> (Pet, f32) {
        let mut p = Pet::default();
        let hook = pos2(200.0, 100.0);
        let mut far = 0.0f32;
        for i in 0..(secs / dt) as u32 {
            p.step(dt, (i as f32 * dt) as f64, hook, true, mood, None, None);
            if p.out == 1.0 {
                far = far.max((p.pos.x - hook.x).abs());
            }
        }
        (p, far)
    }
    #[test]
    fn hangs_still_and_stays_in_its_patch() {
        for dt in [1.0 / 240.0, 1.0 / 60.0, 0.05] {
            let (p, far) = run(Mood::Calm, dt, 12.0);
            assert!((p.pos.y - 100.0 - THREAD).abs() < 9.0 && far < 12.0, "{dt}: {:?} {far}", p.pos);
            for m in [Mood::Music, Mood::Alarm] {
                let (p, far) = run(m, dt, 8.0);
                assert!(p.pos.x.is_finite() && far > 2.0 && far < 17.0, "{m:?} {dt} {far}");
            }
        }
    }
    #[test]
    fn keeps_up_with_a_growing_panel() {
        let (mut p, _) = run(Mood::Calm, 1.0 / 60.0, 3.0);
        let mut hook = pos2(200.0, 100.0);
        for i in 0..14 {
            hook += vec2(9.0, 12.0);
            p.step(1.0 / 60.0, 3.0 + i as f64 / 60.0, hook, true, Mood::Calm, None, None);
            assert!(p.pos.y > hook.y + 5.0, "{:?} {hook:?}", p.pos);
        }
    }
    #[test]
    fn tucks_away() {
        let (mut p, _) = run(Mood::Calm, 1.0 / 60.0, 2.0);
        for i in 0..30 {
            p.step(1.0 / 60.0, 2.0 + i as f64 / 60.0, pos2(200.0, 100.0), false, Mood::Calm, None, None);
        }
        assert_eq!(p.out, 0.0);
        assert!(p.pos.y + R * 1.2 < 100.0, "{:?}", p.pos);
    }
}
