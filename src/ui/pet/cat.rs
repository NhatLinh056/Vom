//! Mây: a chubby tabby who lives on a little plank hung from the notch. It walks, sits, lies down,
//! washes and plays. Every part is a soft blob worked out afresh for each frame, so it moves at the screen's
//! own pace and stays sharp at any size. Lengths are in cat units, about 14 points each; up is more, the plank is 0.
use super::*;
use std::cell::RefCell;

const BLUSH: Rgb = [1.0, 0.56, 0.52];
const PINK: Color32 = Color32::from_rgb(247, 166, 180);
const PUPIL: Color32 = Color32::from_rgb(38, 27, 30);
const NOSE: Color32 = Color32::from_rgb(238, 127, 146);
const MOUTH: Color32 = Color32::from_rgb(122, 47, 69);
const TONGUE: Color32 = Color32::from_rgb(255, 143, 160);
const WOOD: Color32 = Color32::from_rgb(214, 168, 116);
const ROPE: Color32 = Color32::from_rgb(196, 164, 120);
const CORAL: Color32 = Color32::from_rgb(240, 112, 96);

pub const ACTS: [Act; 13] = [Look, Wave, Yawn, Bounce, Sneeze, Hearts, Groom, Sing, Knead, Yarn, Butterfly, Pounce, Chase];
/// How long one of its scenes lasts.
pub const ACT: f64 = 6.4;
/// Points to a unit, how far down the plank hangs, and how far from its middle the cat may stand.
const S: f32 = 14.2;
const FLOOR: f32 = 35.0;
const RANGE: f32 = 23.0;
const PLANK: f32 = 36.0;
/// Its size beside the one these movements were first tried out at.
const K: f32 = S / 23.6;
/// Outline.
const W: f32 = 0.042;
/// One round of the legs: how far it goes, and how much of it each foot is down.
const STRIDE: f32 = 0.56;
const DUTY: f32 = 0.62;

type Rgb = [f32; 3];
const fn hex(c: u32) -> Rgb {
    [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}
const fn solid(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// The colours of the coat: the fur, its shadow, the legs behind, muzzle and paws, stripes, outline, and eyes.
struct Coat {
    base: Rgb,
    shade: Rgb,
    deep: Rgb,
    pale: Rgb,
    stripe: Rgb,
    ink: Color32,
    iris: [Color32; 2],
}
const GINGER: Coat = Coat { base: hex(0xf6b878), shade: hex(0xdf935a), deep: hex(0xc67d48), pale: hex(0xfff1dc), stripe: hex(0xc4692f), ink: solid(0x53301f), iris: [solid(0x6f9a35), solid(0xd3e27a)] };

/// Anything between two of itself.
trait Mix: Copy {
    fn mix(self, to: Self, k: f32) -> Self;
}
impl Mix for f32 {
    fn mix(self, to: f32, k: f32) -> f32 { self + (to - self) * k }
}
impl Mix for Vec2 {
    fn mix(self, to: Vec2, k: f32) -> Vec2 { self + (to - self) * k }
}
impl<T: Mix, const N: usize> Mix for [T; N] {
    fn mix(self, to: Self, k: f32) -> Self { std::array::from_fn(|i| self[i].mix(to[i], k)) }
}

macro_rules! posture {
    ($($(#[$m:meta])* $f:ident: $t:ty = $v:expr,)*) => {
        /// Where every part is, facing right.
        #[derive(Clone, Copy, Debug)]
        pub struct Q { $($(#[$m])* $f: $t,)* }
        impl Default for Q { fn default() -> Self { Self { $($f: $v,)* } } }
        impl Mix for Q { fn mix(self, to: Self, k: f32) -> Self { Self { $($f: self.$f.mix(to.$f, k),)* } } }
    };
}
posture! {
    /// Middle of the hind part and of the front, and how round each is.
    hip: Vec2 = vec2(-0.38, 0.70),
    chest: Vec2 = vec2(0.28, 0.71),
    round: [f32; 2] = [0.49, 0.45],
    belly: f32 = 0.0,
    head: Vec2 = vec2(0.50, 1.33),
    tilt: f32 = 0.0,
    /// How far the face is turned to the side, and bowed.
    turn: f32 = 0.55,
    nod: f32 = 0.0,
    /// Hind near, hind far, front near, front far; and how far each paw is tipped.
    feet: [Vec2; 4] = [vec2(-0.44, 0.0), vec2(-0.26, 0.0), vec2(0.34, 0.0), vec2(0.52, 0.0)],
    lift: [f32; 4] = [0.0; 4],
    /// Each joint's bend, from the root.
    tail: [f32; 7] = [2.40, -0.22, -0.28, -0.26, -0.10, 0.14, 0.32],
    /// The whole cat off the plank.
    up: f32 = 0.0,
    open: f32 = 1.0,
    joy: f32 = 0.0,
    look: Vec2 = Vec2::ZERO,
    pupil: f32 = 0.8,
    mouth: f32 = 0.0,
    tongue: f32 = 0.0,
    ears: [f32; 2] = [0.0; 2],
    squash: f32 = 0.0,
    phones: f32 = 0.0,
    /// Tail laid round in front.
    wrap: f32 = 0.0,
    /// A front paw up at the face, in front of it.
    over: f32 = 0.0,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Clip {
    Stand,
    Sit,
    Loaf,
    Sleep,
    Stretch,
    Wash,
    Greet,
    Knead,
    Sneeze,
    Bop,
    Bat,
    Crouch,
    Leap,
    Hop,
    Meow,
    Hang,
}

/// What it is doing at one moment of a scene: the posture, where on the plank (-1 to 1), and how fast it goes there.
#[derive(Clone, Copy)]
struct Cue {
    clip: Clip,
    goal: Option<f32>,
    pace: f32,
    joy: f32,
}

pub struct Cat {
    clip: Clip,
    since: f64,
    from: Q,
    base: Q,
    q: Q,
    /// Place on the plank in points from its middle, and which way it faces, turning in between.
    x: f32,
    face: f32,
    way: f32,
    /// How much it is walking, and where in the round of its legs it is.
    gait: f32,
    phase: f32,
    look: Vec2,
    lids: f32,
    joy: f32,
    /// The plank on its ropes: tipped, and pressed down.
    swing: (f32, f32),
    sag: (f32, f32),
    /// Fat on a spring.
    jelly: (f32, f32),
    /// In someone's hand, or falling from it.
    held: f32,
    fall: (f32, f32),
    hook: Pos2,
    /// What it does when nothing is asked of it, and until when.
    idle: (f64, Clip, f32),
    zed: f64,
    /// The last drawing: when, where, and what.
    film: RefCell<(f64, Pos2, Vec<Shape>)>,
}

impl Default for Cat {
    fn default() -> Self {
        Self { clip: Clip::Sit, since: -9.0, from: sit(0.0), base: sit(0.0), q: sit(0.0), x: 0.0, face: 1.0, way: 1.0, gait: 0.0, phase: 0.0, look: Vec2::ZERO, lids: 1.0, joy: 0.0, swing: (0.0, 0.0), sag: (0.0, 0.0), jelly: (0.0, 0.0), held: 0.0, fall: (0.0, 0.0), hook: pos2(0.0, 0.0), idle: (0.0, Clip::Sit, 0.0), zed: 0.0, film: RefCell::new((-9.0, pos2(0.0, 0.0), vec![])) }
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn ramp(x: f32, a: f32, b: f32) -> f32 {
    smooth((x - a) / (b - a))
}
fn turned(v: Vec2, a: f32) -> Vec2 {
    let (s, c) = a.sin_cos();
    vec2(v.x * c - v.y * s, v.x * s + v.y * c)
}
fn wave(t: f32) -> f32 {
    (t * TAU).sin()
}

// ---------- postures ----------

fn sway(q: &mut Q, t: f32, much: f32) {
    for (i, a) in q.tail.iter_mut().enumerate() {
        *a += much * (0.08 + 0.026 * i as f32) * wave(t / 1.9 - 0.08 * i as f32);
    }
}
fn breathe(q: &mut Q, t: f32, every: f32) {
    let b = wave(t / every);
    q.round = [q.round[0] * (1.0 + 0.012 * b), q.round[1] * (1.0 + 0.018 * b)];
    q.chest.y += 0.008 * b;
    q.head.y += 0.014 * wave(t / every - 0.11);
}
fn stand(t: f32) -> Q {
    let mut q = Q::default();
    breathe(&mut q, t, 2.6);
    sway(&mut q, t, 1.0);
    q
}
fn sit(t: f32) -> Q {
    let mut q = Q { hip: vec2(-0.20, 0.50), chest: vec2(0.10, 0.80), round: [0.50, 0.41], head: vec2(0.20, 1.40), turn: 0.35, feet: [vec2(-0.02, 0.0), vec2(0.18, 0.0), vec2(0.27, 0.0), vec2(0.44, 0.0)], tail: [2.62, -0.30, -0.38, -0.42, -0.34, -0.20, 0.10], ..Q::default() };
    breathe(&mut q, t, 2.8);
    sway(&mut q, t * 0.8, 0.8);
    q
}
fn loaf(t: f32) -> Q {
    let mut q = Q { hip: vec2(-0.32, 0.46), chest: vec2(0.24, 0.45), round: [0.46, 0.42], head: vec2(0.42, 1.00), turn: 0.4, feet: [vec2(-0.34, 0.0), vec2(-0.18, 0.0), vec2(0.36, 0.0), vec2(0.50, 0.0)], tail: [3.02, -0.10, -0.22, -0.42, -0.55, -0.55, -0.40], ..Q::default() };
    breathe(&mut q, t, 3.2);
    sway(&mut q, t * 0.6, 0.6);
    q
}
fn sleep(t: f32) -> Q {
    let mut q = Q { hip: vec2(-0.30, 0.45), chest: vec2(0.20, 0.40), head: vec2(0.44, 0.66), tilt: -0.10, nod: -0.6, open: 0.0, tail: [2.95, 1.05, 0.85, 0.72, 0.42, 0.12, -0.05], wrap: 1.0, ears: [0.15; 2], ..loaf(0.0) };
    let b = wave(t / 4.0);
    q.round = [0.47 * (1.0 + 0.030 * b), 0.42 * (1.0 + 0.022 * b)];
    q.head.y += 0.018 * wave(t / 4.0 - 0.1);
    q
}
/// Down in front, up behind, and a yawn with it; then the other way, up on its toes.
fn stretch(t: f32) -> Q {
    let (low, mut q) = (ramp(t, 0.0, 0.7) * (1.0 - ramp(t, 1.7, 2.4)), stand(t));
    let bow = Q { hip: vec2(-0.40, 0.80), chest: vec2(0.26, 0.47), head: vec2(0.56, 0.90), tilt: 0.16, nod: 0.6, feet: [vec2(-0.46, 0.0), vec2(-0.30, 0.0), vec2(0.62, 0.0), vec2(0.78, 0.0)], tail: [2.10, -0.10, -0.20, -0.30, -0.35, -0.20, 0.30], open: 0.0, ears: [0.45; 2], ..q };
    q = q.mix(bow, low);
    q.mouth = 1.0 * ramp(t, 0.6, 1.0) * (1.0 - ramp(t, 1.6, 2.0));
    q.open = 1.0 - ramp(t, 0.15, 0.4) * (1.0 - ramp(t, 2.0, 2.4));
    q.feet[2].x += 0.03 * low * wave(t * 1.3);
    q
}
/// A lick at the paw, and then the paw round behind the ear.
fn wash(t: f32) -> Q {
    let mut q = sit(t);
    let lick = wave(t * 2.4);
    let over = ramp((t / 3.4).fract() * 3.4, 1.5, 1.9) * (1.0 - ramp((t / 3.4).fract() * 3.4, 3.0, 3.4));
    let rub = wave(t * 1.9);
    q.feet[2] = vec2(0.44 + 0.02 * lick, 0.70 + 0.04 * lick).mix(vec2(0.66 - 0.05 * rub, 1.06 + 0.14 * rub), over);
    q.lift[2] = -1.6;
    q.over = 1.0;
    q.head += vec2(0.06, -0.13);
    q.tongue = (0.6 + 0.4 * lick) * (1.0 - over);
    q.open = 0.0;
    q.tilt = -0.10 - 0.03 * lick + over * (-0.10 + 0.05 * rub);
    q.nod = -0.5 + 0.25 * lick * (1.0 - over);
    q.turn = 0.6;
    q.ears[1] = over * (0.35 + 0.35 * rub);
    q
}
fn greet(t: f32) -> Q {
    let mut q = sit(t);
    let w = wave(t * 1.7);
    q.feet[2] = vec2(0.86 + 0.06 * w, 0.74 + 0.03 * w);
    q.lift[2] = -1.2 - 0.45 * w;
    q.head += vec2(-0.05, 0.02);
    q.tilt = 0.09 + 0.03 * w;
    q.mouth = 0.6;
    q.joy = 1.0;
    q.turn = 0.1;
    q
}
fn knead(t: f32) -> Q {
    let mut q = Q { hip: vec2(-0.34, 0.58), chest: vec2(0.26, 0.62), head: vec2(0.46, 1.20), nod: -0.35, open: 0.0, joy: 1.0, ..stand(t) };
    let k = wave(t * 1.15);
    q.feet[2] = vec2(0.36, 0.17 * k.max(0.0));
    q.feet[3] = vec2(0.56, 0.17 * (-k).max(0.0));
    q.lift[2] = 0.5 * k.max(0.0);
    q.lift[3] = 0.5 * (-k).max(0.0);
    q.tilt = 0.05 * k;
    q.chest.x += 0.02 * k;
    q
}
/// Drawing breath, further and further back, and out it comes.
fn sneeze(t: f32) -> Q {
    let mut q = sit(t);
    let back = ramp(t, 0.1, 0.9) * (1.0 - ramp(t, 1.0, 1.13));
    let out = ramp(t, 1.0, 1.13) * (1.0 - ramp(t, 1.25, 1.7));
    q.head += vec2(-0.08, 0.06) * back + vec2(0.16, -0.24) * out;
    q.tilt = 0.14 * back - 0.16 * out;
    q.nod = 0.8 * back - 0.8 * out;
    q.mouth = 0.45 * back * (0.7 + 0.3 * wave(t * 3.0)) + 0.6 * out;
    q.open = 1.0 - ramp(t, 0.3, 0.8) * (1.0 - ramp(t, 1.5, 1.8));
    q.ears = [0.9 * out + 0.3 * back; 2];
    q.squash = 0.16 * out;
    let shake = ramp(t, 1.8, 1.95) * (1.0 - ramp(t, 2.3, 2.5));
    q.tilt += 0.10 * shake * wave(t * 7.0);
    q
}
fn bop(t: f32) -> Q {
    let mut q = sit(t);
    let (beat, side) = (wave(t * 2.0 + 0.25), wave(t));
    q.head += vec2(0.035 * side, 0.035 * beat);
    q.tilt = 0.10 * side;
    q.chest.y += 0.018 * beat;
    q.feet[2].y = 0.05 * (-beat).max(0.0);
    q.joy = 1.0;
    q.turn = 0.2;
    q.phones = 1.0;
    q
}
fn bat(t: f32) -> Q {
    let mut q = crouch(0.0).mix(stand(t), 0.45);
    let u = (t * 1.25).fract();
    let hit = ramp(u, 0.35, 0.5) * (1.0 - ramp(u, 0.6, 0.85));
    q.feet[2] = vec2(0.40 + 0.50 * hit, 0.10 + 0.30 * ramp(u, 0.1, 0.35) * (1.0 - ramp(u, 0.45, 0.62)));
    q.lift[2] = -0.7 * hit;
    q.head += vec2(0.05 * hit, -0.05);
    q.pupil = 1.0;
    sway(&mut q, t * 1.6, 0.8);
    q
}
/// Down on its elbows with its behind in the air, wiggling.
fn crouch(t: f32) -> Q {
    let w = wave(t * 3.1) * ramp(t, 0.35, 0.7);
    let mut q = Q { hip: vec2(-0.40 + 0.035 * w, 0.70), chest: vec2(0.26, 0.50), round: [0.47, 0.43], head: vec2(0.52, 0.93), feet: [vec2(-0.46, 0.0), vec2(-0.28, 0.0), vec2(0.48, 0.0), vec2(0.64, 0.0)], tail: [2.55 + 0.22 * w, 0.02, -0.10, -0.20, -0.26, -0.20, 0.10], pupil: 1.0, ears: [0.12; 2], ..Q::default() };
    q.tilt = -0.02 * w;
    q
}
fn leap(t: f32) -> Q {
    let (u, down) = ((t / 0.5).clamp(0.0, 1.0), ramp(t, 0.44, 0.56) * (1.0 - ramp(t, 0.7, 1.0)));
    let air = 4.0 * u * (1.0 - u);
    let mut q = stand(t);
    q.up = 0.42 * air;
    q.hip += vec2(-0.05, 0.05 - 0.12 * u) * air.min(1.0);
    q.chest += vec2(0.08, 0.10 * (0.5 - u)) * air;
    q.head += vec2(0.12, 0.10 * (0.5 - u)) * air;
    q.feet = [vec2(-0.44 - 0.30 * air, 0.10 * air), vec2(-0.26 - 0.32 * air, 0.12 * air), vec2(0.34 + 0.36 * air, 0.20 * air), vec2(0.52 + 0.36 * air, 0.22 * air)];
    q.lift = [0.9 * air, 0.9 * air, -0.6 * air, -0.6 * air];
    q.pupil = 1.0;
    let land = crouch(0.0);
    q.mix(land, down)
}
/// Gathers itself, up, and down with a wobble. Once a second.
fn hop(t: f32) -> Q {
    let t = t.rem_euclid(1.0);
    let (dip, u) = (ramp(t, 0.0, 0.18) * (1.0 - ramp(t, 0.18, 0.28)) + ramp(t, 0.62, 0.70) * (1.0 - ramp(t, 0.72, 0.95)), ((t - 0.22) / 0.42).clamp(0.0, 1.0));
    let air = 4.0 * u * (1.0 - u);
    let mut q = stand(0.0);
    q.up = 0.36 * air;
    q.hip.y -= 0.13 * dip;
    q.chest.y -= 0.14 * dip;
    q.head.y -= 0.22 * dip;
    q.round = [q.round[0] * (1.0 + 0.05 * dip), q.round[1] * (1.0 + 0.05 * dip)];
    q.feet = [vec2(-0.44 - 0.12 * air, 0.06 * air), vec2(-0.26 - 0.12 * air, 0.06 * air), vec2(0.34 + 0.12 * air, 0.10 * air), vec2(0.52 + 0.12 * air, 0.10 * air)];
    q.lift = [0.5 * air, 0.5 * air, -0.4 * air, -0.4 * air];
    q.joy = 1.0;
    q.mouth = 0.6 * air;
    q.ears = [0.35 * (1.0 - u) * air; 2];
    q
}
fn meow(t: f32) -> Q {
    let mut q = hop(t * 1.1);
    let m = (t * 2.2).fract();
    q.mouth = ramp(m, 0.0, 0.15) * (1.0 - ramp(m, 0.5, 0.8));
    q.joy = 0.0;
    q.nod = 0.4 * q.mouth;
    q.turn = 0.15;
    q
}
/// By the scruff: everything hangs, and it doesn't mind much.
fn hang(t: f32) -> Q {
    let w = wave(t * 0.9);
    Q { hip: vec2(-0.06 + 0.04 * w, 0.50), chest: vec2(0.0, 0.94), round: [0.47, 0.40], head: vec2(0.04, 1.44), turn: 0.1, feet: [vec2(-0.20 + 0.06 * w, -0.16), vec2(0.10 + 0.06 * w, -0.14), vec2(-0.16, 0.42), vec2(0.20, 0.42)], lift: [0.8; 4], tail: [2.9 + 0.2 * w, -0.1, -0.2, -0.3, -0.35, -0.3, -0.2], pupil: 1.0, ears: [0.3; 2], ..Q::default() }
}

fn posture(c: Clip, t: f32, now: f32) -> Q {
    match c {
        Clip::Stand => stand(now),
        Clip::Sit => sit(now),
        Clip::Loaf => loaf(now),
        Clip::Sleep => sleep(now),
        Clip::Stretch => stretch(t),
        Clip::Wash => wash(t),
        Clip::Greet => greet(t),
        Clip::Knead => knead(t),
        Clip::Sneeze => sneeze(t),
        Clip::Bop => bop(now),
        Clip::Bat => bat(t),
        Clip::Crouch => crouch(t),
        Clip::Leap => leap(t),
        Clip::Hop => hop(t),
        Clip::Meow => meow(t),
        Clip::Hang => hang(now),
    }
}

/// One foot over one round: how far along, how high, how far the paw is tipped.
fn step(f: f32) -> (f32, f32, f32) {
    let s = STRIDE * DUTY;
    if f < DUTY {
        let u = f / DUTY;
        return (s * (0.5 - u), 0.0, 0.5 * ramp(u, 0.75, 1.0));
    }
    let u = (f - DUTY) / (1.0 - DUTY);
    let half = std::f32::consts::PI;
    (s * (smooth(u) - 0.5), 0.15 * (half * u.powf(0.8)).sin().max(0.0).powf(1.1), 0.5 * (1.0 - ramp(u, 0.0, 0.3)) + 0.45 * (half * (u / 0.8).min(1.0)).sin() - 0.25 * (half * ((u - 0.55) / 0.45).clamp(0.0, 1.0)).sin())
}

/// Chubby: the weight rolls from side to side, and everything soft follows a beat late.
fn walk(u: f32) -> Q {
    let (one, two) = (|d: f32| wave(u - d), |d: f32| (TAU * 2.0 * (u - d)).cos());
    let mut q = Q::default();
    for (i, at) in [0.0, 0.5, 0.25, 0.75].into_iter().enumerate() {
        let (x, y, tip) = step((u + at).fract());
        q.feet[i] += vec2(x + 0.02, y);
        q.lift[i] = tip;
    }
    q.hip.y += 0.026 * two(0.06);
    q.chest.y += 0.026 * two(0.18);
    q.belly = 0.022 * two(0.20);
    q.round = [q.round[0] * (1.0 + 0.012 * two(0.30)), q.round[1] * (1.0 + 0.012 * two(0.42))];
    q.head += vec2(0.05 + 0.008 * two(0.1), -0.02 + 0.030 * two(0.27));
    q.tilt = -0.03 + 0.035 * one(0.12);
    q.nod = 0.25 * two(0.36);
    let bend = [2.30, -0.20, -0.24, -0.20, -0.05, 0.16, 0.32];
    q.tail = std::array::from_fn(|i| bend[i] + (0.10 + 0.01 * i as f32) * one(0.1 * i as f32));
    q.ears = [0.06 + 0.07 * two(0.42); 2];
    q
}

// ---------- scenes ----------

/// Where the thing it plays with is, in units from the middle of the plank, and how much of it there is.
fn toy(act: Act, t: f32) -> Option<(Vec2, f32)> {
    let there = span(t, 0.25, 6.0, 0.3);
    Some(match act {
        // Knocked away, brought back.
        Yarn => (vec2(0.95 + 0.30 * ramp(t, 2.3, 2.7) - 0.34 * ramp(t, 3.0, 3.4) + 0.42 * ramp(t, 3.9, 4.3), 0.20), there),
        // Flutters in, sits down on the nose, and is off again.
        Butterfly => {
            let free = vec2(1.45 + 0.4 * (t * 1.7 + 0.6).cos(), 1.55 + 0.35 * (t * 2.9).sin()) + vec2(0.0, 0.05 * (t * 19.0).sin());
            (free.mix(vec2(0.30, 1.36), span(t, 2.9, 4.6, 0.5)), there)
        }
        Pounce => (vec2(1.05 + 0.06 * (t * 13.0).sin(), 0.02).mix(vec2(-1.7, 0.02), ramp(t, 3.35, 3.55)), span(t, 0.9, 5.2, 0.15)),
        _ => return None,
    })
}

fn scene(act: Act, t: f32) -> Cue {
    let c = |clip: Clip| Cue { clip, goal: Some(0.0), pace: 1.0, joy: 0.0 };
    let run = |goal: f32, pace: f32| Cue { clip: Clip::Stand, goal: Some(goal), pace, joy: 0.0 };
    match act {
        // Out and back along the plank, with a stop to see who is there.
        Look => match t {
            t if t < 2.5 => run(0.95, 1.15),
            t if t < 3.9 => Cue { goal: None, joy: span(t, 2.9, 3.8, 0.1), ..c(Clip::Stand) },
            _ => run(-0.9, 1.15),
        },
        Wave if (1.9..4.9).contains(&t) => c(Clip::Greet),
        Yawn => c(if t < 1.5 || t > 5.4 { Clip::Sit } else if t < 4.0 { Clip::Stretch } else { Clip::Loaf }),
        Bounce if (1.2..5.2).contains(&t) => c(Clip::Hop),
        Sneeze if (1.7..4.4).contains(&t) => c(Clip::Sneeze),
        Hearts => Cue { joy: span(t, 1.5, 5.6, 0.1), ..c(Clip::Sit) },
        Groom if (1.6..5.3).contains(&t) => c(Clip::Wash),
        Sing if (1.3..5.6).contains(&t) => c(Clip::Bop),
        Knead if (1.4..5.4).contains(&t) => c(Clip::Knead),
        Yarn => Cue { goal: Some(-0.32), ..c(if (1.5..4.6).contains(&t) { Clip::Bat } else { Clip::Sit }) },
        Butterfly => c(Clip::Sit),
        Pounce => match t {
            t if t < 1.3 => run(-0.62, 1.4),
            t if t < 2.9 => Cue { goal: None, ..c(Clip::Crouch) },
            // The jump carries it; its legs don't.
            t if t < 3.4 => Cue { goal: Some(-0.62 + 1.1 * (t - 2.9) / 0.5), pace: 0.0, ..c(Clip::Leap) },
            t if t < 3.9 => Cue { goal: None, ..c(Clip::Leap) },
            _ => Cue { goal: None, ..c(Clip::Sit) },
        },
        // After its own tail, until the world goes round by itself.
        Chase if (0.9..3.9).contains(&t) => run(if ((t - 0.9) / 0.36) as i32 % 2 == 0 { 0.16 } else { -0.16 }, 2.4),
        _ => c(Clip::Sit),
    }
}

impl Cat {
    pub fn asleep(&self) -> bool {
        self.clip == Clip::Sleep && self.gait == 0.0 && self.swing.1.abs() < 0.01 && self.held < 0.01
    }
    /// Comes in from the side when it is let out.
    fn enter(&mut self, side: f32) {
        *self = Self { x: -side * RANGE * 0.8, way: side, face: side, ..Self::default() };
    }
    fn change(&mut self, clip: Clip, now: f64) {
        if self.clip != clip {
            (self.from, self.clip, self.since) = (self.base, clip, now);
        }
    }
    /// The middle of the cat on the screen.
    fn middle(&self, hook: Pos2) -> Pos2 {
        self.place(hook, vec2(0.05 * self.face, 0.85 + self.q.up))
    }
    /// From units above where it stands to the screen, tipped with the plank.
    fn place(&self, hook: Pos2, v: Vec2) -> Pos2 {
        hook + turned(vec2(self.x + v.x * S, FLOOR + self.sag.0 + self.fall.0 - v.y * S), self.swing.0)
    }
}

impl Pet {
    /// Everything about the cat for one frame. `hook` is the middle of the notch's lower edge.
    pub(super) fn step_cat(&mut self, dt: f32, now: f64, hook: Pos2, act: Option<Act>, vi: f32, mood: Mood, mouse: Option<Pos2>, held: Option<Pos2>) {
        let t = now as f32;
        let hi = (now - self.hello) as f32;
        let hello = (0.0..HELLO).contains(&hi);
        if self.fresh {
            let side = if self.rand() < 0.5 { 1.0 } else { -1.0 };
            self.cat.enter(side);
            (self.cat.hook, self.fresh) = (hook, false);
        }
        let (r0, r1, r2) = (self.rand(), self.rand(), self.rand());
        let joyful = now < self.joy;
        let c = &mut self.cat;

        // ----- what to do -----
        let calm = Cue { clip: c.idle.1, goal: Some(c.idle.2), pace: 1.0, joy: 0.0 };
        let mut cue = match (act, mood) {
            _ if held.is_some() => Cue { clip: Clip::Hang, goal: None, ..calm },
            _ if hello => if hi < 1.4 { Cue { clip: Clip::Stand, goal: Some(0.0), pace: 1.3, ..calm } } else { Cue { clip: if hi < 4.6 { Clip::Greet } else { Clip::Sit }, goal: Some(0.0), joy: 1.0, ..calm } },
            (_, Mood::Alarm) => Cue { clip: Clip::Meow, goal: Some(0.0), pace: 1.6, ..calm },
            (Some(a), _) => {
                let mut cue = scene(a, vi);
                // What needs no room happens about where it stands.
                if cue.goal == Some(0.0) {
                    (cue.goal, cue.pace) = (Some((c.x / RANGE).clamp(-0.45, 0.45)), 1.4);
                }
                cue
            }
            (_, Mood::Asleep) => Cue { clip: Clip::Sleep, goal: None, ..calm },
            (_, Mood::Music) => Cue { clip: Clip::Bop, goal: Some(0.0), ..calm },
            (_, Mood::Focus(_)) => Cue { clip: Clip::Loaf, goal: Some(0.0), ..calm },
            _ => {
                if now > c.idle.0 {
                    // Mostly it sits about; now and then it has somewhere to be.
                    let clip = if r0 < 0.45 { Clip::Sit } else if r0 < 0.75 { Clip::Loaf } else { Clip::Stand };
                    let goal = if r1 < 0.55 { r2 * 1.9 - 0.95 } else { c.x / RANGE };
                    c.idle = (now + 6.0 + 6.0 * r1 as f64, clip, goal);
                }
                calm
            }
        };
        if act.is_some() || mood != Mood::Calm {
            c.idle = (now + 3.0, Clip::Sit, c.x / RANGE);
        }

        // ----- getting there -----
        let gap = cue.goal.map_or(0.0, |g| g * RANGE - c.x);
        let falling = c.fall.0 != 0.0 && held.is_none();
        let walks = cue.pace > 0.0 && gap.abs() > if c.gait > 0.05 { 0.5 } else { 2.0 } && !falling && held.is_none();
        if walks {
            cue.clip = Clip::Stand;
            c.way = gap.signum();
        }
        c.change(cue.clip, now);
        let ct = (now - c.since) as f32;
        c.base = c.from.mix(posture(c.clip, ct, t), ramp(ct, 0.0, if matches!(c.clip, Clip::Leap | Clip::Hang) { 0.14 } else { 0.34 }));
        // Slows into the last steps, and gets up before it goes.
        let want = if walks && ct > 0.16 && c.face * c.way > 0.3 { (gap.abs() / (7.0 * K)).clamp(0.25, 1.0) } else { 0.0 };
        c.gait += (want - c.gait) * (1.0 - (-dt * 11.0).exp());
        if c.gait < 0.004 && !walks {
            c.gait = 0.0;
        }
        let rate = 1.45 * cue.pace.max(1.0) * c.gait.sqrt();
        c.phase = (c.phase + rate * dt).rem_euclid(1.0);
        if cue.pace > 0.0 {
            c.x += (STRIDE * c.gait * rate * dt * S).min(gap.abs() + 0.02) * c.way;
        } else if let Some(g) = cue.goal {
            c.x += (g * RANGE - c.x) * (1.0 - (-dt * 40.0).exp());
        }
        c.x = c.x.clamp(-RANGE, RANGE);
        if act == Some(Pounce) && vi > 1.2 && vi < 5.0 || matches!(act, Some(Yarn | Butterfly)) && !walks {
            c.way = 1.0;
        }
        let spin = 7.5 * cue.pace.max(1.0) * dt;
        c.face += (c.way - c.face).clamp(-spin, spin);

        // ----- plank, fat and gravity -----
        let carried = (hook - c.hook).x;
        c.hook = hook;
        let ground = c.q.up;
        let steps = (dt / 0.004).ceil().max(1.0);
        let h = dt / steps;
        c.swing.1 += (carried * 0.02).clamp(-0.6, 0.6);
        if let Some(m) = held {
            // Held by the scruff, so the hand is at its neck.
            let to = (m - hook).clamp(vec2(-RANGE, 14.0 * K), vec2(RANGE, DROP - 10.0));
            c.x += (to.x - c.x) * (1.0 - (-dt * 22.0).exp());
            let up = (to.y + 1.15 * S - FLOOR).min(-3.0);
            c.fall = ((c.fall.0 + (up - c.fall.0) * (1.0 - (-dt * 22.0).exp())).min(-0.01), 0.0);
        }
        for _ in 0..steps as u32 {
            let tip = c.x * 0.0006 / K * (1.0 - c.held);
            c.swing.1 += (-70.0 * (c.swing.0 - tip) - 5.0 * c.swing.1) * h;
            c.swing.0 += c.swing.1 * h;
            c.sag.1 += (-420.0 * c.sag.0 - 16.0 * c.sag.1) * h;
            c.sag.0 += c.sag.1 * h;
            c.jelly.1 += (-260.0 * c.jelly.0 - 11.0 * c.jelly.1) * h;
            c.jelly.0 += c.jelly.1 * h;
            if falling {
                c.fall.1 += 620.0 * K * h;
                c.fall.0 += c.fall.1 * h;
                if c.fall.0 >= 0.0 {
                    c.jelly.1 += (c.fall.1 / K * 0.016).min(2.6);
                    c.sag.1 += (c.fall.1 * 0.35).min(50.0 * K);
                    c.fall = (0.0, 0.0);
                    break;
                }
            }
        }
        c.held += (if held.is_some() { 1.0 } else { 0.0 } - c.held) * (1.0 - (-dt * 14.0).exp());

        // ----- face -----
        let q = c.base.mix(walk(c.phase), c.gait);
        if ground > 0.02 && q.up <= 0.02 {
            // Down again after a jump.
            c.jelly.1 += 1.5;
            c.sag.1 += 34.0 * K;
        }
        c.q = q;
        let eye = c.place(hook, vec2(q.head.x * c.face, q.head.y));
        let aim = match act {
            Some(a @ (Yarn | Butterfly | Pounce)) => toy(a, vi).map(|(v, _)| (hook + vec2(v.x * S + if a == Butterfly { c.x } else { 0.0 }, FLOOR - v.y * S) - eye) / (26.0 * K)),
            Some(Look) if !walks => Some(Vec2::ZERO),
            Some(Chase) if vi > 3.9 && vi < 5.4 => Some(vec2((vi * 9.0).cos(), (vi * 9.0).sin())),
            _ => mouse.map(|m| m - eye).filter(|d| d.length() < 420.0).map(|d| d / 60.0),
        };
        let aim = aim.filter(|_| !walks || act.is_some()).unwrap_or(vec2(0.35 * c.way + 0.25 * (t * 0.5).sin(), 0.0));
        let aim = aim / aim.length().max(1.0);
        c.look += (aim - c.look) * (1.0 - (-dt * 9.0).exp());
        let shut = now > self.next_blink && now < self.next_blink + 0.11;
        c.lids += (if shut { 0.0 } else { 1.0 } - c.lids) * (1.0 - (-dt * 38.0).exp());
        let glad = if joyful && held.is_none() { 1.0 } else { cue.joy };
        c.joy += (glad - c.joy) * (1.0 - (-dt * 22.0).exp());
        if now > self.next_blink + 0.11 {
            self.next_blink = now + 1.6 + 3.5 * r0 as f64;
        }

        // ----- what flies off it -----
        let nose = c.place(hook, vec2((q.head.x + 0.2) * c.face, q.head.y - 0.1));
        let top = c.place(hook, vec2((q.head.x + 0.35) * c.face, q.head.y + 0.45));
        let (way, clip, since) = (c.face.signum(), c.clip, c.since);
        let snores = clip == Clip::Sleep && ct > 1.5 && now > c.zed;
        if snores {
            c.zed = now + 1.7;
        }
        let ahead = |at: f32| ct >= at && ct - dt < at;
        self.pos = self.cat.middle(hook);
        if snores {
            self.sparks.push(Spark { at: top, vel: vec2(4.0 * way, -6.0), life: 1.6, bit: Bit::Zed });
        }
        if clip == Clip::Sneeze && since > 0.0 && ahead(1.02) {
            self.cat.sag.1 += 26.0 * K;
            for _ in 0..10 {
                let (a, s) = (0.5 * (self.rand() - 0.5), (50.0 + 80.0 * self.rand()) * K);
                self.sparks.push(Spark { at: nose, vel: vec2(way * a.cos(), a.sin() + 0.1) * s, life: 0.9, bit: Bit::Drop });
            }
        }
        if act == Some(Hearts) {
            for (i, at) in [1.6, 2.1, 2.6, 3.1, 3.6, 4.1, 4.6].into_iter().enumerate() {
                if vi >= at && vi - dt < at {
                    let (s, up) = (if i % 2 == 0 { 1.0 } else { -1.0 }, self.rand());
                    self.sparks.push(Spark { at: self.pos + vec2(s * 20.0, -10.0) * K, vel: vec2(s * (8.0 + 8.0 * up), -10.0 - 8.0 * up), life: 1.2, bit: Bit::Heart });
                }
            }
        }
        if clip == Clip::Bop && self.out == 1.0 && now > self.note_at {
            let r = self.rand();
            self.note_at = now + 0.9 + 1.0 * r as f64;
            let s = if r < 0.5 { -1.0 } else { 1.0 };
            self.sparks.push(Spark { at: self.pos + vec2(s * 22.0, -14.0) * K, vel: vec2(s * 9.0, -8.0), life: 1.15, bit: Bit::Note });
        }
    }

    pub(super) fn draw_cat(&self, p: &Painter, hook: Pos2, now: f64) {
        let c = &self.cat;
        let at = |v: Vec2| hook + turned(v, c.swing.0);
        let y = FLOOR + c.sag.0 + 1.3;
        for s in [-1.0f32, 1.0] {
            p.line_segment([hook + vec2(22.0 * s, -2.0), at(vec2((PLANK - 3.5) * s, y))], Stroke::new(1.1_f32, ROPE));
        }
        let vi = (now - self.act.0) as f32;
        let act = Some(self.act.1).filter(|_| (0.0..ACT as f32).contains(&vi));
        let toy = act.and_then(|a| toy(a, vi).map(|(v, k)| (a, at(vec2(v.x * S + if a == Butterfly { c.x } else { 0.0 }, FLOOR + c.sag.0 - v.y * S)), k)));
        // The plank, rounded at its ends.
        let bar = |grow: f32, col: Color32| {
            p.line_segment([at(vec2(-PLANK + 2.0, y)), at(vec2(PLANK - 2.0, y))], Stroke::new(2.9 + grow, col));
            for s in [-1.0f32, 1.0] {
                p.circle_filled(at(vec2((PLANK - 2.0) * s, y)), (2.9 + grow) / 2.0, col);
            }
        };
        bar(1.5, GINGER.ink);
        bar(0.0, WOOD);
        p.line_segment([at(vec2(-PLANK + 3.0, y - 0.8)), at(vec2(PLANK - 3.0, y - 0.8))], Stroke::new(0.8_f32, Color32::from_rgb(240, 206, 158)));
        if let Some((Pounce, spot, k)) = toy {
            halo(p, spot, 4.0, Color32::from_rgb(255, 60, 60).gamma_multiply(0.8 * k));
            p.circle_filled(spot, 1.3 * k, Color32::from_rgb(255, 90, 90));
        }
        c.show(p, hook, now);
        match toy {
            Some((Yarn, spot, k)) => yarn(p, spot, 5.2 * K * k, (spot.x - hook.x) / (5.2 * K)),
            Some((Butterfly, spot, k)) => butterfly(p, spot, 0.75 * k, now as f32),
            _ => {}
        }
        self.sparks(p);
    }
}

fn yarn(p: &Painter, c: Pos2, r: f32, roll: f32) {
    p.circle(c, r + 0.4, CORAL, Stroke::new(0.8_f32, GINGER.ink));
    for k in [-0.45f32, 0.0, 0.45] {
        let l = (0..=8).map(|i| i as f32 / 4.0 - 1.0).map(|u| c + turned(vec2(u * (1.0 - k * k).sqrt() * 0.92, k + 0.3 * (1.0 - u * u)) * r, roll)).collect();
        p.add(Shape::line(l, Stroke::new(0.6_f32, Color32::from_rgb(255, 178, 160))));
    }
}

fn butterfly(p: &Painter, c: Pos2, k: f32, t: f32) {
    let flap = 0.35 + 0.65 * (t * 17.0).sin().abs();
    for s in [-1.0f32, 1.0] {
        for (y, w, h, col) in [(-1.6, 3.4, 2.7, Color32::from_rgb(255, 196, 92)), (1.5, 2.5, 2.0, Color32::from_rgb(255, 150, 120))] {
            let wing = (0..16).map(|i| i as f32 / 16.0 * TAU).map(|a| c + vec2(s * flap * (w * 0.95 + a.cos() * w), y + a.sin() * h) * k).collect();
            p.add(Shape::convex_polygon(wing, col, Stroke::new(0.55_f32, GINGER.ink)));
        }
    }
    p.line_segment([c - vec2(0.0, 2.6 * k), c + vec2(0.0, 2.8 * k)], Stroke::new(0.9_f32, GINGER.ink));
}

// ---------- drawing ----------

fn cone(p: Vec2, a: Vec2, ra: f32, b: Vec2, rb: f32) -> f32 {
    let (d, w) = (b - a, p - a);
    let h = (w.dot(d) / d.length_sq().max(1e-9)).clamp(0.0, 1.0);
    (w - d * h).length() - ra.mix(rb, h)
}
fn oval(p: Vec2, c: Vec2, r: Vec2) -> f32 {
    let v = p - c;
    let (a, b) = ((v / r).length(), (v / (r * r)).length());
    a * (a - 1.0) / b.max(1e-6)
}
fn both(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}
/// A stubby leg with a round paw.
fn leg(p: Vec2, top: Vec2, foot: Vec2, toe: Vec2, r: f32) -> f32 {
    let f = foot + vec2(0.0, 0.115);
    both(cone(p, top, r * 1.12, f + vec2(-0.01, 0.02), r * 0.95), cone(p, f, 0.125, f + toe, 0.112), 0.08)
}
fn tint(a: Rgb, b: Rgb, k: f32) -> Rgb {
    a.mix(b, k.clamp(0.0, 1.0))
}
/// Rings round a leg.
fn bands(x: Vec2, top: Vec2, foot: Vec2) -> f32 {
    let (a, b) = (top, foot + vec2(0.0, 0.12));
    let (d, side) = ((b - a), (b - a).normalized().rot90());
    let long = d.length();
    let near = [0.42f32, 0.72].into_iter().filter(|u| u * long > 0.14).map(|u| cone(x, a + d * u - side * 0.22, 0.034, a + d * (u + 0.03) + side * 0.02, 0.010)).fold(9.0f32, f32::min);
    1.0 - ramp(near, -0.012, 0.018)
}
/// Fur: a soft shadow along the side away from the light, a glow on the other. `lit` is 1 where it faces the light.
fn shaded(d: f32, lit: f32, base: Rgb, shade: Rgb, pale: Rgb, depth: f32) -> Rgb {
    let near = 1.0 - ramp(-d, 0.0, depth);
    tint(tint(base, shade, near * ramp(-lit, -0.15, 0.75)), pale, 0.30 * near * ramp(lit, 0.35, 1.0))
}
fn ink(c: Rgb) -> Color32 {
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    Color32::from_rgb(b(c[0]), b(c[1]), b(c[2]))
}

/// Fills the inside of a blob and draws round it. The blob is given by how far each place is from its edge,
/// less than nothing inside; its edge is found on a grid and its colours are worked out at the grid's corners.
fn blob(p: &Painter, edge: Color32, at: &dyn Fn(Vec2) -> Pos2, lo: Vec2, hi: Vec2, light: Vec2, far: impl Fn(Vec2) -> f32, col: impl Fn(Vec2, f32, f32) -> Rgb) {
    const H: f32 = 0.042;
    let (nx, ny) = ((((hi.x - lo.x) / H).ceil() as usize + 2).min(110), (((hi.y - lo.y) / H).ceil() as usize + 2).min(110));
    let spot = |i: usize, j: usize| lo + vec2(i as f32, j as f32) * H;
    // Everything between here and the screen only turns, stretches and moves, so three places tell the rest.
    let (o, ex, ey) = (at(Vec2::ZERO), at(vec2(1.0, 0.0)), at(vec2(0.0, 1.0)));
    let (ex, ey) = (ex - o, ey - o);
    let at = |v: Vec2| o + ex * v.x + ey * v.y;
    // Squares of the grid well clear of the shape are settled by one look at their middle.
    const B: usize = 5;
    let mut d = vec![9.0f32; nx * ny];
    for bj in (0..ny).step_by(B) {
        for bi in (0..nx).step_by(B) {
            if far(spot(bi + B / 2, bj + B / 2)) > H * B as f32 * 1.3 {
                continue;
            }
            for j in bj..(bj + B).min(ny) {
                for i in bi..(bi + B).min(nx) {
                    d[j * nx + i] = far(spot(i, j));
                }
            }
        }
    }
    let slope = |i: usize, j: usize| {
        let g = |a: usize, b: usize, n: usize| d[b] - d[a.min(n)];
        let k = j * nx + i;
        vec2(g(k - (i > 0) as usize, k + (i + 1 < nx) as usize, d.len()), g(k - if j > 0 { nx } else { 0 }, k + if j + 1 < ny { nx } else { 0 }, d.len())).normalized()
    };
    let mut m = Mesh::default();
    let push = |m: &mut Mesh, v: Vec2, dv: f32, n: Vec2| {
        m.colored_vertex(at(v), ink(col(v, dv, n.dot(light))));
        m.vertices.len() as u32 - 1
    };
    let mut inside = vec![u32::MAX; nx * ny];
    // Where the grid's lines cross the edge: which of them, its corner in the mesh, its place, and the one after it.
    let mut crossing = vec![u32::MAX; nx * ny * 2];
    let mut rim: Vec<(u32, Vec2, u32)> = vec![];
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let corner = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let v = corner.map(|(a, b)| d[b * nx + a]);
            if v.iter().all(|x| *x >= 0.0) {
                continue;
            }
            // Round the cell: corners inside, and crossings, some going out (1) and some coming in (2).
            let mut ring = [(0u32, 0u8, 0u32); 8];
            let mut n = 0;
            for k in 0..4 {
                let ((ai, aj), (bi, bj)) = (corner[k], corner[(k + 1) % 4]);
                let (da, db) = (v[k], v[(k + 1) % 4]);
                if da < 0.0 {
                    let id = &mut inside[aj * nx + ai];
                    if *id == u32::MAX {
                        *id = push(&mut m, spot(ai, aj), da, slope(ai, aj));
                    }
                    ring[n] = (*id, 0, 0);
                    n += 1;
                }
                if (da < 0.0) != (db < 0.0) {
                    let slot = &mut crossing[(aj.min(bj) * nx + ai.min(bi)) * 2 + (aj != bj) as usize];
                    if *slot == u32::MAX {
                        let u = da / (da - db);
                        let (v, out) = (spot(ai, aj).mix(spot(bi, bj), u), slope(ai, aj).mix(slope(bi, bj), u).normalized());
                        *slot = rim.len() as u32;
                        rim.push((push(&mut m, v, 0.0, out), v + out * (W * 0.5), u32::MAX));
                    }
                    ring[n] = (rim[*slot as usize].0, if da < 0.0 { 1 } else { 2 }, *slot);
                    n += 1;
                }
            }
            for k in 2..n {
                m.add_triangle(ring[0].0, ring[k - 1].0, ring[k].0);
            }
            for k in (0..n).filter(|k| ring[*k].1 == 1) {
                if let Some(e) = (1..n).map(|s| ring[(k + s) % n]).find(|r| r.1 == 2) {
                    rim[ring[k].2 as usize].2 = e.2;
                }
            }
        }
    }
    p.add(m);
    let mut seen = vec![false; rim.len()];
    for s in 0..rim.len() {
        let (mut i, mut line) = (s, vec![]);
        while i < rim.len() && !seen[i] {
            seen[i] = true;
            line.push(at(rim[i].1));
            i = rim[i].2 as usize;
        }
        if line.len() > 4 && line.len() < 2000 {
            p.add(Shape::closed_line(line, Stroke::new(W * S * 1.12, edge)));
        }
    }
}

/// A smooth way through a few points.
fn through(v: &[Vec2], n: usize) -> Vec<Vec2> {
    let get = |i: isize| if i < 0 { v[0] * 2.0 - v[1] } else if i as usize >= v.len() { v[v.len() - 1] * 2.0 - v[v.len() - 2] } else { v[i as usize] };
    let mut out = vec![];
    for i in 0..v.len() as isize - 1 {
        let [a, b, c, d] = [get(i - 1), get(i), get(i + 1), get(i + 2)];
        for k in 0..n {
            let u = k as f32 / n as f32;
            out.push((b * 2.0 + (c - a) * u + (a * 2.0 - b * 5.0 + c * 4.0 - d) * u * u + (b * 3.0 - a - c * 3.0 + d) * u * u * u) * 0.5);
        }
    }
    out.push(v[v.len() - 1]);
    out
}

/// A pen stroke with round ends, `w` in cat units.
fn pen(p: &Painter, at: &dyn Fn(Vec2) -> Pos2, v: &[Vec2], w: f32, col: Color32) {
    let line: Vec<Pos2> = through(v, 6).into_iter().map(at).collect();
    let w = w * 2.0 * S;
    if col.is_opaque() {
        for e in [line[0], line[line.len() - 1]] {
            p.circle_filled(e, w * 0.5, col);
        }
    }
    p.add(Shape::line(line, Stroke::new(w, col)));
}

fn disc(p: &Painter, at: &dyn Fn(Vec2) -> Pos2, c: Vec2, r: Vec2, col: Color32) {
    p.add(Shape::convex_polygon((0..26).map(|i| i as f32 / 26.0 * TAU).map(|a| at(c + vec2(a.cos() * r.x, a.sin() * r.y))).collect(), col, Stroke::NONE));
}

impl Cat {
    /// On a screen faster than about 125 Hz it is drawn anew every other frame, which looks the same for half the work.
    fn show(&self, p: &Painter, hook: Pos2, now: f64) {
        let mut film = self.film.borrow_mut();
        if !(0.0..0.0078).contains(&(now - film.0)) {
            let from = p.add(Shape::Noop).0 + 1;
            self.draw(p, hook);
            let drawn = p.ctx().graphics(|g| g.get(p.layer_id()).map_or(vec![], |l| l.all_entries().skip(from).map(|s| s.shape.clone()).collect()));
            *film = (now, hook, drawn);
            return;
        }
        let moved = hook - film.1;
        p.extend(film.2.iter().cloned().map(|mut s| {
            if moved != Vec2::ZERO {
                s.translate(moved);
            }
            s
        }));
    }
    fn draw(&self, p: &Painter, hook: Pos2) {
        let (q, fur) = (&self.q, &GINGER);
        // Turning round, the body narrows and widens again while the round head simply looks the other way.
        let f = if self.face < 0.0 { self.face.min(-0.55) } else { self.face.max(0.55) };
        let j = self.jelly.0.clamp(-0.5, 0.8);
        let put = |v: Vec2| self.place(hook, vec2(v.x * (1.0 + 0.16 * j), (v.y + q.up) * (1.0 - 0.20 * j)));
        let body = |v: Vec2| put(vec2(v.x * f, v.y));
        let sun = vec2(-0.45, 0.89);
        let light = vec2(sun.x * f.signum(), sun.y);
        let (hip, chest) = (q.hip, q.chest);
        let axis = (chest - hip).angle();

        // Its shadow, fainter the higher it is.
        let high = q.up - self.fall.0 / S;
        let shade = 0.30 * (1.0 - high / 0.7).clamp(0.0, 1.0);
        if shade > 0.0 {
            let (a, b) = (q.feet.iter().fold(9.0f32, |m, v| m.min(v.x)) - 0.12, q.feet.iter().fold(-9.0f32, |m, v| m.max(v.x)) + 0.24);
            let ground = |v: Vec2| self.place(hook, vec2(v.x * f, v.y));
            disc(p, &ground, vec2((a + b) / 2.0, -0.02), vec2((b - a) / 2.0, 0.05), fur.ink.gamma_multiply(shade));
        }

        // Tail.
        let mut v = vec![hip + turned(vec2(-0.33, 0.10), axis)];
        let mut a = axis * 0.6;
        for t in q.tail {
            a += t;
            v.push(v[v.len() - 1] + vec2(a.cos(), a.sin()) * 0.135);
        }
        let v = through(&v, 2);
        let n = v.len() as f32 - 1.0;
        let edge = |r: f32| v.iter().fold((vec2(9.0, 9.0), vec2(-9.0, -9.0)), |(l, h), q| (l.min(*q - Vec2::splat(r)), h.max(*q + Vec2::splat(r))));
        let (lo, hi) = edge(0.20);
        let tail = |p: &Painter| {
            // How far along the tail each place is, for the rings.
            let along = |x: Vec2| v.iter().enumerate().map(|(i, q)| (i, (*q - x).length_sq())).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0.0, |(i, _)| {
                let (a, b) = (v[i.max(1) - 1], v[(i + 1).min(v.len() - 1)]);
                (i as f32 + (x - v[i]).dot(b - a) / (b - a).length_sq().max(1e-6) * (if i == 0 || i + 1 == v.len() { 1.0 } else { 2.0 })) / n
            });
            blob(p, fur.ink, &body, lo, hi, light, |x| v.windows(2).enumerate().fold(9.0f32, |m, (i, w)| m.min(cone(x, w[0], 0.118 + 0.030 * i as f32 / n, w[1], 0.118 + 0.030 * (i + 1) as f32 / n))), |x, d, lit| {
                let u = along(x);
                let ring = 1.0 - ramp(((u * 4.6 + 0.3).fract() - 0.5).abs(), 0.17, 0.27);
                tint(shaded(d, lit, fur.base, fur.shade, fur.pale, 0.15), fur.stripe, 0.92 * ring.max(ramp(u, 0.84, 0.90)))
            });
        };
        if q.wrap < 0.5 {
            tail(p);
        }

        let toe = q.lift.map(|a| turned(vec2(0.085, -0.005), -a));
        let paw: [Vec2; 4] = std::array::from_fn(|i| q.feet[i] + turned(vec2(0.05, -0.02), -q.lift[i]) + vec2(0.0, 0.105));
        let sock = |x: Vec2, i: usize| 1.0 - ramp(oval(x, paw[i], vec2(0.19, 0.13)), -0.06, 0.02);
        // Legs on the far side, darker.
        let root = [hip + vec2(-0.05, -0.22), hip + vec2(0.05, -0.22), chest + vec2(0.08, -0.22), chest + vec2(0.18, -0.22)];
        let span_of = |i: usize| {
            let (a, b) = (root[i], q.feet[i]);
            (vec2(a.x.min(b.x) - 0.32, a.y.min(b.y) - 0.18), vec2(a.x.max(b.x) + 0.36, a.y.max(b.y) + 0.34))
        };
        for i in [1, 3] {
            let (lo, hi) = span_of(i);
            blob(p, fur.ink, &body, lo, hi, light, |x| leg(x, root[i], q.feet[i], toe[i], 0.155), |x, d, lit| {
                let c = tint(shaded(d, lit, fur.shade, fur.deep, fur.pale, 0.2), fur.stripe, 0.8 * bands(x, root[i], q.feet[i]));
                tint(c, fur.pale, 0.55 * sock(x, i))
            });
        }

        // Body and near legs, all one shape. A front paw busy up at the face is drawn after the head.
        let (near, busy) = (|x: Vec2, i: usize| leg(x, root[i], q.feet[i], toe[i], if i == 0 { 0.15 } else { 0.14 }), q.over > 0.5);
        let mid = (hip + chest) / 2.0;
        let paws = |x: Vec2, c: Rgb, i: usize| tint(tint(c, fur.stripe, 0.85 * bands(x, root[i], q.feet[i])), fur.pale, 0.92 * sock(x, i));
        // Stripes down from the back, bending with it, and round the haunch.
        let half = (chest - hip).length() / 2.0;
        let (sin, cos) = axis.sin_cos();
        let bars = |x: Vec2| {
            let x = x - mid;
            let l = vec2(x.x * cos + x.y * sin, x.y * cos - x.x * sin);
            let mut d = 9.0f32;
            for (u, w, deep) in [(-0.62, 0.036, 0.30), (-0.38, 0.046, 0.12), (-0.13, 0.050, 0.02), (0.12, 0.050, 0.06), (0.36, 0.046, 0.12), (0.60, 0.036, 0.25)] {
                let u = u * half / 0.33;
                if (l.x - u).abs() > 0.2 {
                    continue;
                }
                d = d.min(cone(l, vec2(u, 0.56), w, vec2(u - 0.05 + 0.06 * u, deep + 0.10), w * 0.95)).min(cone(l, vec2(u - 0.05 + 0.06 * u, deep + 0.10), w * 0.95, vec2(u + 0.02, deep - 0.08), 0.008));
            }
            1.0 - ramp(d, -0.012, 0.018)
        };
        let thigh = |x: Vec2| {
            let c = root[0];
            if x.x > c.x + 0.06 || x.y > c.y + 0.2 {
                return 0.0;
            }
            let arc = |a: Vec2, b: Vec2, e: Vec2| cone(x, c + a, 0.034, c + b, 0.036).min(cone(x, c + b, 0.036, c + e, 0.006));
            1.0 - ramp(arc(vec2(-0.40, 0.10), vec2(-0.20, 0.08), vec2(-0.02, 0.0)).min(arc(vec2(-0.40, -0.06), vec2(-0.22, -0.08), vec2(-0.04, -0.14))), -0.012, 0.018)
        };
        let (lo, hi) = (vec2(q.feet[0].x.min(hip.x - 0.5) - 0.16, -0.10 + q.feet[0].y.min(0.0).min(hip.y - q.round[0] * 1.05 - 0.04).min(chest.y - q.round[1] * 1.05 - 0.04)), vec2(q.feet[2].x.max(chest.x + 0.42) + 0.32, hip.y.max(chest.y).max(q.feet[2].y - 0.24) + 0.60));
        blob(p, fur.ink, &body, lo, hi, light, |x| {
            let b = both(cone(x, hip, q.round[0], chest, q.round[1]), oval(x, mid + vec2(0.0, -0.09 - q.belly), vec2(0.46, 0.43)), 0.25);
            let b = if x.y < hip.y + 0.05 { both(b, near(x, 0), 0.07) } else { b };
            if busy { b } else { both(b, near(x, 2), 0.07) }
        }, |x, d, lit| {
            let c = shaded(d, lit, fur.base, fur.shade, fur.pale, 0.24);
            let c = tint(c, fur.stripe, 0.9 * bars(x).max(thigh(x)));
            // Cream along the belly and down the front of the chest.
            let c = tint(c, fur.pale, 0.9 * (1.0 - ramp(oval(x, mid + vec2(0.06, -0.42 - q.belly), vec2(0.36, 0.13)), -0.10, 0.04)));
            let c = tint(c, fur.pale, 0.95 * (1.0 - ramp(oval(x, chest + vec2(0.30, -0.02), vec2(0.17, 0.30)), -0.05, 0.03)));
            let c = paws(x, c, 0);
            if busy { c } else { paws(x, c, 2) }
        });
        let toes = |i: usize| for x in [0.085, 0.135] {
            let g = |y: f32| q.feet[i] + vec2(0.0, 0.115) + turned(vec2(x, y), -q.lift[i]);
            p.line_segment([body(g(-0.055)), body(g(-0.093) + vec2(0.01, 0.0))], Stroke::new(0.45_f32, fur.ink.gamma_multiply(0.85)));
        };
        toes(0);
        let c = root[0];
        pen(p, &body, &[c + vec2(0.20, 0.13), c + vec2(0.235, -0.03), c + vec2(0.15, -0.17)], 0.011, fur.ink.gamma_multiply(0.45));
        if !busy {
            toes(2);
        }
        if q.wrap >= 0.5 {
            tail(p);
        }
        self.head(p, &put, sun);
        if busy {
            let (lo, hi) = span_of(2);
            blob(p, fur.ink, &body, lo - Vec2::splat(0.05), hi + vec2(0.05, 0.08), light, |x| near(x, 2), |x, d, lit| paws(x, shaded(d, lit, fur.base, fur.shade, fur.pale, 0.16), 2));
            // The shoulder grows out of the chest: no line across it.
            let (a, b) = (root[2], q.feet[2] + vec2(0.0, 0.115));
            disc(p, &body, a - (b - a).normalized() * 0.045, Vec2::splat(0.172), ink(fur.base));
            toes(2);
        }
    }

    fn head(&self, p: &Painter, put: &dyn Fn(Vec2) -> Pos2, sun: Vec2) {
        let (q, fur) = (&self.q, &GINGER);
        let line = fur.ink;
        let tilt = q.tilt * self.face;
        let middle = vec2(q.head.x * self.face, q.head.y);
        let at = |v: Vec2| put(middle + turned(vec2(v.x * (1.0 + 0.5 * q.squash), v.y * (1.0 - 0.5 * q.squash)), tilt));
        let light = turned(sun, -tilt);
        let tn = (q.turn * self.face + self.look.x * 0.34).clamp(-0.85, 0.85);
        let (f, n) = (0.17 * tn, 0.07 * (q.nod - self.look.y * 0.9));
        let joy = self.joy.max(q.joy);

        // Ears first, so that the head sits over their roots.
        for (i, s) in [(0, -1.0f32), (1, 1.0)] {
            let flat = q.ears[if self.face < 0.0 { 1 - i } else { i }];
            let (base, k) = (s * 0.375 + 0.02 * tn, 1.0 - 0.12 * (tn * s).max(0.0));
            let v = [vec2(base - s * 0.20 * k, 0.38), vec2(base + s * (0.115 + 0.22 * flat), 0.735 - 0.30 * flat), vec2(base + s * 0.205 * k, 0.18)];
            let ear = |v: [Vec2; 3], r: f32| move |x: Vec2| {
                let side = |a: Vec2, b: Vec2| (b - a).x * (x - a).y - (b - a).y * (x - a).x;
                let near = cone(x, v[0], 0.0, v[1], 0.0).min(cone(x, v[1], 0.0, v[2], 0.0)).min(cone(x, v[2], 0.0, v[0], 0.0));
                let w = [side(v[0], v[1]), side(v[1], v[2]), side(v[2], v[0])];
                (if w.iter().all(|x| *x >= 0.0) || w.iter().all(|x| *x <= 0.0) { -near } else { near }) - r
            };
            let (lo, hi) = (v[0].min(v[1]).min(v[2]) - Vec2::splat(0.15), v[0].max(v[1]).max(v[2]) + Vec2::splat(0.15));
            blob(p, line, &at, lo, hi, light, ear(v, 0.06), |_, d, lit| shaded(d, lit, fur.base, fur.shade, fur.pale, 0.12));
            let m = (v[0] + v[1] + v[2]) / 3.0;
            let inner = v.map(|x| at(m + (x - m) * 0.62 + vec2(0.0, 0.005)));
            p.add(Shape::Path(egui::epaint::PathShape { points: inner.to_vec(), closed: true, fill: PINK, stroke: Stroke::new(0.05 * S, PINK).into() }));
            // Tufts from the inner side.
            for (a, b) in [(0.02, 0.16), (0.07, 0.10)] {
                let from = v[0].mix(v[2], 0.18 + a * 3.0) + vec2(0.0, 0.02);
                pen(p, &at, &[from, from + vec2(s * 0.03, b * 0.6), from + vec2(s * 0.075, b)], 0.016, ink(fur.pale));
            }
        }
        let skull = |x: Vec2| {
            let q2 = 1.0 + 0.35 * q.squash;
            let d = oval(x, vec2(0.0, 0.05), vec2(0.66 * q2, 0.535 / q2));
            both(both(d, oval(x, vec2(-0.30, -0.14), vec2(0.37, 0.335)), 0.2), oval(x, vec2(0.30, -0.14), vec2(0.37, 0.335)), 0.2)
        };
        // The M on the forehead, and two whisker stripes on each cheek.
        let marks = |x: Vec2| {
            if x.y < 0.15 && x.x.abs() < 0.35 {
                return 0.0;
            }
            let g = f * 0.75;
            let y = n * 0.6;
            let mut d = cone(x, vec2(g * 0.7, 0.60), 0.034, vec2(g, 0.40 + y), 0.036).min(cone(x, vec2(g, 0.40 + y), 0.036, vec2(g, 0.27 + y), 0.006));
            for s in [-1.0f32, 1.0] {
                let (a, b, e) = (vec2(g * 0.7 + s * 0.17, 0.60), vec2(g + s * 0.125, 0.40 + y), vec2(g + s * 0.095, 0.25 + y));
                d = d.min(cone(x, a, 0.032, b, 0.034)).min(cone(x, b, 0.034, e, 0.006));
                for (h, l) in [(0.06, 0.20), (-0.10, 0.17)] {
                    d = d.min(cone(x, vec2(s * 0.72, h + 0.03), 0.034, vec2(s * (0.72 - l) + f * 0.35, h + n * 0.5), 0.006));
                }
            }
            1.0 - ramp(d, -0.012, 0.018)
        };
        blob(p, line, &at, vec2(-0.78, -0.58), vec2(0.78, 0.66), light, skull, |x, d, lit| {
            let c = shaded(d, lit, fur.base, fur.shade, fur.pale, 0.26);
            let c = tint(c, fur.stripe, 0.9 * marks(x));
            let muzzle = both(oval(x, vec2(f, -0.29 + n), vec2(0.34, 0.20)), oval(x, vec2(f, -0.10 + n), vec2(0.10, 0.16)), 0.1);
            let mut c = tint(c, fur.pale, 0.92 * (1.0 - ramp(muzzle, -0.05, 0.03)));
            for s in [-1.0f32, 1.0] {
                let spot = vec2(f + s * (0.445 - 0.05 * (tn * s).max(0.0)), -0.175 + n);
                c = tint(c, BLUSH, 0.75 * (1.0 - ramp(oval(x, spot, vec2(0.12, 0.075)), -0.06, 0.03)));
            }
            c
        });

        if q.phones > 0.02 {
            let k = q.phones;
            let band: Vec<Vec2> = (0..=12).map(|i| std::f32::consts::PI * (0.02 + 0.96 * i as f32 / 12.0)).map(|a| vec2(a.cos() * 0.70, 0.02 + a.sin() * 0.60)).collect();
            let band: Vec<Pos2> = band.iter().map(|v| at(*v)).collect();
            p.add(Shape::line(band.clone(), Stroke::new(0.13 * S * k, fur.ink)));
            p.add(Shape::line(band, Stroke::new(0.065 * S * k, CORAL)));
            for s in [-1.0f32, 1.0] {
                disc(p, &at, vec2(0.67 * s, -0.02), vec2(0.13, 0.20) * k, fur.ink);
                disc(p, &at, vec2(0.67 * s, -0.02), vec2(0.095, 0.165) * k, CORAL);
            }
        }

        // Eyes.
        for s in [-1.0f32, 1.0] {
            let k = 1.0 - 0.13 * (tn * s).max(0.0);
            let c = vec2(f + s * 0.27 * (1.0 - 0.06 * tn.abs()), 0.015 + n);
            let (rx, ry) = (0.148 * k, 0.168);
            // Shut from above, or squeezed up from below by a smile.
            let o = (q.open * self.lids).min(1.0 - joy);
            if o < 0.16 {
                let up = if joy > 0.5 { 1.0 } else { -1.0 };
                pen(p, &at, &[c + vec2(-rx * 0.95, -0.03 * up), c + vec2(0.0, 0.055 * up), c + vec2(rx * 0.95, -0.03 * up)], 0.024, line);
                continue;
            }
            disc(p, &at, c, vec2(rx + 0.030, ry * o + 0.030), line);
            // A lash at the outer corner.
            pen(p, &at, &[c + vec2(s * rx * 0.55, ry * o * 0.93), c + vec2(s * rx * 1.12, ry * o * 0.62), c + vec2(s * (rx + 0.075), ry * o * 0.72 + 0.03)], 0.020, line);
            disc(p, &at, c, vec2(rx, ry * o), fur.iris[0]);
            // Brighter towards the bottom of the iris.
            let mut m = Mesh::default();
            m.colored_vertex(at(c), fur.iris[0].lerp_to_gamma(fur.iris[1], 0.45));
            for i in 0..24u32 {
                let a = i as f32 / 24.0 * TAU;
                m.colored_vertex(at(c + vec2(a.cos() * rx, a.sin() * ry * o) * 0.94), fur.iris[0].lerp_to_gamma(fur.iris[1], 0.5 - 0.5 * a.sin()));
                m.add_triangle(0, 1 + i, 1 + (i + 1) % 24);
            }
            p.add(m);
            let big = q.pupil;
            let pr = vec2(rx * (0.36 + 0.42 * big), ry * (0.62 + 0.20 * big) * o);
            let room = vec2(rx, ry * o) * 0.97 - pr;
            disc(p, &at, c + vec2((self.look.x * 0.05).clamp(-room.x, room.x), (-self.look.y * 0.045).clamp(-room.y, room.y)), pr, PUPIL);
            disc(p, &at, c + vec2(-rx * 0.30, ry * 0.40 * o), vec2(0.052, 0.056 * o.max(0.5)), Color32::WHITE);
            disc(p, &at, c + vec2(rx * 0.36, -ry * 0.34 * o), vec2(0.024, 0.026), Color32::from_white_alpha(225));
        }

        // Nose, mouth and whiskers.
        let ny = -0.145 + n;
        let my = ny - 0.045;
        for s in [-1.0f32, 1.0] {
            pen(p, &at, &[vec2(f, my), vec2(f + s * 0.045, my - 0.048), vec2(f + s * 0.100, my - 0.022)], 0.0155, line);
        }
        if q.mouth > 0.05 {
            let o = q.mouth;
            let (c, r) = (vec2(f, my - 0.062 - 0.045 * o), vec2(0.070 + 0.025 * o, 0.022 + 0.085 * o));
            disc(p, &at, c, r + Vec2::splat(0.022), line);
            disc(p, &at, c, r, MOUTH);
            disc(p, &at, c - vec2(0.0, r.y * 0.45), vec2(r.x * 0.68, r.y * 0.5), TONGUE);
        }
        if q.tongue > 0.05 {
            let c = vec2(f, my - 0.055 - 0.03 * q.tongue);
            disc(p, &at, c, vec2(0.056, 0.05 * q.tongue + 0.014), line);
            disc(p, &at, c, vec2(0.042, 0.05 * q.tongue), TONGUE);
        }
        let nose = [vec2(f - 0.038, ny + 0.018), vec2(f + 0.038, ny + 0.018), vec2(f, ny - 0.022)].map(at).to_vec();
        p.add(Shape::Path(egui::epaint::PathShape { points: nose, closed: true, fill: NOSE, stroke: Stroke::new(0.036 * S, NOSE).into() }));
        for s in [-1.0f32, 1.0] {
            for k in [0.0f32, 1.0] {
                let x = f + s * 0.42;
                let v = [vec2(x, -0.155 - 0.085 * k + n), vec2(x + s * 0.17, -0.135 - 0.10 * k + n), vec2(x + s * 0.30, -0.145 - 0.125 * k + n)];
                pen(p, &at, &v, 0.008, Color32::from_rgb(255, 250, 240).gamma_multiply(0.92));
            }
        }
    }
}

/// Sitting for its picture in a box, `at` being the middle of the floor.
pub(super) fn portrait(p: &Painter, at: Pos2, now: f64, glad: bool) {
    let t = now as f32;
    let q = if glad { greet(t) } else { sit(t) };
    let c = Cat { q, joy: if glad { 1.0 } else { 0.0 }, ..Cat::default() };
    c.draw(p, at - vec2(0.0, FLOOR));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pet() -> Pet {
        Pet { kind: CAT, ..Pet::default() }
    }
    fn far(a: &Q, b: &Q) -> f32 {
        let v = |q: &Q| -> Vec<f32> {
            let mut v = vec![q.hip.x, q.hip.y, q.chest.x, q.chest.y, q.head.x, q.head.y, q.up, q.tilt, q.ears[0], q.ears[1]];
            v.extend(q.feet.iter().flat_map(|f| [f.x, f.y]));
            v
        };
        v(a).iter().zip(v(b)).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
    }
    #[test]
    fn never_jumps_and_stays_on_its_plank() {
        let hook = pos2(300.0, 100.0);
        for act in ACTS {
            for dt in [1.0 / 165.0, 1.0 / 60.0] {
                let mut p = pet();
                let (mut was, mut wide, mut moved) = (None::<(Q, f32)>, 0.0f32, 0.0f32);
                for i in 0..(9.0 / dt) as u32 {
                    let t = (i as f32 * dt) as f64;
                    if t >= 1.5 && t - (dt as f64) < 1.5 {
                        p.play(t, act);
                    }
                    p.step(dt, t, hook, true, Mood::Calm, None, None);
                    let c = &p.cat;
                    if let Some((q, x)) = was {
                        assert!(far(&q, &c.q) < 9.5 * dt, "{act:?} at {t:.2}: {} in {:?}", far(&q, &c.q), c.clip);
                        assert!((c.x - x).abs() < 130.0 * dt, "{act:?} at {t:.2} x {} {}", x, c.x);
                        moved += (c.x - x).abs();
                    }
                    was = Some((c.q, c.x));
                    wide = wide.max(c.x.abs());
                }
                assert!(wide <= RANGE && moved > 10.0 * K, "{act:?} {wide} {moved}");
            }
        }
    }
    #[test]
    fn feet_stay_put_while_they_carry() {
        let hook = pos2(300.0, 100.0);
        let (mut p, dt) = (pet(), 1.0 / 165.0);
        let (mut seen, mut slip) = (0, 0.0f32);
        let mut was: Option<([Vec2; 4], f32)> = None;
        for i in 0..1500 {
            let t = i as f64 * dt;
            if i == 200 {
                p.play(t, Look);
            }
            p.step(dt as f32, t, hook, true, Mood::Calm, None, None);
            let c = &p.cat;
            if c.gait > 0.97 && c.face.abs() == 1.0 {
                if let Some((f, x)) = was {
                    for k in 0..4 {
                        if f[k].y == 0.0 && c.q.feet[k].y == 0.0 {
                            slip = slip.max(((c.x - x) + (c.q.feet[k].x - f[k].x) * S * c.face).abs());
                            seen += 1;
                        }
                    }
                }
                was = Some((c.q.feet, c.x));
            } else {
                was = None;
            }
        }
        assert!(seen > 200 && slip < 0.03, "{seen} {slip}");
    }
    #[test]
    fn held_and_let_go() {
        let hook = pos2(300.0, 100.0);
        let (mut p, dt) = (pet(), 1.0 / 60.0);
        for i in 0..400 {
            let hand = (120..260).contains(&i).then_some(pos2(290.0, 100.0 + 18.0 * K));
            p.step(dt, (i as f32 * dt) as f64, hook, true, Mood::Calm, hand, hand);
            if i == 250 {
                assert!(p.cat.clip == Clip::Hang && p.cat.fall.0 < -4.0 * K, "{:?}", p.cat.fall);
            }
        }
        assert!(p.cat.fall.0 == 0.0 && p.cat.clip != Clip::Hang && p.cat.jelly.0.abs() < 0.05);
    }
    #[test]
    fn draws_closed_shapes() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            let p = ctx.debug_painter();
            let count = std::cell::Cell::new(0);
            // A ring with a hole: two edges, both closed.
            blob(&p, PUPIL, &|v| pos2(v.x, v.y), vec2(-1.2, -1.2), vec2(1.2, 1.2), vec2(0.0, 1.0), |x| (x.length() - 0.7).abs() - 0.2, |_, _, _| { count.set(count.get() + 1); GINGER.base });
            assert!(count.get() > 200);
            ctx.graphics(|g| {
                let lines: Vec<usize> = g.get(p.layer_id()).unwrap().all_entries().filter_map(|s| if let Shape::Path(x) = &s.shape { assert!(x.closed); Some(x.points.len()) } else { None }).collect();
                assert!(lines.len() == 2 && lines.iter().all(|n| *n > 40), "{lines:?}");
            });
        });
    }
}
