//! Where a song is, for players that don't say. Windows passes on whatever the player reports, and
//! some report nothing but zeros. For those the time since the song began is counted here.

/// What the player says, before deciding whether to believe it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Report {
    pub pos: f64,
    pub dur: f64,
    /// Seconds since `pos` was true, if the player stamped it.
    pub age: Option<f64>,
}

#[derive(Default)]
pub struct Clock {
    pos: f64,
    raw: f64,
    at: f64,
    playing: bool,
    /// When the song's title appeared, while its sound may still be on the way.
    fresh: Option<f64>,
    /// When this song began to sound.
    since: f64,
    /// The loudness meter has shown something at least once.
    heard: bool,
}

impl Clock {
    /// Position now, and whether it was counted here rather than told by the player.
    pub fn step(&mut self, new_song: bool, playing: bool, r: Report, now: f64) -> (f64, bool) {
        let empty = r.pos <= 0.0 && r.dur <= 0.0;
        let counted = empty || r.age.is_none();
        if !counted {
            self.pos = r.pos + if playing { r.age.unwrap_or(0.0) } else { 0.0 };
        } else if new_song || r.pos != self.raw {
            self.pos = r.pos;
        } else if self.playing {
            // Counts what has passed since the last look, so a pause simply adds nothing.
            self.pos += now - self.at;
        }
        (self.raw, self.at, self.playing) = (r.pos, now, playing);
        (self.pos, counted)
    }

    /// The song's sound may still be on the way, so it is worth listening often.
    pub fn listening(&self) -> bool {
        self.fresh.is_some()
    }
    /// A new title shows up while the song is still loading, and counting from then puts the lyrics ahead
    /// of the voice. Holds the count at zero until something sounds. `peak` is the loudness right now.
    pub fn waits(&mut self, new_song: bool, playing: bool, peak: Option<f32>, now: f64) -> bool {
        if new_song {
            (self.fresh, self.since) = (Some(now), now);
        }
        let Some(peak) = peak else { return false };
        let sound = peak > 1e-5;
        self.heard |= sound;
        let Some(from) = self.fresh else { return false };
        // The end of the song before may ring on a moment, so silence soon after counts too.
        if now - from > if self.heard { 20.0 } else { 4.0 } || sound && now - self.since > 3.0 {
            self.fresh = None;
        } else if !sound && playing {
            (self.pos, self.since) = (0.0, now);
            return true;
        }
        false
    }
}

/// Time since the nearest refresh. A wait that ends a hair early belongs to the refresh about to come,
/// not to the one before.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn since_refresh(since: f64, period: f64) -> f64 {
    (since + period * 0.25).rem_euclid(period) - period * 0.25
}

/// The ways of waiting for the screen. Which one is steady depends on the machine: one that keeps time on
/// one graphics driver misses a third of the refreshes on another.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Beat {
    /// The compositor's own clock, on Windows 11.
    Compositor,
    /// The screen's vertical blank.
    Blank,
    /// "Everything drawn so far has been shown."
    Flush,
}

pub const BEATS: [Beat; 3] = [Beat::Compositor, Beat::Blank, Beat::Flush];

#[derive(Default)]
/// Watches how often frames come late, moves to the next way of waiting when the present one does badly,
/// and stays with the best once all have had a turn.
pub struct Pacer {
    on: usize,
    seen: u32,
    late: u32,
    /// Share of late frames for each way tried, over 1 when it didn't work at all.
    score: [Option<f32>; BEATS.len()],
    settled: bool,
    pub fixed: Option<Beat>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Pacer {
    const TRIAL: u32 = 150;
    pub fn beat(&self) -> Beat {
        self.fixed.unwrap_or(BEATS[self.on])
    }
    /// A frame came `gap` seconds after the one before, when one refresh lasts `period`.
    pub fn frame(&mut self, gap: f64, period: f64) {
        if self.settled || self.fixed.is_some() {
            return;
        }
        self.seen += 1;
        // Too soon is as bad: a wait that returns at once isn't one.
        self.late += !(0.4..1.5).contains(&(gap / period)) as u32;
        if self.seen >= Self::TRIAL {
            self.judge(self.late as f32 / self.seen as f32);
        }
    }
    pub fn about(&self) -> String {
        format!("{:?} settled {} score {:?}", self.beat(), self.settled, self.score)
    }
    /// This way of waiting doesn't exist here.
    pub fn broken(&mut self) {
        if self.fixed.is_none() {
            self.judge(2.0);
        }
    }
    fn judge(&mut self, score: f32) {
        self.score[self.on] = Some(score);
        (self.seen, self.late) = (0, 0);
        if score < 0.04 {
            self.settled = true;
        } else if let Some(next) = self.score.iter().position(|s| s.is_none()) {
            self.on = next;
        } else {
            let best = |a: &usize, b: &usize| self.score[*a].unwrap_or(9.0).total_cmp(&self.score[*b].unwrap_or(9.0));
            self.on = (0..BEATS.len()).min_by(best).unwrap_or(0);
            // Three failures would mean nothing here can wait; the caller sleeps instead.
            self.settled = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NOTHING: Report = Report { pos: 0.0, dur: 0.0, age: None };
    #[test]
    fn counts_for_a_silent_player() {
        let mut c = Clock::default();
        assert_eq!(c.step(true, true, NOTHING, 100.0), (0.0, true));
        assert_eq!(c.step(false, true, NOTHING, 110.0), (10.0, true));
        // Paused at 110, back at 150, looked at again at 155.
        assert_eq!(c.step(false, false, NOTHING, 110.0).0, 10.0);
        assert_eq!(c.step(false, true, NOTHING, 150.0).0, 10.0);
        assert_eq!(c.step(false, true, NOTHING, 155.0).0, 15.0);
        assert_eq!(c.step(true, true, NOTHING, 156.0).0, 0.0);
        // A stamp on an empty timeline means nothing.
        assert!(c.step(false, true, Report { age: Some(3.0), ..NOTHING }, 157.0).1);
    }
    #[test]
    fn believes_a_player_that_talks() {
        let mut c = Clock::default();
        let r = Report { pos: 30.0, dur: 200.0, age: Some(2.0) };
        assert_eq!(c.step(true, true, r, 5.0), (32.0, false));
        assert_eq!(c.step(false, false, r, 50.0), (30.0, false));
        // The very start of a song is a real zero when the length is known.
        assert_eq!(c.step(true, true, Report { pos: 0.0, dur: 200.0, age: Some(1.0) }, 60.0), (1.0, false));
    }
    #[test]
    fn unstamped_positions_move_between_reports() {
        let mut c = Clock::default();
        let r = |pos| Report { pos, dur: 200.0, age: None };
        assert_eq!(c.step(true, true, r(8.0), 0.0).0, 8.0);
        assert_eq!(c.step(false, true, r(8.0), 4.0).0, 12.0);
        assert_eq!(c.step(false, true, r(60.0), 5.0).0, 60.0);
    }
    #[test]
    fn keeps_the_steadiest_way_of_waiting() {
        let p = 1.0 / 165.0;
        let run = |c: &mut Pacer, late_every: usize| (1..=150).for_each(|i| c.frame(if i % late_every == 0 { p * 2.0 } else { p }, p));
        let mut c = Pacer::default();
        run(&mut c, 151);
        assert!(c.settled && c.beat() == Beat::Compositor, "good at once, so nothing else is tried");
        let mut c = Pacer::default();
        c.broken();
        assert_eq!(c.beat(), Beat::Blank);
        run(&mut c, 10);
        assert_eq!(c.beat(), Beat::Flush);
        run(&mut c, 3);
        assert_eq!((c.beat(), c.settled), (Beat::Blank, true));
        run(&mut c, 2);
        assert_eq!(c.beat(), Beat::Blank);
    }
    #[test]
    fn a_wait_that_returns_at_once_is_no_wait() {
        let mut c = Pacer::default();
        (0..150).for_each(|_| c.frame(0.001, 0.006));
        assert_eq!(c.beat(), Beat::Blank);
    }
    #[test]
    fn counting_starts_with_the_sound() {
        let mut c = Clock::default();
        let mut pos = 0.0;
        let mut look = |c: &mut Clock, new, peak, now| {
            pos = c.step(new, true, NOTHING, now).0;
            let held = c.waits(new, true, Some(peak), now);
            (if held { 0.0 } else { pos }, held)
        };
        // Title, a bit of the old song, two seconds of loading, then music.
        assert_eq!(look(&mut c, true, 0.4, 10.0), (0.0, false));
        assert_eq!(look(&mut c, false, 0.0, 10.5), (0.0, true));
        assert_eq!(look(&mut c, false, 0.0, 12.0), (0.0, true));
        assert_eq!(look(&mut c, false, 0.3, 12.25), (0.25, false));
        assert_eq!(look(&mut c, false, 0.3, 16.0), (4.0, false));
        assert_eq!(look(&mut c, false, 0.0, 30.0), (18.0, false), "a silent bar later on is part of the song");
        // Nothing to hear for long: count anyway.
        assert!(look(&mut c, true, 0.0, 100.0).1);
        assert!(!look(&mut c, false, 0.0, 121.0).1);
    }
    #[test]
    fn refresh_phase() {
        let p = 1.0 / 144.0;
        for (since, want) in [(0.0, 0.0), (0.001, 0.001), (p * 7.0 + 0.001, 0.001), (p - 0.0005, -0.0005), (-0.0005, -0.0005)] {
            assert!((since_refresh(since, p) - want).abs() < 1e-9);
        }
    }
}
