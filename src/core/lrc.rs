//! LRC timestamps. Lyric text is only ever fetched at run time, never bundled.

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub at: f64,
    pub text: String,
}

pub fn parse(src: &str) -> Vec<Line> {
    let mut out = vec![];
    for raw in src.lines() {
        let mut rest = raw.trim();
        let mut stamps = vec![];
        while let Some(end) = rest.strip_prefix('[').and_then(|r| r.find(']')) {
            match stamp(&rest[1..=end]) {
                Some(t) => stamps.push(t),
                None => break,
            }
            rest = rest[end + 2..].trim_start();
        }
        for at in stamps {
            out.push(Line { at, text: rest.trim().to_string() });
        }
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

fn stamp(s: &str) -> Option<f64> {
    let (m, s) = s.split_once(':')?;
    let (m, s): (u32, f64) = (m.parse().ok()?, s.replace(':', ".").parse().ok()?);
    (s >= 0.0 && s.is_finite()).then_some(m as f64 * 60.0 + s)
}

/// Index of the line being sung at `pos` seconds.
pub fn current(lines: &[Line], pos: f64) -> Option<usize> {
    lines.partition_point(|l| l.at <= pos).checked_sub(1)
}

/// Like `current`, but a position that wobbles around the start of a line doesn't flip back and forth.
pub fn follow(lines: &[Line], pos: f64, was: Option<usize>) -> Option<usize> {
    let now = current(lines, pos);
    match was {
        Some(w) if now == w.checked_sub(1) && lines.get(w).is_some_and(|l| l.at - pos < 0.8) => Some(w),
        _ => now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn does_not_flicker() {
        let l: Vec<Line> = (0..5).map(|i| Line { at: i as f64 * 10.0, text: i.to_string() }).collect();
        assert_eq!(follow(&l, 20.1, Some(1)), Some(2));
        assert_eq!(follow(&l, 19.8, Some(2)), Some(2), "a small step back is only noise");
        assert_eq!(follow(&l, 15.0, Some(2)), Some(1), "a real one is not");
        assert_eq!(follow(&l, 3.0, Some(4)), Some(0));
        assert_eq!(follow(&l, -0.2, Some(0)), Some(0));
        assert_eq!(follow(&l[..2], 25.0, Some(4)), Some(1), "another song's lines");
    }
    #[test]
    fn parses_and_seeks() {
        let l = parse("[ar:someone]\n[00:10.50] line A\n[00:05.00][01:00.00] line B\n[00:20.00]\nno stamp\n[é:1] x");
        assert_eq!(l.len(), 4);
        assert_eq!(l[0], Line { at: 5.0, text: "line B".into() });
        assert_eq!(l[2].text, "");
        assert_eq!(current(&l, 0.0), None);
        assert_eq!(current(&l, 10.5), Some(1));
        assert_eq!(current(&l, 999.0), Some(3));
    }
}
