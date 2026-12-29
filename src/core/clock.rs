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
}

/// Time since the nearest refresh. A wait that ends a hair early belongs to the refresh about to come,
/// not to the one before.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn since_refresh(since: f64, period: f64) -> f64 {
    (since + period * 0.25).rem_euclid(period) - period * 0.25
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
    fn refresh_phase() {
        let p = 1.0 / 144.0;
        for (since, want) in [(0.0, 0.0), (0.001, 0.001), (p * 7.0 + 0.001, 0.001), (p - 0.0005, -0.0005), (-0.0005, -0.0005)] {
            assert!((since_refresh(since, p) - want).abs() < 1e-9);
        }
    }
}
