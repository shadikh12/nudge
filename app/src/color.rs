//! Colours, gradients and shadows, as the browser writes them.

use crate::changes::px;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: f64,
}

pub const CLEAR: Color = Color { r: 0, g: 0, b: 0, a: 0.0 };

impl Color {
    pub fn parse(s: &str) -> Option<Color> {
        let s = s.trim();
        if s == "transparent" {
            return Some(CLEAR);
        }
        if let Some(h) = s.strip_prefix('#') {
            let long: String = if h.len() < 6 { h.chars().flat_map(|c| [c, c]).collect() } else { h.into() };
            let at = |i: usize| u8::from_str_radix(long.get(i..i + 2)?, 16).ok();
            return Some(Color { r: at(0)?, g: at(2)?, b: at(4)?, a: if long.len() >= 8 { at(6)? as f64 / 255.0 } else { 1.0 } });
        }
        let (kind, rest) = s.split_once('(')?;
        let mut words: Vec<&str> = rest.strip_suffix(')')?.split([',', ' ', '/']).filter(|w| !w.is_empty()).collect();
        let full = match kind {
            "rgb" | "rgba" => 1.0,
            "color" if words.first() == Some(&"srgb") => {
                words.remove(0);
                255.0
            }
            _ => return None,
        };
        let n = |i: usize| -> Option<f64> {
            let w = words.get(i)?;
            w.strip_suffix('%').map_or_else(|| w.parse().ok(), |p| p.parse::<f64>().ok().map(|p| p / 100.0 * if i < 3 { 255.0 / full } else { 1.0 }))
        };
        let c = |i: usize| Some((n(i)? * full).round().clamp(0.0, 255.0) as u8);
        Some(Color { r: c(0)?, g: c(1)?, b: c(2)?, a: if words.len() > 3 { n(3)?.clamp(0.0, 1.0) } else { 1.0 } })
    }

    /// The way the browser itself writes colours, so "same as before" can be noticed.
    pub fn css(&self) -> String {
        if self.a >= 1.0 {
            format!("rgb({}, {}, {})", self.r, self.g, self.b)
        } else {
            format!("rgba({}, {}, {}, {})", self.r, self.g, self.b, (self.a * 1000.0).round() / 1000.0)
        }
    }

    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// Split at commas that are not inside brackets.
pub fn split(s: &str) -> Vec<&str> {
    let (mut depth, mut from, mut out) = (0, 0, vec![]);
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(s[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(s[from..].trim());
    out
}

/// Write "rgb(255, 0, 0)" as "#ff0000" anywhere in a value: shorter and clearer in the list for Claude.
pub fn nice(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(i) = rest.find("rgb(") {
        let end = rest[i..].find(')').map(|e| i + e + 1);
        let Some(end) = end else { break };
        out.push_str(&rest[..i]);
        match Color::parse(&rest[i..end]) {
            Some(c) if c.a >= 1.0 => out.push_str(&c.hex()),
            _ => out.push_str(&rest[i..end]),
        }
        rest = &rest[end..];
    }
    out + rest
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Gradient {
    pub angle: f64,
    pub from: Color,
    pub to: Color,
}

impl Gradient {
    pub fn parse(s: &str) -> Option<Gradient> {
        let first = split(s).into_iter().find(|p| p.starts_with("linear-gradient("))?;
        let parts = split(first.strip_prefix("linear-gradient(")?.strip_suffix(')')?);
        let color = |p: &str| {
            let end = p.find(')').map_or(p.split(' ').next()?.len(), |i| i + 1);
            Color::parse(&p[..end])
        };
        let angle = match parts.first()?.trim() {
            "to top" => 0.0,
            "to right" => 90.0,
            "to left" => 270.0,
            p => p.strip_suffix("deg").and_then(|d| d.parse().ok()).unwrap_or(180.0),
        };
        let colors: Vec<Color> = parts.iter().filter_map(|p| color(p)).collect();
        (colors.len() > 1).then(|| Gradient { angle, from: colors[0], to: colors[colors.len() - 1] })
    }

    pub fn css(&self) -> String {
        format!("linear-gradient({}deg, {}, {})", self.angle, self.from.css(), self.to.css())
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shadow {
    pub color: Color,
    pub x: f64,
    pub y: f64,
    pub blur: f64,
    pub spread: f64,
}

impl Shadow {
    /// The first outer shadow, and all the other ones.
    pub fn parse(s: &str) -> (Option<Shadow>, Vec<String>) {
        let mut found = None;
        let mut rest = vec![];
        for p in split(s).into_iter().filter(|p| !p.is_empty() && *p != "none") {
            let one = || {
                let i = p.find(')')? + 1;
                let n: Vec<f64> = p[i..].split_whitespace().filter_map(|w| w.strip_suffix("px")?.parse().ok()).collect();
                (n.len() == 4 && !p.contains("inset")).then_some(Shadow { color: Color::parse(&p[..i])?, x: n[0], y: n[1], blur: n[2], spread: n[3] })
            };
            match one() {
                Some(s) if found.is_none() => found = Some(s),
                _ => rest.push(p.to_string()),
            }
        }
        (found, rest)
    }

    pub fn css(&self) -> String {
        format!("{} {} {} {} {}", self.color.css(), px(self.x), px(self.y), px(self.blur), px(self.spread))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        let red = Color { r: 255, g: 0, b: 0, a: 1.0 };
        for s in ["rgb(255, 0, 0)", "#f00", "#ff0000", "color(srgb 1 0 0)", "rgb(255 0 0 / 100%)"] {
            assert_eq!(Color::parse(s), Some(red), "{s}");
        }
        assert_eq!(Color::parse("rgba(1, 2, 3, 0.5)").unwrap().css(), "rgba(1, 2, 3, 0.5)");
        assert_eq!(Color::parse("oklch(0.7 0.1 20)"), None);
        assert_eq!(nice("1px solid rgb(255, 0, 0), rgba(0, 0, 0, 0.5) rgb(0, 0, 16)"), "1px solid #ff0000, rgba(0, 0, 0, 0.5) #000010");
    }

    #[test]
    fn gradients() {
        let g = Gradient::parse("linear-gradient(135deg, rgb(255, 0, 0) 0%, rgb(1, 1, 1) 40%, rgba(0, 0, 255, 0.5) 100%)").unwrap();
        assert_eq!((g.angle, g.to.a), (135.0, 0.5));
        assert_eq!(Gradient::parse(&g.css()), Some(g));
        assert_eq!(Gradient::parse("linear-gradient(rgb(1, 1, 1), rgb(2, 2, 2))").unwrap().angle, 180.0);
        assert_eq!(Gradient::parse("url(\"a,b\")"), None);
        assert_eq!(Gradient::parse("none"), None);
    }

    #[test]
    fn shadows() {
        let (s, rest) = Shadow::parse("rgba(0, 0, 0, 0.2) 0px 4px 6px -1px, rgb(1, 1, 1) 0px 0px 1px 0px inset");
        assert_eq!(s.unwrap().css(), "rgba(0, 0, 0, 0.2) 0px 4px 6px -1px");
        assert_eq!(rest.len(), 1);
        assert_eq!(Shadow::parse("none"), (None, vec![]));
    }
}
