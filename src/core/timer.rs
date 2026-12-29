//! Focus / break / countdown / stopwatch, driven by whatever clock the caller passes in.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Focus,
    Break,
    Countdown,
    Stopwatch,
}

#[derive(Debug, Clone, Copy)]
pub struct Timer {
    pub mode: Mode,
    pub total: f64,
    started: Option<f64>,
    banked: f64,
}

impl Timer {
    pub fn start(mode: Mode, total: f64, now: f64) -> Self {
        Self { mode, total, started: Some(now), banked: 0.0 }
    }
    pub fn elapsed(&self, now: f64) -> f64 {
        self.banked + self.started.map_or(0.0, |s| (now - s).max(0.0))
    }
    pub fn running(&self) -> bool {
        self.started.is_some()
    }
    pub fn toggle(&mut self, now: f64) {
        self.banked = self.elapsed(now);
        self.started = if self.running() { None } else { Some(now) };
    }
    pub fn done(&self, now: f64) -> bool {
        self.mode != Mode::Stopwatch && self.elapsed(now) >= self.total
    }
    pub fn progress(&self, now: f64) -> f32 {
        if self.mode == Mode::Stopwatch { (self.elapsed(now) % 60.0 / 60.0) as f32 } else { (self.elapsed(now) / self.total.max(1.0)).min(1.0) as f32 }
    }
    pub fn face(&self, now: f64) -> String {
        let s = if self.mode == Mode::Stopwatch { self.elapsed(now).floor() } else { (self.total - self.elapsed(now)).max(0.0).ceil() } as u64;
        if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pause_keeps_time() {
        let mut t = Timer::start(Mode::Focus, 1500.0, 100.0);
        assert_eq!(t.face(100.0), "25:00");
        t.toggle(160.0);
        assert_eq!(t.face(9999.0), "24:00");
        t.toggle(10_000.0);
        assert!(!t.done(11_439.0));
        assert!(t.done(11_440.0));
        assert_eq!(Timer::start(Mode::Stopwatch, 0.0, 0.0).face(3661.0), "1:01:01");
    }
}
