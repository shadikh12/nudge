//! A small JSON reader and writer, for the saved work and the file for Claude.

#[derive(Clone, PartialEq, Debug)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

const NONE: Json = Json::Null;

impl From<&str> for Json {
    fn from(s: &str) -> Self {
        Json::Str(s.into())
    }
}
impl From<String> for Json {
    fn from(s: String) -> Self {
        Json::Str(s)
    }
}
impl From<f64> for Json {
    fn from(n: f64) -> Self {
        Json::Num(n)
    }
}
impl From<u32> for Json {
    fn from(n: u32) -> Self {
        Json::Num(n as f64)
    }
}
impl From<usize> for Json {
    fn from(n: usize) -> Self {
        Json::Num(n as f64)
    }
}
impl From<Option<String>> for Json {
    fn from(s: Option<String>) -> Self {
        s.map_or(Json::Null, Json::Str)
    }
}
impl<T: Into<Json>> From<Vec<T>> for Json {
    fn from(v: Vec<T>) -> Self {
        Json::List(v.into_iter().map(Into::into).collect())
    }
}

/// map([("a", 1.0.into())])
pub fn map<const N: usize>(items: [(&str, Json); N]) -> Json {
    Json::Map(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

impl Json {
    pub fn get(&self, key: &str) -> &Json {
        match self {
            Json::Map(m) => m.iter().find(|(k, _)| k == key).map_or(&NONE, |(_, v)| v),
            _ => &NONE,
        }
    }
    pub fn text(&self) -> String {
        self.maybe().unwrap_or_default()
    }
    pub fn maybe(&self) -> Option<String> {
        match self {
            Json::Str(s) => Some(s.clone()),
            _ => None,
        }
    }
    pub fn num(&self) -> f64 {
        match self {
            Json::Num(n) => *n,
            _ => 0.0,
        }
    }
    pub fn list(&self) -> &[Json] {
        match self {
            Json::List(l) => l,
            _ => &[],
        }
    }

    pub fn write(&self, pretty: bool) -> String {
        let mut out = String::new();
        self.put(&mut out, pretty, 0);
        out
    }

    fn put(&self, out: &mut String, pretty: bool, depth: usize) {
        let line = |out: &mut String, depth: usize| {
            if pretty {
                out.push('\n');
                out.push_str(&"  ".repeat(depth));
            }
        };
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Num(n) => out.push_str(&if n.is_finite() { n.to_string() } else { "0".into() }),
            Json::Str(s) => quote(s, out),
            Json::List(l) => {
                // Short lists of plain values stay on one line.
                let plain = l.iter().all(|v| !matches!(v, Json::List(_) | Json::Map(_)));
                out.push('[');
                for (i, v) in l.iter().enumerate() {
                    if i > 0 {
                        out.push_str(if plain && pretty { ", " } else { "," });
                    }
                    if !plain {
                        line(out, depth + 1);
                    }
                    v.put(out, pretty, depth + 1);
                }
                if !plain {
                    line(out, depth);
                }
                out.push(']');
            }
            Json::Map(m) => {
                out.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    line(out, depth + 1);
                    quote(k, out);
                    out.push_str(if pretty { ": " } else { ":" });
                    v.put(out, pretty, depth + 1);
                }
                if !m.is_empty() {
                    line(out, depth);
                }
                out.push('}');
            }
        }
    }

    pub fn parse(text: &str) -> Option<Json> {
        let mut p = Parser { s: text.chars().collect(), i: 0 };
        let v = p.value(0)?;
        p.space();
        (p.i == p.s.len()).then_some(v)
    }
}

fn quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 32 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser {
    s: Vec<char>,
    i: usize,
}

impl Parser {
    fn space(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: char) -> Option<()> {
        self.space();
        (self.s.get(self.i) == Some(&c)).then(|| self.i += 1)
    }
    fn word(&mut self, w: &str, v: Json) -> Option<Json> {
        w.chars().all(|c| self.s.get(self.i) == Some(&c) && { self.i += 1; true }).then_some(v)
    }
    fn value(&mut self, depth: usize) -> Option<Json> {
        self.space();
        if depth > 60 {
            return None;
        }
        match self.s.get(self.i)? {
            'n' => self.word("null", Json::Null),
            't' => self.word("true", Json::Bool(true)),
            'f' => self.word("false", Json::Bool(false)),
            '"' => self.string().map(Json::Str),
            '[' => {
                self.i += 1;
                let mut l = vec![];
                if self.eat(']').is_some() {
                    return Some(Json::List(l));
                }
                loop {
                    l.push(self.value(depth + 1)?);
                    if self.eat(',').is_none() {
                        self.eat(']')?;
                        return Some(Json::List(l));
                    }
                }
            }
            '{' => {
                self.i += 1;
                let mut m = vec![];
                if self.eat('}').is_some() {
                    return Some(Json::Map(m));
                }
                loop {
                    self.space();
                    let k = self.string()?;
                    self.eat(':')?;
                    m.push((k, self.value(depth + 1)?));
                    if self.eat(',').is_none() {
                        self.eat('}')?;
                        return Some(Json::Map(m));
                    }
                }
            }
            _ => {
                let from = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || "+-.eE".contains(*c)) {
                    self.i += 1;
                }
                self.s[from..self.i].iter().collect::<String>().parse().ok().map(Json::Num)
            }
        }
    }
    fn hex(&mut self) -> Option<u32> {
        let h: String = self.s.get(self.i..self.i + 4)?.iter().collect();
        self.i += 4;
        u32::from_str_radix(&h, 16).ok()
    }
    fn string(&mut self) -> Option<String> {
        self.eat('"')?;
        let mut out = String::new();
        loop {
            let c = *self.s.get(self.i)?;
            self.i += 1;
            match c {
                '"' => return Some(out),
                '\\' => {
                    let e = *self.s.get(self.i)?;
                    self.i += 1;
                    out.push(match e {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        'u' => {
                            let mut n = self.hex()?;
                            if (0xd800..0xdc00).contains(&n) && self.s.get(self.i..self.i + 2) == Some(&['\\', 'u']) {
                                self.i += 2;
                                n = 0x10000 + ((n - 0xd800) << 10) + self.hex()?.checked_sub(0xdc00)?;
                            }
                            char::from_u32(n).unwrap_or('\u{fffd}')
                        }
                        c => c,
                    });
                }
                c => out.push(c),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let j = map([("שם", "ספל \"כחול\"\n\u{1}\\".into()), ("n", (-1.5).into()), ("l", vec![1.0, 2.0].into()), ("e", Json::List(vec![])), ("m", map([])), ("b", Json::Bool(true)), ("x", Json::Null)]);
        for pretty in [true, false] {
            assert_eq!(Json::parse(&j.write(pretty)).as_ref(), Some(&j));
        }
    }

    #[test]
    fn reads_what_others_write_and_refuses_nonsense() {
        assert_eq!(Json::parse(r#" {"a":[1,{"b":"\u05d0\ud83d\ude00"}]} "#).unwrap().get("a").list()[1].get("b").text(), "א😀");
        for bad in ["", "{", "[1,", "\"abc", "{\"a\" 1}", "[1] x", "nul", "[,]", "\"\\u12\""] {
            assert_eq!(Json::parse(bad), None, "{bad}");
        }
    }
}
