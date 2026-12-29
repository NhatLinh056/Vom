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

#[cfg(test)]
mod tests {
    use super::*;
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
