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
/// How long the hello lasts, and when in it the lantern catches light.
pub const HELLO: f32 = 6.5;
const LIT: f32 = 1.25;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Calm,
    Music,
    /// Share of the session still to go: the lantern burns down with it.
    Focus(f32),
    Alarm,
    Asleep,
}

/// A flight off the thread: past each stop in turn, then home.
struct Trip {
    began: f64,
    from: Pos2,
    stops: Vec<Pos2>,
    /// When it turned for home, early or not.
    back: Option<f64>,
    lit: f64,
}

/// Straight up from where it hangs, inside the panel. The window is only as wide as its bay below the
/// panel's edge, so it goes in and out through here.
const DOOR: Vec2 = vec2(0.0, -58.0);

/// Seconds from one stop to the next.
const LEG: f64 = 0.72;
/// How long an unasked-for appearance lasts, and how many kinds there are.
pub const VISIT: f64 = 4.2;
pub const VISITS: u32 = 4;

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
    hello: f64,
    /// Turn about the thread. Half way round, the face is at the back.
    spin: f32,
    sparks: Vec<Spark>,
    hook: Pos2,
    trip: Option<Trip>,
    /// 1 in flight, 0 on the thread, and in between for the moment of letting go or catching hold.
    free: f32,
    visit: (f64, u32),
    seed: u32,
}

impl Trip {
    /// A smooth curve through every stop, slowing a little at each.
    fn along(&self, now: f64) -> Pos2 {
        let t = ((now - self.began) / LEG).max(0.0) as f32;
        let i = (t as usize).min(self.stops.len() - 1);
        let u = (t - i as f32).clamp(0.0, 1.0);
        let u = 0.4 * u + 0.6 * u * u * (3.0 - 2.0 * u);
        let get = |k: i64| if k <= 0 { self.from } else { self.stops[(k as usize - 1).min(self.stops.len() - 1)] };
        let k = i as i64;
        let [a, b, c, d] = [get(k - 1), get(k), get(k + 1), get(k + 2)].map(|p| p.to_vec2());
        let (u2, u3) = (u * u, u * u * u);
        ((b * 2.0 + (c - a) * u + (a * 2.0 - b * 5.0 + c * 4.0 - d) * u2 + (b * 3.0 - a - c * 3.0 + d) * u3) * 0.5).to_pos2()
    }
}

impl Default for Pet {
    fn default() -> Self {
        let p = pos2(0.0, -60.0);
        Self { pos: p, vel: Vec2::ZERO, out: 0.0, tail: [(p, p); 4], look: Vec2::ZERO, glow: 0.3, lids: 1.0, next_blink: 2.0, joy: -9.0, hello: -99.0, spin: 0.0, sparks: vec![], hook: p, trip: None, free: 0.0, visit: (-99.0, 0), seed: 7 }
    }
}

impl Pet {
    /// So that no two days bring the same surprises.
    pub fn shuffle(&mut self, seed: u32) {
        self.seed ^= seed;
    }
    pub fn rand(&mut self) -> f32 {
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

    pub fn greet(&mut self, now: f64) {
        self.hello = now;
    }
    pub fn greeting(&self, now: f64) -> bool {
        now - self.hello < HELLO as f64
    }

    /// A short appearance nobody asked for: a look round, a wave, a twirl or a swing.
    pub fn drop_by(&mut self, now: f64, kind: u32) {
        self.visit = (now, kind % VISITS);
    }
    pub fn visiting(&self, now: f64) -> bool {
        now - self.visit.0 < VISIT
    }

    /// Lets go of the thread and floats past `stops`.
    pub fn wander(&mut self, now: f64, mut stops: Vec<Pos2>) {
        stops.insert(0, self.pos + DOOR);
        if self.trip.is_none() && self.out == 1.0 {
            self.trip = Some(Trip { began: now, from: self.pos, stops, back: None, lit: now });
        }
    }
    pub fn flying(&self) -> bool {
        self.trip.is_some()
    }
    /// Someone wants to get on with things.
    pub fn go_home(&mut self, now: f64) {
        if let Some(t) = &mut self.trip {
            t.back.get_or_insert(now);
        }
    }

    /// Still enough that slow redraws won't show.
    pub fn resting(&self) -> bool {
        self.trip.is_none() && self.vel.length() < 3.0 && self.sparks.is_empty()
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
        let rest = hook + vec2(0.0, THREAD + 4.3);
        // Closing the notch calls it back at once.
        if !show {
            self.go_home(now);
            if self.out == 0.0 {
                self.trip = None;
            }
        }
        if self.trip.as_ref().is_some_and(|t| t.back.is_none() && now - t.began > t.stops.len() as f64 * LEG) {
            self.go_home(now);
        }
        // Home again, or near enough after a while: take hold of the thread.
        if self.trip.as_ref().and_then(|t| t.back).is_some_and(|b| (self.pos - rest).length() < 3.0 && self.vel.length() < 60.0 || now - b > 2.0) {
            self.trip = None;
        }
        self.free = (self.free + if self.trip.is_some() { dt / 0.2 } else { -dt / 0.25 }).clamp(0.0, 1.0);
        // The notch carries it along; only part of each move is left behind as swing.
        let carried = if was == 0.0 || self.trip.is_some() { Vec2::ZERO } else { (hook - self.hook) * 0.8 };
        self.hook = hook;
        self.pos += carried;
        for (a, b) in &mut self.tail {
            *a += carried;
            *b += carried;
        }
        let t = now as f32;
        let hi = (now - self.hello) as f32;
        let hello = (0.0..HELLO).contains(&hi);
        if hello && hi >= LIT && hi - dt < LIT {
            self.delight(now);
            self.joy = now + 3.6;
        }
        let vi = (now - self.visit.0) as f32;
        let visit = Some(self.visit.1).filter(|_| (0.0..VISIT as f32).contains(&vi));
        // The twirl throws sparks as it starts, the swing begins with a push.
        let passes = |at: f32| vi >= at && vi - dt < at;
        if visit == Some(2) && passes(1.1) || visit == Some(1) && passes(0.9) {
            self.joy = now + 2.4;
        }
        if visit == Some(2) && passes(1.1) {
            self.delight(now);
        }
        if visit == Some(3) && passes(0.8) {
            self.vel += vec2(if self.seed % 2 == 0 { 230.0 } else { -230.0 }, -40.0);
        }
        self.spin = if visit == Some(2) { TAU * 2.0 * ease((vi - 1.1) / 1.5) } else if hello { TAU * 3.0 * (1.0 - (1.0 - ((hi - LIT) / 2.0).clamp(0.0, 1.0)).powi(3)) } else { 0.0 };
        let steps = (dt / 0.002).ceil().max(1.0);
        let h = dt / steps;
        for i in 0..steps as u32 {
            if let Some(m) = held {
                let to = hook + (m - hook).clamp(vec2(-REACH + R, 4.0), vec2(REACH - R, DROP - R - 6.0));
                self.vel = (to - self.pos) * 24.0;
                self.pos += self.vel * h;
                continue;
            }
            if let Some(trip) = &self.trip {
                // Drawn towards a point that runs along the path, so it cuts corners like something alive.
                let at = now + (i as f32 * h) as f64;
                let (to, pull) = match trip.back {
                    Some(b) => (if (self.pos.x - rest.x).abs() > 14.0 && self.pos.y < rest.y - 20.0 { rest + DOOR } else { rest }, 90.0 + 240.0 * ((at - b) as f32).min(1.0)),
                    None => (trip.along(at), 120.0),
                };
                let bob = vec2(0.0, (at as f32 * TAU * 1.5).sin() * 90.0) * if trip.back.is_some() { 0.0 } else { 1.0 };
                let f = (to - self.pos) * pull + bob - self.vel * 2.0 * pull.sqrt() * 0.85;
                self.vel += f * h;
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
                // Waves with its whole body once the twirl slows.
                _ if hello => f.x += (at * TAU * 0.95).sin() * 210.0 * ((hi - 2.6) / 0.5).clamp(0.0, 1.0) * ((HELLO - 0.6 - hi) / 0.8).clamp(0.0, 1.0),
                _ if visit == Some(1) => f.x += (at * TAU * 0.95).sin() * 210.0 * ((vi - 0.7) / 0.4).clamp(0.0, 1.0) * ((3.4 - vi) / 0.5).clamp(0.0, 1.0),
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
        let kept = if self.trip.is_some() { self.pos } else { kept };
        if kept.x != self.pos.x {
            self.vel.x = 0.0;
        }
        if kept.y != self.pos.y {
            self.vel.y = 0.0;
        }
        self.pos = kept;

        if let Some(t) = self.trip.as_mut().filter(|t| now - t.lit > 0.09) {
            // Embers mark where it has been.
            t.lit = now;
            let (a, b) = (self.rand() - 0.5, self.rand());
            self.sparks.push(Spark { at: self.pos + vec2(a * 10.0, 4.0), vel: vec2(a * 14.0, 4.0 + 10.0 * b), life: 0.55 + 0.25 * b });
        }
        let hook = self.held_from(hook);
        let foot = self.pos + self.turn(hook, vec2(0.0, R * 1.05 * self.size()));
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
                self.tail[i].0 = a + d / d.length().max(0.01) * 3.4 * self.size();
            }
        }

        let near = mouse.map(|m| m - self.pos).filter(|d| d.length() < 420.0);
        let aim = near.map_or(vec2((t * 0.5).sin() * 0.5, 0.15), |d| d / d.length().max(24.0));
        let slow = |k: f32| 1.0 - (-dt * k).exp();
        // In flight it watches where it is going; dropping by, it looks one way and then the other.
        let aim = if self.trip.is_some() { self.vel / self.vel.length().max(60.0) } else if visit == Some(0) { vec2(((vi - 0.6) * 2.1).sin().signum() * 1.1, 0.25) } else { aim };
        self.look += (aim - self.look) * slow(9.0);
        let light = match mood {
            _ if hello && hi < LIT => 0.0,
            _ if hello => 0.85 + 0.6 * (-(hi - LIT) * 2.5).exp(),
            Mood::Calm => 0.78 + 0.05 * (t * 1.7).sin(),
            Mood::Music => 0.72 + 0.28 * (t * TAU * 2.0).sin().max(0.0),
            Mood::Focus(left) => 0.3 + 0.65 * left,
            Mood::Alarm => 0.65 + 0.35 * (t * 16.0).sin(),
            Mood::Asleep => 0.2 + 0.06 * (t * 1.4).sin(),
        };
        self.glow += (light - self.glow) * slow(if hello && hi > LIT { 22.0 } else { 7.0 });
        let mood = if hello { if hi < LIT { Mood::Asleep } else { Mood::Calm } } else { mood };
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

    /// Where the thread pulls from. In flight there is none, and it leans the way it goes instead.
    fn held_from(&self, hook: Pos2) -> Pos2 {
        if self.free == 0.0 {
            return hook;
        }
        let lean = self.pos + vec2((self.vel.x * 0.05).clamp(-9.0, 9.0), -(THREAD + 4.3));
        hook.lerp(lean, self.free)
    }
    /// A little smaller in flight, to be in nobody's way.
    fn size(&self) -> f32 {
        (1.0 - 0.3 * self.free) * if self.free > 0.0 { 1.0 - self.free * (1.0 - self.out) } else { 1.0 }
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
        let (string, hook, size) = (hook, self.held_from(hook), self.size());
        let joy = now < self.joy;
        // Thin when stretched, plump when squashed.
        let pull = (((self.pos - hook).length() - THREAD - 4.3) / 34.0).clamp(-0.16, 0.16);
        let at = |x: f32, y: f32| self.pos + self.turn(hook, vec2(x * (1.0 - pull), y * (1.0 + pull)) * R * size);
        let g = self.glow.min(1.25);
        let mix = |a: Color32, b: Color32, k: f32| -> Color32 { egui::lerp(egui::Rgba::from(a)..=egui::Rgba::from(b), k.clamp(0.0, 1.0)).into() };
        let heart = mix(Color32::from_rgb(120, 46, 34), Color32::from_rgb(255, 214, 128), g);
        let skin = mix(Color32::from_rgb(74, 24, 22), Color32::from_rgb(222, 74, 46), 0.25 + 0.75 * g);
        let ink = Color32::from_rgb(52, 18, 16);
        let brass = mix(Color32::from_rgb(120, 92, 44), GOLD, 0.4 + 0.6 * g);

        halo(p, self.pos, R * 2.1 * size, Color32::from_rgb(255, 150, 70).gamma_multiply(0.34 * g * self.out));
        if self.free < 1.0 {
            p.line_segment([string, at(0.0, -1.0)], Stroke::new(1.3_f32, brass.gamma_multiply(1.0 - self.free)));
        }
        // The loop it hangs by, with nothing on it.
        if self.free > 0.0 {
            p.line_segment([at(0.0, -1.0), at(0.0, -1.35)], Stroke::new(1.3_f32, brass.gamma_multiply(self.free)));
        }
        let tail: Vec<Pos2> = self.tail.iter().map(|t| t.0).collect();
        p.add(Shape::line(tail.clone(), Stroke::new(2.6 * size, skin)));
        p.circle_filled(tail[1], 1.7 * size, brass);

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
        // The ribs and face ride round the paper; whatever is on the far side stays hidden.
        for k in 0..4 {
            let a = self.spin + (k as f32 + 0.5) * TAU / 4.0;
            if a.cos() > 0.05 || self.spin == 0.0 && k == 0 {
                let u = a.sin() * 0.88;
                let rib = (0..=14).map(|i| (i as f32 / 14.0 - 0.5) * TAU * 0.5).map(|a| at(u * a.cos(), a.sin() * 0.86)).collect();
                p.add(Shape::line(rib, Stroke::new(1.0_f32, ink.gamma_multiply(0.28))));
            }
        }
        for (y, w) in [(-0.9, 0.46), (0.9, 0.38)] {
            p.line_segment([at(-w, y), at(w, y)], Stroke::new(3.2 * size, brass));
        }

        let (lx, ly) = (self.look.x * 0.13 + self.spin.sin() * 0.8, self.look.y * 0.1);
        let wide = self.spin.cos();
        if wide > 0.15 {
            for side in [-1.0f32, 1.0] {
                let c = (side * 0.35 * wide + lx, -0.04 + ly);
                if joy {
                    let arc = (0..=8).map(|i| std::f32::consts::PI * (1.0 + i as f32 / 8.0)).map(|a| at(c.0 + a.cos() * 0.15 * wide, c.1 + 0.06 + a.sin() * 0.17)).collect();
                    p.add(Shape::line(arc, Stroke::new(1.7 * size, ink)));
                } else if self.lids < 0.25 {
                    let arc = (0..=8).map(|i| std::f32::consts::PI * i as f32 / 8.0).map(|a| at(c.0 + a.cos() * 0.14 * wide, c.1 + a.sin() * 0.08)).collect();
                    p.add(Shape::line(arc, Stroke::new(1.5 * size, ink)));
                } else {
                    let eye = (0..18).map(|i| i as f32 / 18.0 * TAU).map(|a| at(c.0 + a.cos() * 0.125 * wide, c.1 + a.sin() * 0.19 * self.lids)).collect();
                    p.add(Shape::convex_polygon(eye, ink, Stroke::NONE));
                    p.circle_filled(at(c.0 + 0.04, c.1 - 0.08 * self.lids), 0.75 * size, SHELL);
                }
                let cheek = at(side * 0.62 * wide + lx * 0.6, 0.24 + ly);
                p.circle_filled(cheek, 1.9 * size, Color32::from_rgb(255, 120, 96).gamma_multiply(0.5 * g));
            }
            let (mw, mh) = if joy { (0.13, 0.17) } else { (0.08, 0.07) };
            let mouth: Vec<Pos2> = (0..=8).map(|i| std::f32::consts::PI * i as f32 / 8.0).map(|a| at(lx + a.cos() * mw * wide, 0.2 + ly + a.sin() * mh)).collect();
            p.add(if joy { Shape::convex_polygon(mouth, ink, Stroke::NONE) } else { Shape::line(mouth, Stroke::new(1.3 * size, ink)) });
        }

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
    fn says_hello_once() {
        for dt in [1.0 / 144.0, 1.0 / 60.0, 0.05] {
            let mut p = Pet::default();
            p.greet(1.0);
            let (mut dark, mut bursts, mut had) = (1.0f32, 0, 0);
            for i in 0..(9.0 / dt) as u32 {
                let t = 1.0 + (i as f32 * dt) as f64;
                p.step(dt, t, pos2(200.0, 100.0), p.greeting(t), Mood::Calm, None, None);
                if (1.9..2.2).contains(&t) {
                    dark = dark.min(p.glow);
                }
                bursts += (p.sparks.len() > had) as u32;
                had = p.sparks.len();
                assert!((p.pos.x - 200.0).abs() <= REACH - R + 0.1);
            }
            assert!(dark < 0.1 && bursts == 1 && p.out == 0.0 && p.spin == 0.0, "{dt} {dark} {bursts} {} {}", p.out, p.spin);
        }
    }
    #[test]
    fn flies_past_every_stop_and_home() {
        let hook = pos2(400.0, 150.0);
        for dt in [1.0 / 165.0, 1.0 / 60.0, 0.05] {
            let mut p = Pet::default();
            let stops = vec![pos2(420.0, 30.0), pos2(200.0, 22.0), pos2(120.0, 70.0), pos2(180.0, 110.0)];
            let mut near = [f32::MAX; 4];
            let (mut far, mut last) = (0.0f32, p.pos);
            for i in 0..(9.0 / dt) as u32 {
                let t = (i as f32 * dt) as f64;
                if t >= 1.5 && t - (dt as f64) < 1.5 {
                    p.wander(t, stops.clone());
                    assert!(p.flying());
                    last = p.pos;
                }
                p.step(dt, t, hook, true, Mood::Calm, None, None);
                assert!(p.pos.y + R < hook.y || (p.pos.x - hook.x).abs() < REACH - R * 0.7, "cut off at the edge: {dt} {:?}", p.pos);
                near.iter_mut().zip(&stops).for_each(|(n, s)| *n = n.min((p.pos - *s).length()));
                if t > 1.5 {
                    far = far.max((p.pos - last).length() / dt);
                }
                last = p.pos;
            }
            assert!(near.iter().all(|n| *n < 26.0), "{dt} {near:?}");
            assert!(!p.flying() && p.free == 0.0 && (p.pos.x - hook.x).abs() < 12.0 && (p.pos.y - hook.y - THREAD).abs() < 9.0, "{dt} {:?}", p.pos);
            assert!(far < 1500.0, "never jumps: {dt} {far}");
        }
    }
    #[test]
    fn comes_when_called() {
        let hook = pos2(400.0, 150.0);
        let (dt, mut p) = (1.0 / 165.0, Pet::default());
        let mut go = |p: &mut Pet, from: f64, secs: f64, show: bool| (0..(secs / dt) as u32).for_each(|i| p.step(dt as f32, from + i as f64 * dt, hook, show, Mood::Calm, None, None));
        go(&mut p, 0.0, 1.0, true);
        p.wander(1.0, vec![pos2(100.0, 40.0); 6]);
        go(&mut p, 1.0, 1.5, true);
        p.go_home(2.5);
        go(&mut p, 2.5, 1.6, true);
        assert!(!p.flying(), "{:?}", p.pos);
        // The notch closes in the middle of a flight.
        p.wander(5.0, vec![pos2(100.0, 40.0); 6]);
        go(&mut p, 5.0, 1.5, true);
        go(&mut p, 6.5, 0.3, false);
        assert!(!p.flying() && p.out == 0.0);
    }
    #[test]
    fn drops_by_within_its_patch() {
        for kind in 0..VISITS {
            for dt in [1.0 / 165.0, 0.05] {
                let mut p = Pet::default();
                p.drop_by(1.0, kind);
                let mut out = 0.0f32;
                for i in 0..(7.0 / dt) as u32 {
                    let t = 1.0 + (i as f32 * dt) as f64;
                    p.step(dt, t, pos2(200.0, 7.0), p.visiting(t), Mood::Calm, None, None);
                    out = out.max(p.out);
                    assert!((p.pos.x - 200.0).abs() <= REACH - R + 0.1 && p.pos.y < 7.0 + DROP - R);
                }
                assert!(out == 1.0 && p.out == 0.0 && p.sparks.is_empty(), "{kind} {dt} {} {}", p.out, p.sparks.len());
            }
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
