//! What the person changed, with the old and new value of each thing.

use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Debug)]
pub struct StyleChange {
    pub old: String,
    pub new: String,
    /// What the item's own style attribute said before, so it can be put back exactly.
    pub inline: (String, String),
}

#[derive(Clone, PartialEq, Debug)]
pub struct TextChange {
    pub old_html: String,
    pub new_html: String,
    /// The original with tidy spaces, to notice when the text is typed back to what it was.
    pub old_tidy: String,
}

/// Look and position belong to one screen; text belongs to the page.
#[derive(Default)]
pub struct Changes {
    pub styles: BTreeMap<(usize, u32, String), StyleChange>,
    pub texts: BTreeMap<u32, TextChange>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.styles.is_empty() && self.texts.is_empty()
    }

    pub fn of(&self, screen: usize, id: u32) -> Vec<(String, StyleChange)> {
        self.styles.iter().filter(|(k, _)| k.0 == screen && k.1 == id).map(|(k, c)| (k.2.clone(), c.clone())).collect()
    }
}

pub fn px(v: f64) -> String {
    let v = (v * 100.0).round() / 100.0;
    format!("{}px", if v == 0.0 { 0.0 } else { v })
}

/// Add a shift to a CSS "translate" value: "none" + (24, 10) -> "24px 10px".
pub fn shift(current: &str, dx: f64, dy: f64) -> String {
    let mut parts: Vec<String> = vec![];
    let mut depth = 0;
    let mut word = String::new();
    for c in current.trim().chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if c.is_whitespace() && depth == 0 {
            parts.push(std::mem::take(&mut word));
        } else {
            word.push(c);
        }
    }
    parts.push(word);
    parts.retain(|p| !p.is_empty() && p != "none");
    while parts.len() < 2 {
        parts.push("0px".into());
    }
    parts[0] = add(&parts[0], dx);
    parts[1] = add(&parts[1], dy);
    if parts.iter().all(|p| p == "0px") { "none".into() } else { parts.join(" ") }
}

fn add(part: &str, d: f64) -> String {
    let number = |s: &str| s.trim().strip_suffix("px").and_then(|n| n.trim().parse::<f64>().ok());
    if let Some(n) = number(part) {
        return px(n + d);
    }
    // "calc(-50% + 24px)": keep the first part and change only the pixels.
    let inside = part.strip_prefix("calc(").and_then(|p| p.strip_suffix(')'));
    let (base, n) = inside
        .and_then(|s| {
            let i = s.rfind([' ']).filter(|&i| i >= 2)?;
            let sign = match &s[i - 2..i] {
                " +" => 1.0,
                " -" => -1.0,
                _ => return None,
            };
            Some((s[..i - 2].to_string(), sign * number(&s[i..])?))
        })
        .unwrap_or((part.to_string(), 0.0));
    let total = n + d;
    if total == 0.0 {
        base
    } else {
        format!("calc({base} {} {})", if total < 0.0 { '-' } else { '+' }, px(total.abs()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifts_add_up() {
        assert_eq!(shift("none", 24.0, -10.5), "24px -10.5px");
        assert_eq!(shift("24px", -4.0, 0.0), "20px 0px");
        assert_eq!(shift("24px -10px", -24.0, 10.0), "none");
        assert_eq!(shift("-50% -50%", 8.0, 0.0), "calc(-50% + 8px) -50%");
        assert_eq!(shift("calc(-50% + 8px) -50%", -10.0, 3.0), "calc(-50% - 2px) calc(-50% + 3px)");
        assert_eq!(shift("calc(-50% + 8px) -50%", -8.0, 0.0), "-50% -50%");
    }

    #[test]
    fn no_minus_zero() {
        assert_eq!(px(-0.001), "0px");
    }
}
