//! The other shape timed lyrics come in: TTML, an XML with one `<p begin="…">` for each line.
use super::lrc::Line;

pub fn parse(src: &str) -> Vec<Line> {
    let mut out = vec![];
    let mut rest = src;
    while let Some(i) = rest.find("<p") {
        rest = &rest[i + 2..];
        let Some(end) = rest.find('>') else { break };
        let (tag, body) = (&rest[..end], &rest[end + 1..]);
        // Other names begin with a p too.
        if !tag.starts_with(|c: char| c.is_whitespace()) || tag.ends_with('/') {
            continue;
        }
        let stop = body.find("</p>").unwrap_or(body.len());
        if let Some(at) = attr(tag, "begin").and_then(clock) {
            out.push(Line { at, text: words(&body[..stop]) });
        }
        rest = &body[stop..];
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// How long the song is that these were timed to.
pub fn length(src: &str) -> Option<f64> {
    let tag = &src[src.find("<body")? + 5..];
    attr(&tag[..tag.find('>')?], "dur").and_then(clock).filter(|d| *d > 1.0)
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(i) = tag[from..].find(name).map(|i| i + from) {
        let after = tag[i + name.len()..].trim_start();
        if tag[..i].ends_with(|c: char| c.is_whitespace()) && after.starts_with('=') {
            let v = after[1..].trim_start();
            let q = v.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            return v[1..].split(q).next();
        }
        from = i + name.len();
    }
    None
}

/// "1:02:03.5", "2:03.5", "123.5" and "123.5s".
fn clock(s: &str) -> Option<f64> {
    let s = s.trim().trim_end_matches('s');
    let mut t = 0.0;
    for part in s.split(':') {
        t = t * 60.0 + part.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0)?;
    }
    Some(t)
}

/// The words of a line, without its translation and its spelling in other letters.
fn words(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    // How deep inside a span to leave out.
    let mut skip = 0;
    while let Some(i) = rest.find('<') {
        if skip == 0 {
            out.push_str(&rest[..i]);
        }
        let Some(end) = rest[i..].find('>').map(|e| e + i) else { return tidy(&out) };
        let tag = &rest[i + 1..end];
        rest = &rest[end + 1..];
        if tag.starts_with("span") && !tag.ends_with('/') {
            let role = attr(tag, "ttm:role").unwrap_or("");
            if skip > 0 || role == "x-translation" || role == "x-roman" {
                skip += 1;
            }
        } else if tag.starts_with("/span") && skip > 0 {
            skip -= 1;
        } else if tag.starts_with("br") {
            out.push(' ');
        }
    }
    if skip == 0 {
        out.push_str(rest);
    }
    tidy(&out)
}

fn tidy(s: &str) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    let mut rest = s.as_str();
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let c = rest.find(';').filter(|e| *e <= 8).and_then(|e| {
            let name = &rest[1..e];
            let c = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let n = name.strip_prefix('#')?;
                    let n = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?;
                    char::from_u32(n)?
                }
            };
            Some((c, e + 1))
        });
        let (c, n) = c.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[n..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    fn line(at: f64, text: &str) -> Line {
        Line { at, text: text.into() }
    }
    #[test]
    fn song_length() {
        assert_eq!(length(r#"<tt><head/><body dur="3:53.5" x="1"><p begin="1">a</p></body></tt>"#), Some(233.5));
        assert!(length("<body><p begin='1' dur='9'>a</p>").is_none() && length("<body dur='0'>").is_none() && length("<body dur='9").is_none() && length("").is_none());
    }
    #[test]
    fn lines_and_words() {
        let src = r#"<tt xmlns="x"><head><metadata><pp begin="9s">bỏ</pp></metadata></head><body><div begin="1.0">
            <p begin="00:01:02.500" end="1:05"><span begin="1:02.5" end="1:03">Dòng</span> <span begin="1:03">mẫu</span> <span ttm:role="x-bg">(<span begin="1:04">phụ</span>)</span><span ttm:role="x-translation" xml:lang="en">sample <span>two</span></span></p>
            <p begin="2.25s" ttm:agent='v1'>Mẫu &amp; m&#7851;u<br/>một</p><p end="3"/><p>không giờ</p><p begin="sai">sai giờ</p>
            </div></body></tt>"#;
        assert_eq!(parse(src), [line(2.25, "Mẫu & mẫu một"), line(62.5, "Dòng mẫu (phụ)")]);
    }
    #[test]
    fn broken_ones_do_no_harm() {
        for s in ["", "<p", "<p begin", "<p begin=\"1\"", "<p begin=\"1\">a", "<p begin=1>a</p>", "<p begin=\"1\"><span", "&", "<p begin=\"1\">&;&#;&#x110000;&ẫẫẫẫ;</p>"] {
            let _ = parse(s);
        }
        assert_eq!(parse("<p begin=\"1\">a &b; ẫ&</p>"), [line(1.0, "a &b; ẫ&")]);
    }
}
