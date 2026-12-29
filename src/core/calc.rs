//! Quick maths and currency phrases typed into the Ask box.

/// Evaluates an arithmetic expression. `None` when the text isn't one.
pub fn eval(src: &str) -> Option<f64> {
    let s: Vec<char> = src.trim().trim_end_matches('=').chars().filter(|c| !c.is_whitespace()).collect();
    // A bare number is not a question.
    if s.is_empty() || !s.iter().any(|c| "+-*/^%×÷(".contains(*c)) || !s.iter().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut p = Parser { s, i: 0, depth: 0 };
    let v = p.sum()?.0;
    (p.i == p.s.len() && v.is_finite()).then_some(v)
}

struct Parser {
    s: Vec<char>,
    i: usize,
    depth: u32,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }
    /// The bool says "this was a bare percentage", so 200+10% is 220.
    fn sum(&mut self) -> Option<(f64, bool)> {
        let (mut a, mut pct) = self.product()?;
        while let Some(c @ ('+' | '-')) = self.peek() {
            self.i += 1;
            let (b, is_pct) = self.product()?;
            let b = if is_pct { a * b } else { b };
            a = if c == '+' { a + b } else { a - b };
            pct = false;
        }
        Some((a, pct))
    }
    fn product(&mut self) -> Option<(f64, bool)> {
        let (mut a, mut pct) = self.unary()?;
        while let Some(c @ ('*' | '/' | '×' | '÷')) = self.peek() {
            self.i += 1;
            let b = self.unary()?.0;
            a = if matches!(c, '*' | '×') { a * b } else { a / b };
            pct = false;
        }
        Some((a, pct))
    }
    fn unary(&mut self) -> Option<(f64, bool)> {
        self.depth += 1;
        if self.depth > 200 {
            return None;
        }
        let r = match self.peek()? {
            '-' => {
                self.i += 1;
                self.unary().map(|(v, p)| (-v, p))
            }
            '+' => {
                self.i += 1;
                self.unary()
            }
            _ => self.power(),
        };
        self.depth -= 1;
        r
    }
    fn power(&mut self) -> Option<(f64, bool)> {
        let mut a = self.atom()?;
        if self.peek() == Some('^') {
            self.i += 1;
            a = a.powf(self.unary()?.0);
        }
        if self.peek() == Some('%') {
            self.i += 1;
            return Some((a / 100.0, true));
        }
        Some((a, false))
    }
    fn atom(&mut self) -> Option<f64> {
        let c = self.peek()?;
        if c == '(' {
            self.i += 1;
            let v = self.sum()?.0;
            if self.peek()? != ')' {
                return None;
            }
            self.i += 1;
            return Some(v);
        }
        if c.is_ascii_alphabetic() {
            let mut name = String::new();
            while let Some(c) = self.peek().filter(|c| c.is_ascii_alphabetic()) {
                name.push(c.to_ascii_lowercase());
                self.i += 1;
            }
            if name == "pi" {
                return Some(std::f64::consts::PI);
            }
            if self.peek()? != '(' {
                return None;
            }
            let v = self.atom()?;
            return match name.as_str() {
                "sqrt" => Some(v.sqrt()),
                "sin" => Some(v.to_radians().sin()),
                "cos" => Some(v.to_radians().cos()),
                "tan" => Some(v.to_radians().tan()),
                "ln" => Some(v.ln()),
                "log" => Some(v.log10()),
                "abs" => Some(v.abs()),
                _ => None,
            };
        }
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.' || c == ',') {
            self.i += 1;
        }
        number(&self.s[start..self.i].iter().collect::<String>())
    }
}

/// Reads "1,000.5", "1.000.000", "1.000,5" and "3,5".
pub fn number(s: &str) -> Option<f64> {
    if !s.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let (dots, commas) = (s.matches('.').count(), s.matches(',').count());
    let clean = match (dots, commas) {
        (0, 0) | (1, 0) => s.to_string(),
        (_, 0) => s.replace('.', ""),
        (0, 1) if s.split(',').nth(1).is_some_and(|t| t.len() == 3) => s.replace(',', ""),
        (0, 1) => s.replace(',', "."),
        (0, _) => s.replace(',', ""),
        _ if s.rfind('.') > s.rfind(',') => s.replace(',', ""),
        _ => s.replace('.', "").replace(',', "."),
    };
    clean.parse().ok()
}

const CODES: [&str; 32] = [
    "usd", "vnd", "eur", "gbp", "jpy", "krw", "cny", "twd", "hkd", "sgd", "thb", "idr", "myr", "php", "lak", "khr", "mmk", "inr", "aud", "nzd",
    "cad", "chf", "sek", "nok", "dkk", "pln", "czk", "rub", "try", "aed", "brl", "mxn",
];

/// "100 usd to vnd", "2tr vnd sang eur" as (amount, from, to).
pub fn currency(src: &str) -> Option<(f64, String, String)> {
    let low = src.trim().to_lowercase().replace('$', " usd ").replace('€', " eur ").replace('₫', " vnd ");
    let mut spaced = String::new();
    let mut prev = ' ';
    for c in low.chars() {
        if prev.is_ascii_digit() && c.is_alphabetic() {
            spaced.push(' ');
        }
        spaced.push(c);
        prev = c;
    }
    let mut amount = None;
    let mut mult = 1.0;
    let mut codes: Vec<String> = vec![];
    for t in spaced.split_whitespace() {
        match t {
            "to" | "sang" | "ra" | "in" | "bằng" | "=" | "đổi" => {}
            "k" | "nghìn" | "ngàn" => mult = 1e3,
            "tr" | "triệu" | "m" => mult = 1e6,
            "tỷ" | "tỉ" => mult = 1e9,
            "đ" | "đồng" => codes.push("VND".into()),
            "đô" | "đôla" => codes.push("USD".into()),
            _ if amount.is_none() && t.starts_with(|c: char| c.is_ascii_digit()) => amount = Some(number(t)?),
            _ if CODES.contains(&t) => codes.push(t.to_uppercase()),
            _ => return None,
        }
    }
    if codes.len() == 1 {
        let other = if codes[0] == "VND" { "USD" } else { "VND" };
        codes.push(String::from(other));
    }
    (codes.len() == 2).then(|| ()).and(amount).map(|a| (a * mult, codes[0].clone(), codes[1].clone()))
}

/// 1234567.891 as "1.234.567,89", the way Vietnamese readers write it.
pub fn pretty(v: f64) -> String {
    let digits = if v.abs() >= 1000.0 { 2 } else { 6 };
    let s = format!("{:.*}", digits, v.abs());
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    let frac = frac.trim_end_matches('0');
    if !frac.is_empty() {
        out = format!("{out},{frac}");
    }
    if v < 0.0 && out != "0" { format!("-{out}") } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arithmetic() {
        for (s, v) in [("2+3*4", 14.0), ("(2+3)*4", 20.0), ("-2^2", -4.0), ("2^3^2", 512.0), ("10/4", 2.5),
            ("200+10%", 220.0), ("200*10%", 20.0), ("15%*200", 30.0), ("sqrt(16)+1", 5.0), ("3,5*2", 7.0),
            ("1.000.000/4", 250000.0), ("2 × 3 =", 6.0), ("2*-3", -6.0)] {
            let got = eval(s).unwrap_or(f64::NAN);
            assert!((got - v).abs() < 1e-9, "{s} gave {got}");
        }
    }
    #[test]
    fn not_arithmetic() {
        for s in ["", "42", "hello", "2+", "(2+3", "1/0", "what is 2+2", "c++", "()", "2 3 +"] {
            assert_eq!(eval(s), None, "{s}");
        }
        assert_eq!(eval(&"(".repeat(100_000)), None);
        assert_eq!(eval(&format!("1+{}1", "-".repeat(100_000))), None);
    }
    #[test]
    fn money() {
        assert_eq!(currency("100 usd to vnd"), Some((100.0, "USD".into(), "VND".into())));
        assert_eq!(currency("2tr vnd sang eur"), Some((2e6, "VND".into(), "EUR".into())));
        assert_eq!(currency("$50"), Some((50.0, "USD".into(), "VND".into())));
        assert_eq!(currency("500k đ"), Some((5e5, "VND".into(), "USD".into())));
        assert_eq!(currency("mua 2 cam"), None);
        assert_eq!(currency("usd vnd"), None);
    }
    #[test]
    fn formatting() {
        assert_eq!(pretty(1234567.891), "1.234.567,89");
        assert_eq!(pretty(-0.5), "-0,5");
        assert_eq!(pretty(100.0), "100");
    }
}
