//! Calculator: `+ - * / ^ %`, parentheses, functions, `15% of 85`, `√144`.

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Name(String),
    Op(char),
}

fn lex(s: &str) -> Option<Vec<Tok>> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let mut n = String::new();
            while i < chars.len() {
                let d = chars[i];
                let thousands = d == ','
                    && chars.get(i + 1..i + 4).is_some_and(|g| g.iter().all(char::is_ascii_digit));
                if d.is_ascii_digit() || d == '.' {
                    n.push(d);
                } else if !thousands {
                    break;
                }
                i += 1;
            }
            out.push(Tok::Num(n.parse().ok()?));
        } else if c.is_ascii_alphabetic() {
            let mut n = String::new();
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                n.push(chars[i].to_ascii_lowercase());
                i += 1;
            }
            // `3 x 4` means multiply.
            out.push(if n == "x" { Tok::Op('*') } else { Tok::Name(n) });
        } else {
            let op = match c {
                '×' => '*',
                '÷' => '/',
                '−' => '-',
                '+' | '-' | '*' | '/' | '^' | '%' | '(' | ')' | '√' => c,
                _ => return None,
            };
            out.push(Tok::Op(op));
            i += 1;
        }
    }
    Some(out)
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    depth: usize,
}

/// A value, and whether it was written as a percentage.
type Val = (f64, bool);

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn eat(&mut self, op: char) -> bool {
        if self.peek() == Some(&Tok::Op(op)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Option<f64> {
        let (mut v, pct) = self.term()?;
        if pct {
            v /= 100.0;
        }
        loop {
            let sign = if self.eat('+') {
                1.0
            } else if self.eat('-') {
                -1.0
            } else {
                return Some(v);
            };
            let (rhs, pct) = self.term()?;
            // `200 + 10%` adds ten percent of 200.
            v += sign * if pct { v * rhs / 100.0 } else { rhs };
        }
    }

    fn term(&mut self) -> Option<Val> {
        let mut v = self.unary()?;
        loop {
            let scale = |p: Val| if p.1 { p.0 / 100.0 } else { p.0 };
            if self.eat('*') {
                let r = self.unary()?;
                v = (scale(v) * scale(r), false);
            } else if self.eat('/') {
                let r = self.unary()?;
                v = (scale(v) / scale(r), false);
            } else if self.peek() == Some(&Tok::Name("of".into())) && v.1 {
                self.pos += 1;
                let r = self.unary()?;
                v = (v.0 / 100.0 * scale(r), false);
            } else if self.peek() == Some(&Tok::Name("mod".into())) {
                self.pos += 1;
                let r = self.unary()?;
                v = (scale(v) % scale(r), false);
            } else if self.peek() == Some(&Tok::Op('(')) {
                let r = self.unary()?;
                v = (scale(v) * scale(r), false);
            } else {
                return Some(v);
            }
        }
    }

    fn unary(&mut self) -> Option<Val> {
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let r = if self.eat('-') {
            self.unary().map(|(v, p)| (-v, p))
        } else if self.eat('+') {
            self.unary()
        } else {
            self.power()
        };
        self.depth -= 1;
        r
    }

    fn power(&mut self) -> Option<Val> {
        let mut v = self.atom()?;
        if self.eat('%') {
            v.1 = true;
        }
        if self.eat('^') {
            let (e, p) = self.unary()?;
            let e = if p { e / 100.0 } else { e };
            let base = if v.1 { v.0 / 100.0 } else { v.0 };
            v = (base.powf(e), false);
        }
        Some(v)
    }

    fn atom(&mut self) -> Option<Val> {
        let tok = self.peek()?.clone();
        self.pos += 1;
        match tok {
            Tok::Num(n) => Some((n, false)),
            Tok::Op('(') => {
                let v = self.expr()?;
                // Allow an unclosed bracket while the user is still typing.
                if !self.eat(')') && self.pos < self.toks.len() {
                    return None;
                }
                Some((v, false))
            }
            Tok::Op('√') => self.unary().map(|(v, _)| (v.sqrt(), false)),
            Tok::Name(n) => {
                let constant = match n.as_str() {
                    "pi" => Some(std::f64::consts::PI),
                    "e" => Some(std::f64::consts::E),
                    _ => None,
                };
                if let Some(c) = constant {
                    return Some((c, false));
                }
                let f: fn(f64) -> f64 = match n.as_str() {
                    "sqrt" => f64::sqrt,
                    "sin" => f64::sin,
                    "cos" => f64::cos,
                    "tan" => f64::tan,
                    "ln" => f64::ln,
                    "log" => f64::log10,
                    "abs" => f64::abs,
                    "round" => f64::round,
                    "floor" => f64::floor,
                    "ceil" => f64::ceil,
                    _ => return None,
                };
                let (v, _) = self.unary()?;
                Some((f(v), false))
            }
            _ => None,
        }
    }
}

/// Evaluate `input`, or `None` if it is not a calculation.
pub fn evaluate(input: &str) -> Option<f64> {
    let toks = lex(input.trim().trim_end_matches('='))?;
    // A plain number or word is not a calculation.
    let is_math = toks.len() > 1 && toks.iter().any(|t| matches!(t, Tok::Op(_) | Tok::Name(_)));
    if !is_math {
        return None;
    }
    let mut p = Parser { toks, pos: 0, depth: 0 };
    let v = p.expr()?;
    (p.pos == p.toks.len() && v.is_finite()).then_some(v)
}

/// Format with thousands separators and without float noise.
pub fn format(v: f64) -> String {
    if v != 0.0 && (v.abs() >= 1e15 || v.abs() < 1e-9) {
        return format!("{v:e}");
    }
    let s = format!("{v:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let (sign, s) = s.strip_prefix('-').map_or(("", s), |r| ("-", r));
    let (int, frac) = s.split_once('.').map_or((s, None), |(a, b)| (a, Some(b)));
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let sign = if grouped == "0" && frac.is_none() { "" } else { sign };
    match frac {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &str) -> Option<String> {
        evaluate(s).map(format)
    }

    #[test]
    fn examples() {
        assert_eq!(run("15% of 85").as_deref(), Some("12.75"));
        assert_eq!(run("120 × 1.08").as_deref(), Some("129.6"));
        assert_eq!(run("√144").as_deref(), Some("12"));
        assert_eq!(run("245*1.2").as_deref(), Some("294"));
        assert_eq!(run("200 + 10%").as_deref(), Some("220"));
        assert_eq!(run("(2+3)*4^2").as_deref(), Some("80"));
        assert_eq!(run("1,000 * 1000").as_deref(), Some("1,000,000"));
        assert_eq!(run("0.1+0.2").as_deref(), Some("0.3"));
        assert_eq!(run("-2^2").as_deref(), Some("-4"));
    }

    #[test]
    fn not_math() {
        for s in ["42", "chrome", "e", "report-2024.pdf", "1/0", "", "2+", "x"] {
            assert_eq!(run(s), None, "{s}");
        }
    }

    #[test]
    fn deep_nesting_is_rejected_not_crashing() {
        assert_eq!(evaluate(&"(".repeat(100_000)), None);
    }
}
