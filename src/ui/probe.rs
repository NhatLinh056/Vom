//! Finds out where frames go on a particular machine. Runs only in a copy named "…do-lag.exe": it moves the
//! notch about for half a minute in several ways, timing every step, and writes the numbers beside itself.
//! Nothing about the person or what is on the screen is recorded.
use crate::core::clock::Beat;
use std::{fmt::Write, path::PathBuf, time::Instant};

/// How a stretch of the test waits for the screen, and whether the window keeps its cut-out.
#[derive(Clone, Copy, PartialEq)]
pub struct Way {
    pub name: &'static str,
    pub beat: Beat,
    pub cut: bool,
}

pub const WAYS: [Way; 5] = [
    Way { name: "compositor clock", beat: Beat::Compositor, cut: true },
    Way { name: "vertical blank", beat: Beat::Blank, cut: true },
    Way { name: "flush", beat: Beat::Flush, cut: true },
    Way { name: "compositor clock, whole window", beat: Beat::Compositor, cut: false },
    Way { name: "vertical blank, whole window", beat: Beat::Blank, cut: false },
];
const EACH: f64 = 4.5;

/// Milliseconds each part of a frame took.
#[derive(Clone, Copy, Default)]
struct Frame {
    way: usize,
    gap: f64,
    wait: f64,
    ui: f64,
    cut: f64,
    paint: f64,
}

pub struct Probe {
    path: PathBuf,
    pub about: String,
    pub pace: String,
    began: Option<f64>,
    frames: Vec<Frame>,
    now: Frame,
    hook: Instant,
    drawn: Instant,
    done: Instant,
    slow: String,
    slow_n: usize,
    stalls: String,
    wrote: Instant,
}

fn ms(a: Instant, b: Instant) -> f64 {
    b.saturating_duration_since(a).as_secs_f64() * 1000.0
}

impl Probe {
    pub fn new() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        if !exe.file_stem()?.to_string_lossy().to_lowercase().contains("do-lag") {
            return None;
        }
        let t = Instant::now();
        Some(Self { path: exe.with_extension("txt"), about: String::new(), pace: String::new(), began: None, frames: vec![], now: Frame::default(), hook: t, drawn: t, done: t, slow: String::new(), slow_n: 0, stalls: String::new(), wrote: t })
    }

    /// Which way is being tried, and how far into it.
    pub fn way(&self, now: f64) -> Option<(usize, f64)> {
        let t = now - self.began?;
        let i = (t / EACH) as usize;
        (t >= 0.0 && i < WAYS.len()).then_some((i, t - i as f64 * EACH))
    }

    pub fn begin(&mut self, now: f64) {
        self.began.get_or_insert(now);
    }

    /// The last frame has reached the screen and the next is about to be waited for.
    pub fn waiting(&mut self, flowing: bool) {
        let t = Instant::now();
        self.now.paint = ms(self.done, t);
        if flowing && self.now.way == 99 && self.now.paint > 25.0 && self.slow_n < 400 {
            self.slow_n += 1;
            let _ = writeln!(self.slow, "shown {:.0} ms late", self.now.paint);
        }
        self.hook = t;
    }

    pub fn start(&mut self, now: f64) {
        let t = Instant::now();
        let gap = ms(self.drawn, t);
        // The numbers in hand belong to the frame before; its gap is the time until this one.
        self.now.gap = gap;
        if gap > 100.0 && self.way(now).is_some() {
            let f = self.now;
            let _ = writeln!(self.stalls, "stall {gap:.0} ms in way {}: wait {:.1} ui {:.1} cut {:.1} paint {:.1}", f.way, f.wait, f.ui, f.cut, f.paint);
        }
        match self.way(now) {
            Some((way, into)) if into > 0.4 && self.now.way == way => self.frames.push(self.now),
            _ => {}
        }
        self.now = Frame { way: self.way(now).map_or(99, |w| w.0), wait: ms(self.hook, t), ..Default::default() };
        self.drawn = t;
    }

    /// Time spent telling Windows about the window's outline; part of `ui`.
    pub fn cut(&mut self, spent: std::time::Duration) {
        self.now.cut = spent.as_secs_f64() * 1000.0;
    }

    /// `what` says what was on the notch, for slow frames in ordinary use after the test.
    pub fn end(&mut self, now: f64, hz: f64, what: impl Fn() -> String) {
        self.done = Instant::now();
        self.now.ui = ms(self.drawn, self.done);
        if self.began.is_some() && self.way(now).is_none() && self.slow_n < 400 && (self.now.ui > 8.0 || (self.now.wait > 4600.0 / hz)) {
            self.slow_n += 1;
            let f = self.now;
            let _ = writeln!(self.slow, "{now:.2}s wait {:.1} ui {:.1} cut {:.1} | {}", f.wait, f.ui, f.cut, what());
        }
        if self.began.is_some() && self.way(now).is_none() && self.wrote.elapsed().as_secs() >= 5 {
            self.wrote = Instant::now();
            let (path, text) = (self.path.clone(), self.report(hz));
            std::thread::spawn(move || std::fs::write(path, text));
        }
    }

    fn report(&self, hz: f64) -> String {
        let ram = crate::platform::memory();
        let mut s = format!("{}ram {:.0} MB, own {:.0} MB\nhz {hz:.2}\npace {}\n{}", self.about, ram.0, ram.1, self.pace, self.stalls);
        for (i, w) in WAYS.iter().enumerate() {
            let f: Vec<&Frame> = self.frames.iter().filter(|f| f.way == i).collect();
            if f.is_empty() {
                continue;
            }
            let late = f.iter().filter(|f| f.gap > 1500.0 / hz).count();
            let _ = writeln!(s, "\n{}: {} frames, {late} late", w.name, f.len());
            let parts: [(&str, fn(&Frame) -> f64); 5] = [("gap", |f| f.gap), ("wait", |f| f.wait), ("ui", |f| f.ui), ("cut", |f| f.cut), ("paint", |f| f.paint)];
            for (name, get) in parts {
                let mut v: Vec<f64> = f.iter().map(|f| get(f)).collect();
                v.sort_by(f64::total_cmp);
                let at = |q: f64| v[((v.len() - 1) as f64 * q) as usize];
                let _ = writeln!(s, "  {name:5} p5 {:.2}  p50 {:.2}  p95 {:.2}  p99 {:.2}  max {:.2}", at(0.05), at(0.5), at(0.95), at(0.99), at(1.0));
            }
        }
        let _ = writeln!(s, "\nslow in use: {}\n{}\nway gap wait ui cut paint", self.slow_n, self.slow);
        for f in &self.frames {
            let _ = writeln!(s, "{} {:.2} {:.2} {:.2} {:.2} {:.2}", f.way, f.gap, f.wait, f.ui, f.cut, f.paint);
        }
        s
    }
}
