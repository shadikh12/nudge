//! A small stylesheet reader. It copies a stylesheet unchanged except for:
//! - links to files, which are pointed at the copies in memory (or at nothing);
//! - `@import`, which is replaced by the imported stylesheet;
//! - screen-height units and rules. A frame is as tall as the whole page, so "100vh"
//!   must keep meaning one real screen, not the full frame.

use std::cell::RefCell;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Viewport {
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Picture,
    Font,
    Style,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum T {
    Space,
    Comment,
    Str,
    Url,
    Ident,
    At,
    Number,
    Other,
}

struct Tok<'a> {
    t: T,
    s: &'a str,
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b >= 0x80
}

/// Length of the UTF-8 character starting at `i`.
fn char_len(b: u8) -> usize {
    match b {
        0..=0xBF => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

fn eat_ident(b: &[u8], mut i: usize) -> usize {
    while i < b.len() {
        if is_ident(b[i]) {
            i += 1;
        } else if b[i] == b'\\' && i + 1 < b.len() && b[i + 1] != b'\n' {
            i += 1 + char_len(b[i + 1]);
        } else {
            break;
        }
    }
    i.min(b.len())
}

fn starts_ident(b: &[u8], i: usize) -> bool {
    let at = |k: usize| b.get(k).copied().unwrap_or(0);
    let start = |c: u8| c.is_ascii_alphabetic() || c == b'_' || c >= 0x80 || c == b'\\';
    start(at(i)) || (at(i) == b'-' && (start(at(i + 1)) || at(i + 1) == b'-'))
}

fn number_len(b: &[u8], start: usize) -> usize {
    let digit = |k: usize| b.get(k).is_some_and(|c| c.is_ascii_digit());
    let mut i = start;
    if matches!(b[i], b'+' | b'-') {
        i += 1;
    }
    let first = i;
    while digit(i) {
        i += 1;
    }
    if b.get(i) == Some(&b'.') && digit(i + 1) {
        i += 1;
        while digit(i) {
            i += 1;
        }
    }
    if i == first {
        return 0;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let sign = matches!(b.get(i + 1), Some(b'+' | b'-')) as usize;
        if digit(i + 1 + sign) {
            i += 1 + sign;
            while digit(i) {
                i += 1;
            }
        }
    }
    i - start
}

fn tokens(css: &str) -> Vec<Tok<'_>> {
    let b = css.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let start = i;
        let c = b[i];
        let t = if c.is_ascii_whitespace() {
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            T::Space
        } else if css[i..].starts_with("/*") {
            i = css[i + 2..].find("*/").map_or(b.len(), |p| i + 2 + p + 2);
            T::Comment
        } else if c == b'"' || c == b'\'' {
            i += 1;
            while i < b.len() && b[i] != c && b[i] != b'\n' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i = (i + 1).min(b.len());
            while !css.is_char_boundary(i) {
                i += 1;
            }
            T::Str
        } else if c == b'@' && starts_ident(b, i + 1) {
            i = eat_ident(b, i + 1);
            T::At
        } else if c == b'#' && b.get(i + 1).is_some_and(|c| is_ident(*c) || *c == b'\\') {
            i = eat_ident(b, i + 1);
            T::Ident
        } else if (c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.')) && number_len(b, i) > 0 {
            i += number_len(b, i);
            if starts_ident(b, i) {
                i = eat_ident(b, i);
            }
            T::Number
        } else if starts_ident(b, i) {
            i = eat_ident(b, i);
            if css[start..i].eq_ignore_ascii_case("url") && b.get(i) == Some(&b'(') {
                // Take the whole url(...), quoted or not.
                let mut j = i + 1;
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if let Some(q @ (b'"' | b'\'')) = b.get(j).copied() {
                    j += 1;
                    while j < b.len() && b[j] != q {
                        j += if b[j] == b'\\' { 2 } else { 1 };
                    }
                    j += 1;
                }
                while j < b.len() && b[j] != b')' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                i = (j + 1).min(b.len());
                while !css.is_char_boundary(i) {
                    i += 1;
                }
                T::Url
            } else {
                T::Ident
            }
        } else {
            i += char_len(c);
            T::Other
        };
        if i == start {
            i += char_len(c); // a stray character: always move forward
        }
        i = i.min(b.len());
        out.push(Tok { t, s: &css[start..i] });
    }
    out
}

/// Text of a quoted string or url(...), without quotes and escapes.
fn inner(tok: &Tok) -> String {
    let mut s = tok.s;
    if tok.t == T::Url {
        s = s[4..].strip_suffix(')').unwrap_or(&s[4..]).trim();
    }
    if let Some(q) = s.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        s = &s[1..];
        s = s.strip_suffix(q).unwrap_or(s);
    }
    unescape(s)
}

fn unescape(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut hex = String::new();
        while hex.len() < 6 && it.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
            hex.push(it.next().unwrap());
        }
        if hex.is_empty() {
            match it.next() {
                Some('\n') | None => {}
                Some(c) => out.push(c),
            }
        } else {
            if it.peek().is_some_and(|c| c.is_whitespace()) {
                it.next();
            }
            out.push(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or('\u{FFFD}'));
        }
    }
    out
}

fn px(v: f64) -> String {
    let s = format!("{v:.4}");
    format!("{}px", s.trim_end_matches('0').trim_end_matches('.'))
}

/// "50vh" -> "400px" for an 800 px tall screen. Other units are left alone.
fn number(s: &str, vp: Viewport) -> Option<String> {
    let n = number_len(s.as_bytes(), 0);
    let one = match s[n..].to_ascii_lowercase().as_str() {
        "vh" | "svh" | "lvh" | "dvh" => vp.h,
        "vmin" | "svmin" | "lvmin" | "dvmin" => vp.h.min(vp.w),
        "vmax" | "svmax" | "lvmax" | "dvmax" => vp.h.max(vp.w),
        _ => return None,
    };
    Some(px(s[..n].parse::<f64>().ok()? * one / 100.0))
}

/// Work out height and orientation rules here, because the frame itself is taller than a screen.
pub fn media(text: &str, vp: Viewport) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('(') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let end = after.find(['(', ')']);
        match end {
            Some(e) if after.as_bytes()[e] == b')' => {
                match media_feature(&after[..e], vp) {
                    Some(true) => out.push_str("(min-width:0px)"),
                    Some(false) => out.push_str("(max-width:0px)"),
                    None => out.push_str(&rest[open..open + e + 2]),
                }
                rest = &after[e + 1..];
            }
            _ => {
                out.push('(');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn media_feature(s: &str, vp: Viewport) -> Option<bool> {
    let (name, value) = s.split_once(':')?;
    let (name, value) = (name.trim().to_ascii_lowercase(), value.trim().to_ascii_lowercase());
    let length = || -> Option<f64> {
        let n = value.bytes().next().map_or(0, |_| number_len(value.as_bytes(), 0));
        let v: f64 = value[..n].parse().ok()?;
        match &value[n..] {
            "px" | "" => Some(v),
            "em" | "rem" => Some(v * 16.0),
            _ => None,
        }
    };
    let ratio = || -> Option<f64> {
        let (a, b) = value.split_once('/').unwrap_or((&value, "1"));
        Some(a.trim().parse::<f64>().ok()? / b.trim().parse::<f64>().ok()?)
    };
    Some(match name.as_str() {
        "orientation" => (value == "landscape") == (vp.w > vp.h),
        "min-height" | "min-device-height" => vp.h >= length()?,
        "max-height" | "max-device-height" => vp.h <= length()?,
        "min-aspect-ratio" => vp.w / vp.h >= ratio()?,
        "max-aspect-ratio" => vp.w / vp.h <= ratio()?,
        _ => return None,
    })
}

/// Rewrite a stylesheet. `file` gives the new address for a linked file (None = not available),
/// `import` gives the finished text of an imported stylesheet.
pub fn rewrite(
    css: &str,
    vp: Viewport,
    file: &dyn Fn(Kind, &str) -> Option<String>,
    import: &dyn Fn(&str) -> Option<String>,
) -> String {
    let toks = tokens(css);
    let mut out = String::with_capacity(css.len() + 256);
    let mut in_font = false;
    let mut i = 0;
    while i < toks.len() {
        let tok = &toks[i];
        i += 1;
        match tok.t {
            T::Url => {
                let url = inner(tok);
                if url.is_empty() || url.starts_with('#') || url.starts_with("data:") {
                    out.push_str(tok.s);
                } else {
                    let kind = if in_font { Kind::Font } else { Kind::Picture };
                    let new = file(kind, &url).unwrap_or_else(|| "data:,".into());
                    out.push_str(&format!("url(\"{new}\")"));
                }
            }
            T::Number => match number(tok.s, vp) {
                Some(s) => out.push_str(&s),
                None => out.push_str(tok.s),
            },
            T::At => {
                let name = tok.s.to_ascii_lowercase();
                if name == "@import" || name == "@charset" {
                    let end = toks[i..].iter().position(|t| t.s == ";").map_or(toks.len(), |p| i + p);
                    let part = &toks[i..end];
                    i = (end + 1).min(toks.len());
                    if name == "@charset" {
                        continue;
                    }
                    let Some(at) = part.iter().position(|t| matches!(t.t, T::Str | T::Url)) else { continue };
                    let Some(text) = import(&inner(&part[at])) else { continue };
                    let tail: String = part[at + 1..].iter().map(|t| t.s).collect();
                    out.push_str(&wrap_import(&text, tail.trim(), vp));
                } else if name == "@media" {
                    let end = toks[i..].iter().position(|t| matches!(t.s, "{" | ";")).map_or(toks.len(), |p| i + p);
                    let prelude: String = toks[i..end].iter().map(|t| t.s).collect();
                    out.push_str(tok.s);
                    out.push_str(&media(&prelude, vp));
                    i = end;
                } else {
                    in_font = name == "@font-face";
                    out.push_str(tok.s);
                }
            }
            _ => {
                if tok.s == "}" {
                    in_font = false;
                }
                out.push_str(tok.s);
            }
        }
    }
    out
}

/// `@import "x" layer(a) supports(b) screen;` -> the same conditions as nested blocks.
fn wrap_import(text: &str, tail: &str, vp: Viewport) -> String {
    let mut rest = tail;
    let mut open = String::new();
    let mut depth = 0;
    let group = |s: &str| -> Option<usize> {
        let mut d = 0;
        for (i, c) in s.char_indices() {
            match c {
                '(' => d += 1,
                ')' => {
                    d -= 1;
                    if d == 0 {
                        return Some(i + 1);
                    }
                }
                _ => {}
            }
        }
        None
    };
    if let Some(r) = rest.strip_prefix("layer") {
        if r.starts_with('(') {
            let e = group(r).unwrap_or(r.len());
            open.push_str(&format!("@layer {}{{", r[1..e].trim_end_matches(')')));
            rest = r[e..].trim_start();
        } else {
            open.push_str("@layer{");
            rest = r.trim_start();
        }
        depth += 1;
    }
    if let Some(r) = rest.strip_prefix("supports") {
        if let Some(e) = group(r) {
            open.push_str(&format!("@supports {}{{", &r[..e]));
            rest = r[e..].trim_start();
            depth += 1;
        }
    }
    if !rest.is_empty() {
        open.push_str(&format!("@media {}{{", media(rest, vp)));
        depth += 1;
    }
    format!("{open}{text}{}\n", "}".repeat(depth))
}

/// Every file a stylesheet points to, in order.
pub fn links(css: &str) -> Vec<(Kind, String)> {
    let found = RefCell::new(Vec::new());
    rewrite(
        css,
        Viewport { w: 1.0, h: 1.0 },
        &|k, u| {
            found.borrow_mut().push((k, u.to_string()));
            None
        },
        &|u| {
            found.borrow_mut().push((Kind::Style, u.to_string()));
            None
        },
    );
    found.into_inner()
}

/// Fonts a stylesheet defines: name and the files it can come from.
pub fn fonts(css: &str) -> Vec<(String, Vec<String>)> {
    let toks: Vec<_> = tokens(css).into_iter().filter(|t| !matches!(t.t, T::Space | T::Comment)).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if toks[i].t == T::At && toks[i].s.eq_ignore_ascii_case("@font-face") {
            let (mut name, mut files) = (String::new(), Vec::new());
            while i < toks.len() && toks[i].s != "}" {
                if toks[i].s.eq_ignore_ascii_case("font-family") {
                    let words: Vec<String> = toks[(i + 2).min(toks.len())..]
                        .iter()
                        .take_while(|t| !matches!(t.s, ";" | "}"))
                        .map(|t| if t.t == T::Str { inner(t) } else { t.s.to_string() })
                        .collect();
                    name = words.join(" ");
                }
                if toks[i].t == T::Url {
                    files.push(inner(&toks[i]));
                }
                i += 1;
            }
            out.push((name, files));
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const VP: Viewport = Viewport { w: 1280.0, h: 800.0 };

    fn run(css: &str) -> String {
        rewrite(
            css,
            VP,
            &|k, u| (u != "gone.png").then(|| format!("{k:?}:{u}")),
            &|u| Some(format!("/*{u}*/")),
        )
    }

    #[test]
    fn plain_css_is_untouched() {
        let css = "a>b{color:#fff;margin:-1.5em +2px;--x:{y};content:\"\\\"}\"}/* 10vh url(x) */ .a\\:b{}";
        assert_eq!(run(css), css);
        let he = ".כותרת::before{content:\"שלום\";font:700 1rem/1.2 'Heebo'} @font-face{unicode-range:U+0590-05FF}";
        assert_eq!(run(he), he);
    }

    #[test]
    fn screen_height_units() {
        assert_eq!(run("a{height:100vh;min-height:calc(50dvh - 2px);top:-.5vh}"), "a{height:800px;min-height:calc(400px - 2px);top:-4px}");
        assert_eq!(run(".h-100vh,.h-\\[100vh\\]{width:50vw;height:10vmin}"), ".h-100vh,.h-\\[100vh\\]{width:50vw;height:80px}");
    }

    #[test]
    fn links_are_replaced() {
        assert_eq!(run("a{background:url( 'a b.png' ) no-repeat,url(gone.png)}"), "a{background:url(\"Picture:a b.png\") no-repeat,url(\"data:,\")}");
        assert_eq!(run("a{fill:url(#g);b:url(data:image/png;base64,AA==)}"), "a{fill:url(#g);b:url(data:image/png;base64,AA==)}");
        assert_eq!(run("@font-face{src:url(f.woff2)}b{c:url(f.png)}"), "@font-face{src:url(\"Font:f.woff2\")}b{c:url(\"Picture:f.png\")}");
    }

    #[test]
    fn imports_keep_their_conditions() {
        assert_eq!(run("@charset \"utf-8\";@import url(\"a.css\");x{}"), "/*a.css*/\nx{}");
        assert_eq!(run("@import 'a.css' layer(base) screen and (min-width:9px);"), "@layer base{@media screen and (min-width:9px){/*a.css*/}}\n");
    }

    #[test]
    fn height_rules_use_the_real_screen() {
        assert_eq!(run("@media (min-width:750px) and (max-height:500px){a{}}"), "@media (min-width:750px) and (max-width:0px){a{}}");
        assert_eq!(run("@media screen and (orientation:landscape){a{}}"), "@media screen and (min-width:0px){a{}}");
    }

    #[test]
    fn finds_fonts() {
        assert_eq!(fonts("@font-face{font-family:'My Font';src:local(x),url(a.woff2) format('woff2')}"), vec![("My Font".into(), vec!["a.woff2".into()])]);
    }

    #[test]
    fn broken_css_does_not_crash() {
        for s in ["url(", "url('a", "\"ש", "@import", "@media (", "/*", "\\", "a{b:url(\\", "'\\ש", "@font-face{font-family", "1e", "-", "@import url(x", "a\\\nb", "\\\n", "@\\", "#\\"] {
            run(s);
            fonts(s);
        }
    }
}
