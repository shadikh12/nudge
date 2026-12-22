//! A small reader for Flask/Jinja templates, so a page inside a website's project can be shown whole.
//! Values that only the running website knows (products, orders…) are filled with examples.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

#[derive(Clone)]
pub enum Val {
    Undef,
    None,
    Bool(bool),
    Num(f64),
    /// Text, and whether it is ready-made HTML.
    Str(Rc<str>, bool),
    List(Rc<RefCell<Vec<Val>>>),
    Dict(Rc<RefCell<Vec<(Val, Val)>>>),
    /// An example thing: what it is and its number.
    Made(Rc<str>, usize),
    Macro(Rc<Macro>),
}
use Val::*;

pub struct Macro {
    name: String,
    args: Vec<(String, Option<Expr>)>,
    body: Vec<Node>,
}

pub enum Expr {
    Lit(Val),
    Name(String),
    List(Vec<Expr>),
    Dict(Vec<(Expr, Expr)>),
    Attr(Box<Expr>, String),
    Item(Box<Expr>, Box<Expr>),
    Slice(Box<Expr>, [Option<Box<Expr>>; 3]),
    Call(Box<Expr>, Args),
    Filter(Box<Expr>, String, Args),
    Test(Box<Expr>, String, Args),
    Not(Box<Expr>),
    Neg(Box<Expr>),
    Bin(String, Box<Expr>, Box<Expr>),
    Cmp(Box<Expr>, Vec<(String, Expr)>),
    If(Box<Expr>, Box<Expr>, Option<Box<Expr>>),
}

#[derive(Default)]
pub struct Args {
    list: Vec<Expr>,
    named: Vec<(String, Expr)>,
}

enum Target {
    Name(String),
    Many(Vec<Target>),
    Attr(String, String),
}

enum Node {
    Text(String),
    Out(Expr),
    If(Vec<(Option<Expr>, Vec<Node>)>),
    For(Target, Expr, Option<Expr>, Vec<Node>, Vec<Node>),
    Set(Target, Expr),
    SetText(String, Vec<Node>),
    Block(String),
    Extends(Expr),
    Include(Expr),
    Import(Expr, String),
    From(Expr, Vec<(String, String)>),
    Macro(Rc<Macro>),
    With(Vec<(String, Expr)>, Vec<Node>),
    Filter(String, Args, Vec<Node>),
}

type Blocks = Vec<(String, Rc<Vec<Node>>)>;
pub struct Template {
    nodes: Vec<Node>,
    blocks: Blocks,
}

type Res<T> = Result<T, String>;

pub fn text(s: impl AsRef<str>) -> Val {
    Str(s.as_ref().into(), false)
}
fn html(s: impl AsRef<str>) -> Val {
    Str(s.as_ref().into(), true)
}
/// Example choices of a shop's filters. Some templates use them as texts, others as things with a field.
fn choice(kind: &str, i: usize) -> Option<&'static str> {
    let all: &[&str] = match kind {
        "collection" => &["Men", "Women", "Unisex"],
        "product_type" => &["Eau de Parfum", "Extrait de Parfum"],
        "size" => &["100ml", "50ml"],
        _ => return Option::None,
    };
    Some(all[i % all.len()])
}
fn list(v: Vec<Val>) -> Val {
    Val::List(Rc::new(RefCell::new(v)))
}
fn dict(v: Vec<(Val, Val)>) -> Val {
    Val::Dict(Rc::new(RefCell::new(v)))
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&#34;").replace('\'', "&#39;")
}

impl Val {
    pub fn truth(&self) -> bool {
        match self {
            Undef | None => false,
            Bool(b) => *b,
            Num(n) => *n != 0.0,
            Str(s, _) => !s.is_empty(),
            Val::List(l) => !l.borrow().is_empty(),
            Val::Dict(d) => !d.borrow().is_empty(),
            Made(..) | Val::Macro(_) => true,
        }
    }
    pub fn show(&self) -> String {
        match self {
            Undef => String::new(),
            None => "None".into(),
            Bool(b) => if *b { "True" } else { "False" }.into(),
            Num(n) => format!("{n}"),
            Str(s, _) => s.to_string(),
            Val::List(l) => format!("[{}]", l.borrow().iter().map(|v| v.json(false)).collect::<Vec<_>>().join(", ")),
            Val::Dict(_) => self.json(false),
            Made(k, i) => choice(k, *i).map_or_else(|| format!("{k} {}", i + 1), String::from),
            Val::Macro(_) => String::new(),
        }
    }
    fn json(&self, safe: bool) -> String {
        match self {
            Undef | None | Val::Macro(_) => "null".into(),
            Bool(b) => b.to_string(),
            Num(n) => format!("{n}"),
            Val::List(l) => format!("[{}]", l.borrow().iter().map(|v| v.json(safe)).collect::<Vec<_>>().join(", ")),
            Val::Dict(d) => {
                let mut all: Vec<_> = d.borrow().iter().map(|(k, v)| (k.show(), v.json(safe))).collect();
                all.sort();
                format!("{{{}}}", all.iter().map(|(k, v)| format!("{}: {v}", text(k).json(safe))).collect::<Vec<_>>().join(", "))
            }
            Str(..) | Made(..) => {
                let mut o = String::from("\"");
                for c in self.show().chars() {
                    match c {
                        '"' => o += "\\\"",
                        '\\' => o += "\\\\",
                        '\n' => o += "\\n",
                        '<' | '>' | '&' | '\'' if safe => o += &format!("\\u{:04x}", c as u32),
                        c if (c as u32) < 32 => o += &format!("\\u{:04x}", c as u32),
                        c => o.push(c),
                    }
                }
                o + "\""
            }
        }
    }
    fn num(&self) -> f64 {
        match self {
            Num(n) => *n,
            Bool(b) => *b as u8 as f64,
            Str(s, _) => s.trim().parse().unwrap_or(0.0),
            _ => 0.0,
        }
    }
    fn len(&self) -> usize {
        match self {
            Str(s, _) => s.chars().count(),
            Val::List(l) => l.borrow().len(),
            Val::Dict(d) => d.borrow().len(),
            _ => 0,
        }
    }
    fn items(&self) -> Vec<Val> {
        match self {
            Val::List(l) => l.borrow().clone(),
            Val::Dict(d) => d.borrow().iter().map(|x| x.0.clone()).collect(),
            Str(s, _) => s.chars().map(|c| text(c.to_string())).collect(),
            _ => vec![],
        }
    }
    fn same(&self, o: &Val) -> bool {
        match (self, o) {
            (Undef, Undef) | (None, None) => true,
            (Str(a, _), Str(b, _)) => a == b,
            (Num(_) | Bool(_), Num(_) | Bool(_)) => self.num() == o.num(),
            (Val::List(a), Val::List(b)) => a.borrow().len() == b.borrow().len() && a.borrow().iter().zip(b.borrow().iter()).all(|(x, y)| x.same(y)),
            (Made(a, i), Made(b, j)) => a == b && i == j,
            _ => false,
        }
    }
    fn order(&self, o: &Val) -> std::cmp::Ordering {
        match (self, o) {
            (Str(a, _), Str(b, _)) => a.cmp(b),
            _ => self.num().total_cmp(&o.num()),
        }
    }
    fn key(&self, k: &str) -> Option<Val> {
        let Val::Dict(d) = self else { return Option::None };
        d.borrow().iter().find(|x| matches!(&x.0, Str(s, _) if **s == *k)).map(|x| x.1.clone())
    }
}

// ---------- reading expressions ----------

#[derive(Clone, PartialEq, Debug)]
enum Tok {
    Name(String),
    Text(String),
    Num(f64),
    Op(&'static str),
    End,
}

struct Reader<'a> {
    s: &'a [u8],
    at: usize,
    tok: Tok,
}

const OPS: [&str; 34] = [
    "**", "//", "==", "!=", "<=", ">=", "+", "-", "*", "/", "%", "~", "<", ">", "=", "(", ")", "[", "]", "{", "}", ",", ":", ".", "|", ";", "@", "&", "^", "!", "?", "$", "`", "\\",
];

impl<'a> Reader<'a> {
    fn new(s: &'a str) -> Res<Self> {
        let mut r = Reader { s: s.as_bytes(), at: 0, tok: Tok::End };
        r.next()?;
        Ok(r)
    }

    fn string(&mut self) -> Res<String> {
        let q = self.s[self.at];
        let long = self.s[self.at..].starts_with(&[q, q, q]);
        self.at += if long { 3 } else { 1 };
        let mut out = vec![];
        loop {
            let c = *self.s.get(self.at).ok_or("text without an end")?;
            if c == q && (!long || self.s[self.at..].starts_with(&[q, q, q])) {
                self.at += if long { 3 } else { 1 };
                return String::from_utf8(out).map_err(|e| e.to_string());
            }
            self.at += 1;
            if c != b'\\' {
                out.push(c);
                continue;
            }
            let e = *self.s.get(self.at).ok_or("text without an end")?;
            self.at += 1;
            let mut code = |n: usize, out: &mut Vec<u8>| {
                let hex = self.s.get(self.at..self.at + n).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u32::from_str_radix(h, 16).ok());
                if let Some(c) = hex.and_then(char::from_u32) {
                    out.extend(c.to_string().bytes());
                    self.at += n;
                }
            };
            match e {
                b'n' => out.push(b'\n'),
                b't' => out.push(b'\t'),
                b'r' => out.push(b'\r'),
                b'\n' => {}
                b'x' => code(2, &mut out),
                b'u' => code(4, &mut out),
                b'U' => code(8, &mut out),
                b'\\' | b'\'' | b'"' => out.push(e),
                _ => out.extend([b'\\', e]),
            }
        }
    }

    fn next(&mut self) -> Res<Tok> {
        loop {
            match self.s.get(self.at) {
                Some(c) if c.is_ascii_whitespace() => self.at += 1,
                Some(b'#') => while self.s.get(self.at).is_some_and(|c| *c != b'\n') { self.at += 1 },
                _ => break,
            }
        }
        let tok = match self.s.get(self.at) {
            Option::None => Tok::End,
            Some(b'"' | b'\'') => Tok::Text(self.string()?),
            Some(c) if c.is_ascii_digit() => {
                let from = self.at;
                while self.s.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == b'_' || (*c == b'.' && self.s.get(self.at + 1).is_some_and(u8::is_ascii_digit))) {
                    self.at += 1;
                }
                let t: String = self.s[from..self.at].iter().filter(|c| **c != b'_').map(|c| *c as char).collect();
                Tok::Num(t.parse().map_err(|_| "a wrong number")?)
            }
            Some(c) if c.is_ascii_alphabetic() || *c == b'_' || *c >= 128 => {
                let from = self.at;
                while self.s.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c >= 128) {
                    self.at += 1;
                }
                let t = String::from_utf8_lossy(&self.s[from..self.at]).to_string();
                // Python marks some texts with a letter: f"…", r"…".
                if t.len() < 3 && t.chars().all(|c| "rubfRUBF".contains(c)) && matches!(self.s.get(self.at), Some(b'"' | b'\'')) {
                    Tok::Text(self.string()?)
                } else {
                    Tok::Name(t)
                }
            }
            _ => {
                let op = OPS.iter().find(|o| self.s[self.at..].starts_with(o.as_bytes())).ok_or("a sign I don't know")?;
                self.at += op.len();
                Tok::Op(op)
            }
        };
        Ok(std::mem::replace(&mut self.tok, tok))
    }

    fn is(&self, op: &str) -> bool {
        matches!(&self.tok, Tok::Op(o) if *o == op)
    }
    fn word(&self, w: &str) -> bool {
        matches!(&self.tok, Tok::Name(n) if n == w)
    }
    fn eat(&mut self, op: &str) -> Res<bool> {
        let yes = self.is(op);
        if yes {
            self.next()?;
        }
        Ok(yes)
    }
    fn eat_word(&mut self, w: &str) -> Res<bool> {
        let yes = self.word(w);
        if yes {
            self.next()?;
        }
        Ok(yes)
    }
    fn need(&mut self, op: &str) -> Res<()> {
        if self.eat(op)? { Ok(()) } else { Err(format!("expected {op}")) }
    }
    fn name(&mut self) -> Res<String> {
        match self.next()? {
            Tok::Name(n) => Ok(n),
            t => Err(format!("expected a name, found {t:?}")),
        }
    }

    /// An expression that may be a list without brackets: "a, b".
    fn open_list(&mut self) -> Res<Expr> {
        let first = self.expr()?;
        if !self.is(",") {
            return Ok(first);
        }
        let mut all = vec![first];
        while self.eat(",")? {
            if matches!(self.tok, Tok::End) || self.is(")") {
                break;
            }
            all.push(self.expr()?);
        }
        Ok(Expr::List(all))
    }

    pub fn expr(&mut self) -> Res<Expr> {
        let mut e = self.or()?;
        while self.eat_word("if")? {
            let cond = self.or()?;
            let other = if self.eat_word("else")? { Some(Box::new(self.expr()?)) } else { Option::None };
            e = Expr::If(Box::new(cond), Box::new(e), other);
        }
        Ok(e)
    }
    fn or(&mut self) -> Res<Expr> {
        let mut e = self.and()?;
        while self.eat_word("or")? {
            e = Expr::Bin("or".into(), Box::new(e), Box::new(self.and()?));
        }
        Ok(e)
    }
    fn and(&mut self) -> Res<Expr> {
        let mut e = self.not()?;
        while self.eat_word("and")? {
            e = Expr::Bin("and".into(), Box::new(e), Box::new(self.not()?));
        }
        Ok(e)
    }
    fn not(&mut self) -> Res<Expr> {
        if self.eat_word("not")? { Ok(Expr::Not(Box::new(self.not()?))) } else { self.compare() }
    }
    fn compare(&mut self) -> Res<Expr> {
        let first = self.sum(0)?;
        let mut rest = vec![];
        loop {
            let op = match &self.tok {
                Tok::Op(o) if ["==", "!=", "<", ">", "<=", ">="].contains(o) => o.to_string(),
                Tok::Name(n) if n == "in" => "in".into(),
                Tok::Name(n) if n == "not" => {
                    self.next()?;
                    if !self.word("in") {
                        return Err("expected in".into());
                    }
                    "not in".into()
                }
                _ => break,
            };
            self.next()?;
            rest.push((op, self.sum(0)?));
        }
        Ok(if rest.is_empty() { first } else { Expr::Cmp(Box::new(first), rest) })
    }
    fn sum(&mut self, level: usize) -> Res<Expr> {
        const LEVELS: [&[&str]; 3] = [&["~"], &["+", "-"], &["*", "/", "//", "%"]];
        if level == 3 {
            return self.unary();
        }
        let mut e = self.sum(level + 1)?;
        while let Tok::Op(o) = self.tok {
            if !LEVELS[level].contains(&o) {
                break;
            }
            self.next()?;
            e = Expr::Bin(o.into(), Box::new(e), Box::new(self.sum(level + 1)?));
        }
        Ok(e)
    }
    fn unary(&mut self) -> Res<Expr> {
        if self.eat("-")? {
            return Ok(Expr::Neg(Box::new(self.unary()?)));
        }
        self.eat("+")?;
        let e = self.primary()?;
        let mut e = self.after(e)?;
        if self.eat("**")? {
            e = Expr::Bin("**".into(), Box::new(e), Box::new(self.unary()?));
        }
        Ok(e)
    }
    fn args(&mut self) -> Res<Args> {
        let mut a = Args::default();
        while !self.eat(")")? {
            self.eat("**")?;
            self.eat("*")?;
            let e = self.expr()?;
            match e {
                Expr::Name(n) if self.eat("=")? => a.named.push((n, self.expr()?)),
                e => a.list.push(e),
            }
            if !self.eat(",")? && !self.is(")") {
                return Err("expected ) after values".into());
            }
        }
        Ok(a)
    }
    fn after(&mut self, mut e: Expr) -> Res<Expr> {
        loop {
            if self.eat(".")? {
                let n = match self.next()? {
                    Tok::Name(n) => n,
                    Tok::Num(n) => {
                        e = Expr::Item(Box::new(e), Box::new(Expr::Lit(Num(n))));
                        continue;
                    }
                    _ => return Err("expected a name after .".into()),
                };
                e = Expr::Attr(Box::new(e), n);
            } else if self.eat("(")? {
                e = Expr::Call(Box::new(e), self.args()?);
            } else if self.eat("[")? {
                let mut parts = [Option::None, Option::None, Option::None];
                let (mut n, mut slice) = (0, false);
                while !self.eat("]")? {
                    if self.eat(":")? {
                        slice = true;
                        n += 1;
                        if n > 2 {
                            return Err("a wrong range".into());
                        }
                    } else {
                        parts[n] = Some(Box::new(self.open_list()?));
                    }
                }
                e = match parts {
                    [Some(i), _, _] if !slice => Expr::Item(Box::new(e), i),
                    p => Expr::Slice(Box::new(e), p),
                };
            } else if self.eat("|")? {
                let mut n = self.name()?;
                while self.eat(".")? {
                    n = self.name()?;
                }
                let a = if self.eat("(")? {
                    self.args()?
                } else if self.eat(":")? {
                    Args { list: vec![self.primary()?], named: vec![] }
                } else {
                    Args::default()
                };
                e = Expr::Filter(Box::new(e), n, a);
            } else if self.eat_word("is")? {
                let no = self.eat_word("not")?;
                let n = self.name()?;
                let a = if self.eat("(")? {
                    self.args()?
                } else if matches!(self.tok, Tok::Num(_) | Tok::Text(_)) {
                    Args { list: vec![self.primary()?], named: vec![] }
                } else {
                    Args::default()
                };
                e = Expr::Test(Box::new(e), n, a);
                if no {
                    e = Expr::Not(Box::new(e));
                }
            } else {
                return Ok(e);
            }
        }
    }
    fn primary(&mut self) -> Res<Expr> {
        Ok(match self.next()? {
            Tok::Num(n) => Expr::Lit(Num(n)),
            Tok::Text(mut s) => {
                while let Tok::Text(more) = &self.tok {
                    s += more;
                    self.next()?;
                }
                Expr::Lit(text(s))
            }
            Tok::Name(n) => match n.as_str() {
                "true" | "True" => Expr::Lit(Bool(true)),
                "false" | "False" => Expr::Lit(Bool(false)),
                "none" | "None" => Expr::Lit(None),
                _ => Expr::Name(n),
            },
            Tok::Op("(") => {
                if self.eat(")")? {
                    return Ok(Expr::List(vec![]));
                }
                let e = self.open_list()?;
                self.need(")")?;
                e
            }
            Tok::Op("[") => {
                let mut all = vec![];
                while !self.eat("]")? {
                    all.push(self.expr()?);
                    if !self.eat(",")? && !self.is("]") {
                        return Err("expected ]".into());
                    }
                }
                Expr::List(all)
            }
            Tok::Op("{") => {
                let mut all = vec![];
                while !self.eat("}")? {
                    let k = self.expr()?;
                    self.need(":")?;
                    all.push((k, self.expr()?));
                    if !self.eat(",")? && !self.is("}") {
                        return Err("expected }".into());
                    }
                }
                Expr::Dict(all)
            }
            t => return Err(format!("did not expect {t:?}")),
        })
    }
    fn target(&mut self) -> Res<Target> {
        let mut all = vec![];
        loop {
            if self.eat("(")? {
                all.push(self.target()?);
                self.need(")")?;
            } else {
                let n = self.name()?;
                all.push(if self.eat(".")? { Target::Attr(n, self.name()?) } else { Target::Name(n) });
            }
            if !self.eat(",")? {
                break;
            }
        }
        Ok(if all.len() == 1 { all.remove(0) } else { Target::Many(all) })
    }
}

// ---------- reading templates ----------

enum Piece<'a> {
    Text(String),
    Out(&'a str),
    Tag(&'a str),
}

fn pieces(src: &str) -> Res<Vec<Piece<'_>>> {
    let b = src.as_bytes();
    let mut out: Vec<Piece> = vec![];
    let (mut at, mut trim) = (0, false);
    while at < src.len() {
        let open = (at..src.len().saturating_sub(1)).find(|&i| b[i] == b'{' && matches!(b[i + 1], b'{' | b'%' | b'#')).unwrap_or(src.len());
        let mut t = &src[at..open];
        if trim {
            t = t.trim_start();
        }
        if b.get(open + 2) == Some(&b'-') {
            t = t.trim_end();
        }
        if !t.is_empty() {
            out.push(Piece::Text(t.into()));
        }
        if open >= src.len() {
            break;
        }
        let kind = b[open + 1];
        let from = open + 2;
        let end = if kind == b'#' {
            from + src[from..].find("#}").ok_or("a comment without an end")?
        } else {
            // The end sign can also stand inside a text or a { list }.
            let (mut i, mut quote, mut deep) = (from, 0u8, 0);
            loop {
                let c = *b.get(i).ok_or("a tag without an end")?;
                if quote != 0 {
                    if c == b'\\' {
                        i += 1;
                    } else if c == quote {
                        quote = 0;
                    }
                } else if c == b'"' || c == b'\'' {
                    quote = c;
                } else if deep == 0 && b.get(i + 1) == Some(&b'}') && c == if kind == b'{' { b'}' } else { b'%' } {
                    break i;
                } else if c == b'{' {
                    deep += 1;
                } else if c == b'}' {
                    deep -= 1;
                }
                i += 1;
            }
        };
        trim = end > from && b[end - 1] == b'-';
        let inner = src[from..end].trim_start_matches(['-', '+']).trim_end_matches(['-', '+']).trim();
        at = end + 2;
        match kind {
            b'{' => out.push(Piece::Out(inner)),
            b'%' if inner == "raw" || inner == "verbatim" => {
                let stop = src[at..].find(&"{% end".to_string()).map(|i| at + i).ok_or("raw without an end")?;
                out.push(Piece::Text(src[at..stop].into()));
                at = stop + src[stop..].find("%}").ok_or("raw without an end")? + 2;
            }
            b'%' => out.push(Piece::Tag(inner)),
            _ => {}
        }
    }
    Ok(out)
}

struct Builder<'a> {
    all: std::vec::IntoIter<Piece<'a>>,
    blocks: Blocks,
}

impl<'a> Builder<'a> {
    /// Everything up to one of the `stop` tags, and that tag.
    fn until(&mut self, stop: &[&str]) -> Res<(Vec<Node>, &'a str)> {
        let mut out = vec![];
        while let Some(p) = self.all.next() {
            match p {
                Piece::Text(t) => out.push(Node::Text(t)),
                Piece::Out(e) => {
                    let mut r = Reader::new(e)?;
                    out.push(Node::Out(r.open_list().map_err(|x| format!("{x} in {{{{ {e} }}}}"))?));
                }
                Piece::Tag(t) => {
                    let word = t.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("");
                    if stop.contains(&word) {
                        return Ok((out, t));
                    }
                    if let Some(n) = self.tag(word, t[word.len()..].trim()).map_err(|x| if x.contains("{%") { x } else { format!("{x} in {{% {t} %}}") })? {
                        out.push(n);
                    }
                }
            }
        }
        if stop.is_empty() { Ok((out, "")) } else { Err(format!("{} is missing", stop.join("/"))) }
    }

    fn tag(&mut self, word: &str, rest: &str) -> Res<Option<Node>> {
        let mut r = Reader::new(rest)?;
        Ok(Some(match word {
            "if" => {
                let mut arms = vec![];
                let mut cond = Some(r.expr()?);
                loop {
                    let (body, end) = self.until(&["elif", "else", "endif"])?;
                    arms.push((cond.take(), body));
                    if let Some(e) = end.strip_prefix("elif") {
                        cond = Some(Reader::new(e)?.expr()?);
                    } else if end.starts_with("endif") {
                        break;
                    }
                }
                Node::If(arms)
            }
            "for" => {
                let names = r.target()?;
                if !r.eat_word("in")? {
                    return Err("expected in".into());
                }
                // "for x in list if x.good": here "if" belongs to the loop.
                let over = r.or()?;
                let cond = if r.eat_word("if")? { Some(r.expr()?) } else { Option::None };
                let (body, end) = self.until(&["else", "empty", "endfor"])?;
                let other = if end.starts_with("endfor") { vec![] } else { self.until(&["endfor"])?.0 };
                Node::For(names, over, cond, body, other)
            }
            "set" => {
                let t = r.target()?;
                if r.eat("=")? {
                    Node::Set(t, r.open_list()?)
                } else {
                    let Target::Name(n) = t else { return Err("expected =".into()) };
                    Node::SetText(n, self.until(&["endset"])?.0)
                }
            }
            "do" => Node::Set(Target::Many(vec![]), r.expr()?),
            "block" => {
                let n = r.name()?;
                let body = self.until(&["endblock"])?.0;
                self.blocks.push((n.clone(), Rc::new(body)));
                Node::Block(n)
            }
            "extends" => Node::Extends(r.expr()?),
            "include" => Node::Include(r.expr()?),
            "import" => {
                let e = r.expr()?;
                r.eat_word("as")?;
                Node::Import(e, r.name()?)
            }
            "from" => {
                let e = r.expr()?;
                r.eat_word("import")?;
                let mut all = vec![];
                loop {
                    let n = r.name()?;
                    let to = if r.eat_word("as")? { r.name()? } else { n.clone() };
                    all.push((n, to));
                    if !r.eat(",")? {
                        break;
                    }
                }
                Node::From(e, all)
            }
            "macro" => {
                let name = r.name()?;
                r.need("(")?;
                let mut args = vec![];
                while !r.eat(")")? {
                    let n = r.name()?;
                    args.push((n, if r.eat("=")? { Some(r.expr()?) } else { Option::None }));
                    r.eat(",")?;
                }
                Node::Macro(Rc::new(Macro { name, args, body: self.until(&["endmacro"])?.0 }))
            }
            "with" => {
                let mut all = vec![];
                while let Tok::Name(_) = r.tok {
                    let n = r.name()?;
                    r.need("=")?;
                    all.push((n, r.expr()?));
                    r.eat(",")?;
                }
                Node::With(all, self.until(&["endwith"])?.0)
            }
            "filter" => {
                let n = r.name()?;
                let a = if r.eat("(")? { r.args()? } else { Args::default() };
                Node::Filter(n, a, self.until(&["endfilter"])?.0)
            }
            "autoescape" => Node::With(vec![], self.until(&["endautoescape"])?.0),
            "call" => {
                self.until(&["endcall"])?;
                if r.eat("(")? {
                    r.args()?;
                }
                Node::Out(r.expr()?)
            }
            // Django writes these as tags.
            "static" => Node::Out(Expr::Filter(Box::new(r.primary()?), "static".into(), Args::default())),
            "trans" | "translate" => match r.primary() {
                Ok(e) => Node::Out(Expr::Call(Box::new(Expr::Name("_".into())), Args { list: vec![e], named: vec![] })),
                Err(_) => Node::With(vec![], self.until(&["endtrans"])?.0),
            },
            "url" => Node::Text("#".into()),
            // Anything else (load, csrf_token…) shows nothing.
            _ => return Ok(Option::None),
        }))
    }
}

pub fn read(src: &str) -> Res<Template> {
    let mut b = Builder { all: pieces(src)?.into_iter(), blocks: vec![] };
    let nodes = b.until(&[])?.0;
    Ok(Template { nodes, blocks: b.blocks })
}

/// The texts of each language, from the website's Python files: `TRANSLATIONS = {'he': {'home': …}}`.
pub type Words = HashMap<String, HashMap<String, String>>;

pub fn words(python: &str, into: &mut Words) {
    let mut at = 0;
    for line in python.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let name = line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or("");
        let up = name.to_ascii_uppercase();
        if !["TRANSLATION", "I18N", "STRINGS", "LOCALE"].iter().any(|w| up.contains(w)) {
            continue;
        }
        let rest = &python[start + name.len()..];
        let Ok(mut r) = Reader::new(rest) else { continue };
        let mut found = |r: &mut Reader| -> Res<()> {
            let mut lang = Option::None;
            if r.eat("[")? {
                if let Tok::Text(l) = r.next()? {
                    lang = Some(l);
                }
                r.need("]")?;
                if r.eat(".")? {
                    if r.name()? != "update" {
                        return Ok(());
                    }
                    r.need("(")?;
                } else {
                    r.need("=")?;
                }
            } else {
                r.need("=")?;
            }
            let v = Maker::default().eval(&r.expr()?)?;
            let mut add = |lang: String, v: &Val| {
                if let Val::Dict(d) = v {
                    let to = into.entry(lang).or_default();
                    for (k, v) in d.borrow().iter() {
                        if matches!(v, Str(..)) {
                            to.insert(k.show(), v.show());
                        }
                    }
                }
            };
            match (lang, &v) {
                (Some(l), v) => add(l, v),
                (_, Val::Dict(d)) => d.borrow().iter().filter(|x| x.0.len() < 6).for_each(|(k, v)| add(k.show(), v)),
                _ => {}
            }
            Ok(())
        };
        let _ = found(&mut r);
    }
}

// ---------- making the page ----------

#[derive(Default)]
pub struct Maker {
    pub sources: HashMap<String, String>,
    pub words: Words,
    pub lang: String,
    /// Pictures for the example products, as paths under the website's folder.
    pub pictures: Vec<String>,
    pub all_files: BTreeSet<String>,
    /// The templates this page is made of.
    pub used: RefCell<Vec<String>>,
    /// True when example things had to be made up.
    pub examples: std::cell::Cell<bool>,
    ready: RefCell<HashMap<String, Rc<Template>>>,
    scopes: RefCell<Vec<HashMap<String, Val>>>,
    blocks: RefCell<HashMap<String, Vec<Rc<Vec<Node>>>>>,
    now: RefCell<Vec<(String, usize)>>,
    deep: std::cell::Cell<usize>,
}

impl Maker {
    fn template(&self, name: &str) -> Res<Rc<Template>> {
        if let Some(t) = self.ready.borrow().get(name) {
            return Ok(t.clone());
        }
        let src = self.sources.get(name).ok_or_else(|| format!("{name} is not in the templates folder"))?;
        let t = Rc::new(read(src).map_err(|e| format!("{name}: {e}"))?);
        if !self.used.borrow().iter().any(|u| u == name) {
            self.used.borrow_mut().push(name.into());
        }
        self.ready.borrow_mut().insert(name.into(), t.clone());
        Ok(t)
    }

    pub fn page(&self, name: &str) -> Res<String> {
        *self.scopes.borrow_mut() = vec![HashMap::new()];
        self.blocks.borrow_mut().clear();
        let mut t = self.template(name)?;
        for _ in 0..12 {
            for (n, b) in &t.blocks {
                self.blocks.borrow_mut().entry(n.clone()).or_default().push(b.clone());
            }
            let mut parent = Option::None;
            for n in &t.nodes {
                match n {
                    Node::Extends(e) => parent = Some(self.eval(e)?.show()),
                    Node::Text(_) | Node::Out(_) | Node::Block(_) => {}
                    n if parent.is_some() => self.run(std::slice::from_ref(n), &mut String::new())?,
                    _ => {}
                }
            }
            match parent {
                Some(p) => t = self.template(&p)?,
                Option::None => {
                    let mut out = String::new();
                    self.run(&t.nodes, &mut out)?;
                    return Ok(out);
                }
            }
        }
        Err("templates that extend each other without an end".into())
    }

    fn put(&self, name: &str, v: Val) {
        self.scopes.borrow_mut().last_mut().unwrap().insert(name.into(), v);
    }

    fn assign(&self, t: &Target, v: Val) -> Res<()> {
        match t {
            Target::Name(n) => self.put(n, v),
            Target::Attr(n, k) => {
                if let Val::Dict(d) = self.eval(&Expr::Name(n.clone()))? {
                    d.borrow_mut().retain(|x| x.0.show() != *k);
                    d.borrow_mut().push((text(k), v));
                }
            }
            Target::Many(all) => {
                let parts = if let Val::List(l) = &v { l.borrow().clone() } else { vec![] };
                for (i, t) in all.iter().enumerate() {
                    self.assign(t, parts.get(i).cloned().unwrap_or_else(|| if matches!(v, Made(..)) { v.clone() } else { Undef }))?;
                }
            }
        }
        Ok(())
    }

    /// Run in a scope of its own, so names set inside don't get out.
    fn inside<T>(&self, names: HashMap<String, Val>, f: impl FnOnce() -> Res<T>) -> Res<T> {
        if self.deep.get() > 60 {
            return Err("templates that use each other without an end".into());
        }
        self.deep.set(self.deep.get() + 1);
        self.scopes.borrow_mut().push(names);
        let r = f();
        self.scopes.borrow_mut().pop();
        self.deep.set(self.deep.get() - 1);
        r
    }

    fn block(&self, name: &str, level: usize, out: &mut String) -> Res<()> {
        let b = self.blocks.borrow().get(name).and_then(|b| b.get(level).cloned());
        let Some(b) = b else { return Ok(()) };
        self.now.borrow_mut().push((name.into(), level));
        let r = self.inside(HashMap::new(), || self.run(&b, out));
        self.now.borrow_mut().pop();
        r
    }

    fn macros(&self, e: &Expr) -> Res<Vec<(String, Val)>> {
        let t = self.template(&self.eval(e)?.show())?;
        let all: Vec<(String, Val)> = t.nodes.iter().filter_map(|n| if let Node::Macro(m) = n { Some((m.name.clone(), Val::Macro(m.clone()))) } else { Option::None }).collect();
        // Macros of one file may use each other.
        for (n, m) in &all {
            self.scopes.borrow_mut()[0].entry(n.clone()).or_insert_with(|| m.clone());
        }
        Ok(all)
    }

    fn write(&self, v: &Val, out: &mut String) {
        match v {
            Str(s, true) => *out += s,
            v => *out += &escape(&v.show()),
        }
    }

    fn run(&self, nodes: &[Node], out: &mut String) -> Res<()> {
        for n in nodes {
            if out.len() > 20_000_000 {
                return Err("the page is too big".into());
            }
            match n {
                Node::Text(t) => *out += t,
                Node::Out(e) => {
                    let v = self.eval(e)?;
                    self.write(&v, out);
                }
                Node::If(arms) => {
                    for (cond, body) in arms {
                        if cond.as_ref().map_or(Ok(true), |c| self.eval(c).map(|v| v.truth()))? {
                            self.run(body, out)?;
                            break;
                        }
                    }
                }
                Node::For(names, over, cond, body, other) => {
                    let mut all = self.eval(over)?.items();
                    all.truncate(2000);
                    if let Some(c) = cond {
                        let mut keep = vec![];
                        for v in all {
                            if self.inside(HashMap::new(), || { self.assign(names, v.clone())?; Ok(self.eval(c)?.truth()) })? {
                                keep.push(v);
                            }
                        }
                        all = keep;
                    }
                    if all.is_empty() {
                        self.run(other, out)?;
                    }
                    let n = all.len();
                    for (i, v) in all.iter().enumerate() {
                        let num = |k: &str, x: usize| (text(k), Num(x as f64));
                        let l = dict(vec![
                            num("index", i + 1), num("index0", i), num("length", n), num("revindex", n - i), num("revindex0", n - i - 1),
                            (text("first"), Bool(i == 0)), (text("last"), Bool(i + 1 == n)),
                            (text("previtem"), if i > 0 { all[i - 1].clone() } else { Undef }), (text("nextitem"), all.get(i + 1).cloned().unwrap_or(Undef)),
                        ]);
                        self.inside(HashMap::from([("loop".to_string(), l.clone()), ("forloop".to_string(), l)]), || {
                            self.assign(names, v.clone())?;
                            self.run(body, out)
                        })?;
                    }
                }
                Node::Set(t, e) => {
                    let v = self.eval(e)?;
                    self.assign(t, v)?;
                }
                Node::SetText(n, body) => {
                    let mut s = String::new();
                    self.run(body, &mut s)?;
                    self.put(n, html(s));
                }
                Node::Block(n) => self.block(n, 0, out)?,
                Node::Extends(_) => {}
                Node::Include(e) => {
                    let names = self.eval(e)?;
                    let names = if let Str(..) = names { vec![names] } else { names.items() };
                    if let Some(n) = names.iter().map(Val::show).find(|n| self.sources.contains_key(n)) {
                        let t = self.template(&n)?;
                        self.inside(HashMap::new(), || self.run(&t.nodes, out))?;
                    }
                }
                Node::Import(e, n) => {
                    let all = self.macros(e)?.into_iter().map(|(k, v)| (text(k), v)).collect();
                    self.put(n, dict(all));
                }
                Node::From(e, names) => {
                    let all = self.macros(e)?;
                    for (n, to) in names {
                        if let Some(m) = all.iter().find(|m| m.0 == *n) {
                            self.put(to, m.1.clone());
                        }
                    }
                }
                Node::Macro(m) => self.put(&m.name, Val::Macro(m.clone())),
                Node::With(names, body) => {
                    let mut scope = HashMap::new();
                    for (n, e) in names {
                        scope.insert(n.clone(), self.eval(e)?);
                    }
                    self.inside(scope, || self.run(body, out))?;
                }
                Node::Filter(n, a, body) => {
                    let mut s = String::new();
                    self.run(body, &mut s)?;
                    let v = self.filter(html(s), n, a)?;
                    self.write(&v, out);
                }
            }
        }
        Ok(())
    }

    pub fn eval(&self, e: &Expr) -> Res<Val> {
        Ok(match e {
            Expr::Lit(v) => v.clone(),
            Expr::Name(n) => {
                let found = self.scopes.borrow().iter().rev().find_map(|s| s.get(n).cloned());
                found.unwrap_or_else(|| self.outside(n))
            }
            Expr::List(l) => list(l.iter().map(|e| self.eval(e)).collect::<Res<_>>()?),
            Expr::Dict(d) => dict(d.iter().map(|(k, v)| Ok((self.eval(k)?, self.eval(v)?))).collect::<Res<_>>()?),
            Expr::Attr(o, n) => self.attr(&self.eval(o)?, n),
            Expr::Item(o, i) => {
                let (o, i) = (self.eval(o)?, self.eval(i)?);
                match (&o, &i) {
                    (Val::Dict(d), k) => d.borrow().iter().find(|x| x.0.same(k)).map_or(Undef, |x| x.1.clone()),
                    (Val::List(_) | Str(..), Num(n)) => {
                        let all = o.items();
                        let at = if *n < 0.0 { all.len() as f64 + n } else { *n };
                        all.get(at as usize).filter(|_| at >= 0.0).cloned().unwrap_or(Undef)
                    }
                    (o, k) => self.attr(o, &k.show()),
                }
            }
            Expr::Slice(o, parts) => {
                let o = self.eval(o)?;
                let all = o.items();
                let n = all.len() as f64;
                let get = |p: &Option<Box<Expr>>, no: f64| -> Res<usize> {
                    let v = match p { Some(e) => self.eval(e)?.num(), Option::None => no };
                    Ok((if v < 0.0 { n + v } else { v }).clamp(0.0, n) as usize)
                };
                let (a, b) = (get(&parts[0], 0.0)?, get(&parts[1], n)?);
                let mut cut: Vec<Val> = if a < b { all[a..b].to_vec() } else { vec![] };
                if let Some(s) = &parts[2] {
                    let s = self.eval(s)?.num();
                    if s < 0.0 {
                        cut.reverse();
                    }
                    cut = cut.into_iter().step_by((s.abs() as usize).max(1)).collect();
                }
                if let Str(_, safe) = o { Str(cut.iter().map(Val::show).collect::<String>().into(), safe) } else { list(cut) }
            }
            Expr::Call(f, a) => return self.call(f, a),
            Expr::Filter(v, n, a) => {
                let v = self.eval(v)?;
                self.filter(v, n, a)?
            }
            Expr::Test(v, n, a) => {
                let v = self.eval(v)?;
                let first = a.list.first().map(|e| self.eval(e)).transpose()?.unwrap_or(Undef);
                Bool(self.test(&v, n, &first))
            }
            Expr::Not(e) => Bool(!self.eval(e)?.truth()),
            Expr::Neg(e) => Num(-self.eval(e)?.num()),
            Expr::If(c, a, b) => {
                if self.eval(c)?.truth() { self.eval(a)? } else { b.as_ref().map_or(Ok(Undef), |b| self.eval(b))? }
            }
            Expr::Cmp(first, rest) => {
                let mut a = self.eval(first)?;
                for (op, e) in rest {
                    let b = self.eval(e)?;
                    use std::cmp::Ordering::*;
                    let is_in = || match (&a, &b) {
                        (x, Str(s, _)) => s.contains(&x.show()),
                        (x, b) => b.items().iter().any(|y| y.same(x)),
                    };
                    let yes = match op.as_str() {
                        "==" => a.same(&b),
                        "!=" => !a.same(&b),
                        "in" => is_in(),
                        "not in" => !is_in(),
                        "<" => a.order(&b) == Less,
                        ">" => a.order(&b) == Greater,
                        "<=" => a.order(&b) != Greater,
                        _ => a.order(&b) != Less,
                    };
                    if !yes {
                        return Ok(Bool(false));
                    }
                    a = b;
                }
                Bool(true)
            }
            Expr::Bin(op, a, b) => {
                let x = self.eval(a)?;
                match op.as_str() {
                    "and" => return if x.truth() { self.eval(b) } else { Ok(x) },
                    "or" => return if x.truth() { Ok(x) } else { self.eval(b) },
                    _ => {}
                }
                let y = self.eval(b)?;
                match (op.as_str(), &x, &y) {
                    ("~", ..) | ("+", Str(..), _) | ("+", _, Str(..)) => glue(&[x, y], ""),
                    ("+", Val::List(_), Val::List(_)) => list([x.items(), y.items()].concat()),
                    ("%", Str(s, safe), _) => Str(percent(s, &if let Val::List(_) = y { y.items() } else { vec![y] }).into(), *safe),
                    ("*", Str(s, safe), n) => Str(s.repeat(n.num().clamp(0.0, 1000.0) as usize).into(), *safe),
                    (op, ..) => {
                        let (a, b) = (x.num(), y.num());
                        Num(match op {
                            "+" => a + b,
                            "-" => a - b,
                            "*" => a * b,
                            "**" => a.powf(b),
                            _ if b == 0.0 => 0.0,
                            "/" => a / b,
                            "//" => (a / b).floor(),
                            _ => a - b * (a / b).floor(),
                        })
                    }
                }
            }
        })
    }

    fn call(&self, f: &Expr, a: &Args) -> Res<Val> {
        let args: Vec<Val> = a.list.iter().map(|e| self.eval(e)).collect::<Res<_>>()?;
        let named: Vec<(&str, Val)> = a.named.iter().map(|(n, e)| Ok((n.as_str(), self.eval(e)?))).collect::<Res<_>>()?;
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Undef);
        let by = |n: &str| named.iter().find(|x| x.0 == n).map(|x| x.1.clone());
        let f = match f {
            Expr::Name(n) => {
                let mine = self.scopes.borrow().iter().rev().find_map(|s| s.get(n).cloned());
                match mine {
                    Some(m @ Val::Macro(_)) => m,
                    _ => return self.function(n, &args, &named),
                }
            }
            Expr::Attr(o, n) => {
                let o = self.eval(o)?;
                match (&o, n.as_str()) {
                    (Val::Dict(_), "get") => return Ok(o.key(&arg(0).show()).unwrap_or(if args.len() > 1 { arg(1) } else { None })),
                    (Val::Dict(d), "items") => return Ok(list(d.borrow().iter().map(|(k, v)| list(vec![k.clone(), v.clone()])).collect())),
                    (Val::Dict(_), "keys") => return Ok(list(o.items())),
                    (Val::Dict(d), "values") => return Ok(list(d.borrow().iter().map(|x| x.1.clone()).collect())),
                    (Val::Dict(d), "update") => {
                        for (k, v) in named {
                            d.borrow_mut().push((text(k), v));
                        }
                        return Ok(None);
                    }
                    (Val::List(l), "append") => {
                        l.borrow_mut().push(arg(0));
                        return Ok(None);
                    }
                    (Val::List(l), "extend") => {
                        l.borrow_mut().extend(arg(0).items());
                        return Ok(None);
                    }
                    (Val::List(l), "pop") => return Ok(l.borrow_mut().pop().unwrap_or(Undef)),
                    (Made(..) | Undef, "get") => {
                        let v = self.attr(&o, &arg(0).show());
                        return Ok(if matches!(v, Undef) && args.len() > 1 { arg(1) } else { v });
                    }
                    (Made(..), "strftime" | "isoformat") => return Ok(text("15 Jan 2026")),
                    (Str(s, safe), n) => return Ok(method(s, *safe, n, &args)),
                    _ => self.attr(&o, n),
                }
            }
            f => self.eval(f)?,
        };
        let Val::Macro(m) = f else { return Ok(Undef) };
        let mut scope = HashMap::new();
        for (i, (n, no)) in m.args.iter().enumerate() {
            let v = match (args.get(i), by(n), no) {
                (Some(v), ..) => v.clone(),
                (_, Some(v), _) => v,
                (_, _, Some(e)) => self.eval(e)?,
                _ => Undef,
            };
            scope.insert(n.clone(), v);
        }
        let mut s = String::new();
        self.inside(scope, || self.run(&m.body, &mut s))?;
        Ok(html(s))
    }

    fn function(&self, n: &str, args: &[Val], named: &[(&str, Val)]) -> Res<Val> {
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Undef);
        let by = |n: &str| named.iter().find(|x| x.0 == n).map(|x| x.1.clone());
        Ok(match n {
            "_" | "gettext" | "translate" | "t" | "trans" => {
                let key = arg(0).show();
                let find = |l: &str| self.words.get(l).and_then(|w| w.get(&key).cloned());
                text(find(&self.lang).or_else(|| find("en")).unwrap_or(key))
            }
            "url_for" | "static" => match (arg(0).show().as_str(), by("filename")) {
                (_, Some(f)) => text(format!("/static/{}", f.show().trim_start_matches('/'))),
                (f, _) if n == "static" => text(format!("/static/{}", f.trim_start_matches('/'))),
                (page, _) => text(format!("/{page}")),
            },
            "range" => {
                let (a, b) = if args.len() > 1 { (arg(0).num(), arg(1).num()) } else { (0.0, arg(0).num()) };
                let step = if args.len() > 2 { arg(2).num() } else { 1.0 };
                let n = if step == 0.0 { 0.0 } else { ((b - a) / step).ceil().clamp(0.0, 1000.0) };
                list((0..n as usize).map(|i| Num(a + step * i as f64)).collect())
            }
            "dict" | "namespace" => dict(named.iter().map(|(k, v)| (text(k), v.clone())).collect()),
            "super" => {
                let now = self.now.borrow().last().cloned();
                let mut s = String::new();
                if let Some((n, level)) = now {
                    self.block(&n, level + 1, &mut s)?;
                }
                html(s)
            }
            "get_flashed_messages" => list(vec![]),
            _ => Undef,
        })
    }

    fn test(&self, v: &Val, n: &str, a: &Val) -> bool {
        match n {
            "defined" => !matches!(v, Undef),
            "undefined" => matches!(v, Undef),
            "none" => matches!(v, None),
            "even" => v.num() % 2.0 == 0.0,
            "odd" => v.num() % 2.0 != 0.0,
            "string" => matches!(v, Str(..)),
            "number" => matches!(v, Num(_)),
            "mapping" => matches!(v, Val::Dict(_) | Made(..)),
            "iterable" | "sequence" => matches!(v, Val::List(_) | Val::Dict(_) | Str(..)),
            "true" => matches!(v, Bool(true)),
            "false" => matches!(v, Bool(false)),
            "divisibleby" => a.num() != 0.0 && v.num() % a.num() == 0.0,
            "in" => a.items().iter().any(|x| x.same(v)),
            _ => v.same(a),
        }
    }

    fn filter(&self, v: Val, name: &str, a: &Args) -> Res<Val> {
        let args: Vec<Val> = a.list.iter().map(|e| self.eval(e)).collect::<Res<_>>()?;
        let by = |n: &str| a.named.iter().find(|x| x.0 == n).map(|x| self.eval(&x.1)).transpose();
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Undef);
        let like = |s: String| if let Str(_, true) = v { html(s) } else { text(s) };
        let s = || v.show();
        let picture = |p: &Val| {
            let p = p.show();
            if p.is_empty() || p.starts_with('/') || p.contains("://") || p.starts_with("data:") { p } else { format!("/static/{p}") }
        };
        Ok(match name {
            "safe" => html(s()),
            "forceescape" => html(escape(&s())),
            "e" | "escape" => if let Str(_, true) = v { v } else { html(escape(&s())) },
            "default" | "d" => if matches!(v, Undef) || (arg(1).truth() || by("boolean")?.is_some_and(|b| b.truth())) && !v.truth() { arg(0) } else { v },
            "length" | "count" => Num(v.len() as f64),
            "upper" => like(s().to_uppercase()),
            "lower" => like(s().to_lowercase()),
            "capitalize" | "capfirst" => {
                let l = s().to_lowercase();
                let mut c = l.chars();
                like(c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()))
            }
            "title" => {
                let mut up = true;
                like(s().chars().map(|c| { let x = if up { c.to_uppercase().next().unwrap() } else { c.to_lowercase().next().unwrap() }; up = !c.is_alphanumeric() && c != '\''; x }).collect())
            }
            "trim" => like(s().trim().into()),
            "striptags" => {
                let mut on = true;
                text(s().chars().filter(|c| { if *c == '<' { on = false } let k = on; if *c == '>' { on = true } k }).collect::<String>())
            }
            "replace" => like(s().replace(&arg(0).show(), &arg(1).show())),
            "truncate" => {
                let n = if args.is_empty() { by("length")?.map_or(255.0, |n| n.num()) } else { arg(0).num() } as usize;
                if s().chars().count() > n + 5 { like(s().chars().take(n.saturating_sub(3)).collect::<String>() + "...") } else { v }
            }
            "join" => {
                let mut all = v.items();
                if let Some(k) = by("attribute")? {
                    all = all.iter().map(|x| self.attr(x, &k.show())).collect();
                }
                glue(&all, &arg(0).show())
            }
            "first" => v.items().first().cloned().unwrap_or(Undef),
            "last" => v.items().last().cloned().unwrap_or(Undef),
            "list" => list(v.items()),
            "reverse" => { let mut l = v.items(); l.reverse(); list(l) }
            "unique" => { let mut o: Vec<Val> = vec![]; for x in v.items() { if !o.iter().any(|y| y.same(&x)) { o.push(x) } } list(o) }
            "items" | "dictsort" => if let Val::Dict(d) = &v { list(d.borrow().iter().map(|(k, x)| list(vec![k.clone(), x.clone()])).collect()) } else { list(vec![]) },
            "sort" => {
                let k = by("attribute")?.map(|k| k.show());
                let get = |x: &Val| k.as_ref().map_or(x.clone(), |k| self.attr(x, k));
                let mut l = v.items();
                l.sort_by(|a, b| get(a).order(&get(b)));
                if by("reverse")?.is_some_and(|r| r.truth()) { l.reverse() }
                list(l)
            }
            "sum" => {
                let k = by("attribute")?.map(|k| k.show());
                Num(v.items().iter().map(|x| k.as_ref().map_or(x.clone(), |k| self.attr(x, k)).num()).sum())
            }
            "max" | "min" => {
                let l = v.items();
                let best = if name == "max" { l.iter().max_by(|a, b| a.order(b)) } else { l.iter().min_by(|a, b| a.order(b)) };
                best.cloned().unwrap_or(Undef)
            }
            "map" => {
                let k = by("attribute")?.map(|k| k.show());
                let mut out = vec![];
                for x in v.items() {
                    out.push(match &k {
                        Some(k) => self.attr(&x, k),
                        Option::None => self.filter(x, &arg(0).show(), &Args::default())?,
                    });
                }
                list(out)
            }
            "select" | "reject" | "selectattr" | "rejectattr" => {
                let by_attr = name.ends_with("attr");
                let skip = by_attr as usize;
                let want = name.starts_with("select");
                list(v.items().into_iter().filter(|x| {
                    let y = if by_attr { self.attr(x, &arg(0).show()) } else { x.clone() };
                    (if args.len() > skip { self.test(&y, &arg(skip).show(), &arg(skip + 1)) } else { y.truth() }) == want
                }).collect())
            }
            "abs" => Num(v.num().abs()),
            "int" => Num(v.num().trunc()),
            "float" => Num(v.num()),
            "round" => { let m = 10f64.powf(arg(0).num()); Num((v.num() * m).round() / m) }
            "string" => like(s()),
            "tojson" => html(v.json(true)),
            "format" => like(percent(&s(), &args)),
            "urlencode" => text(s().bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>()),
            "static" => self.function("static", &[v], &[])?,
            // The website's own: pictures and prices.
            "image_url" | "thumb" => text(picture(&v)),
            "thumb_srcset" => text(""),
            "format_price" | "currency" | "price" => text(format!("₪{:.2}", v.num())),
            "was_price" => Undef,
            _ => v,
        })
    }

    // ---------- examples for what only the running website knows ----------

    fn say<'a>(&self, en: &'a str, he: &'a str, ar: &'a str) -> &'a str {
        match self.lang.as_str() { "he" | "iw" => he, "ar" => ar, _ => en }
    }

    fn outside(&self, n: &str) -> Val {
        let many = |kind: &str, n: usize| {
            self.examples.set(true);
            list((0..n).map(|i| Made(kind.into(), i)).collect())
        };
        let one = |kind: &str| {
            self.examples.set(true);
            Made(kind.into(), 0)
        };
        match n {
            "current_lang" | "page_lang" | "lang" | "language" | "LANGUAGE_CODE" | "locale" => text(&self.lang),
            "request" => dict(vec![(text("path"), text("/")), (text("args"), dict(vec![])), (text("form"), dict(vec![])), (text("url"), text("/"))]),
            "hero_slides" => many("slide", 5),
            "product_images" => many("image", 3),
            "collections" => many("collection", 3),
            "product_types" => many("product_type", 2),
            "sizes" => many("size", 2),
            "product" | "order" | "user" | "review" | "slip" | "store" | "shipping_info" | "address" | "customer" => one(n),
            "best_sellers" | "wished" | "related" | "wishlist_items" => many("product", 4),
            "size_options" => many("size", 2),
            "legal_updated" => text("15.1.2026"),
            "cart_items" | "order_items" => many("item", 2),
            "orders" | "recent_orders" | "reviews" | "addresses" | "users" | "requests" | "coupons" | "subscribers" | "logs" | "shipping_zones" => many(n.trim_end_matches("es").trim_end_matches('s'), 3),
            "total_pages" | "current_page" | "page" | "pages" => Num(1.0),
            "per_page" => Num(8.0),
            "total" | "total_products" | "total_price" | "subtotal" => Num(if n == "total_products" { 8.0 } else { 100.0 }),
            n if n.ends_with("products") => many("product", 8),
            _ => Undef,
        }
    }

    fn attr(&self, o: &Val, n: &str) -> Val {
        let Made(kind, i) = o else { return o.key(n).unwrap_or(Undef) };
        let i = *i;
        let picture = || {
            let p = if self.pictures.is_empty() { Option::None } else { Some(&self.pictures[i % self.pictures.len()]) };
            p.map_or(Undef, |p| text(format!("/{p}")))
        };
        let end = |e: &str| n == e || n.ends_with(&format!("_{e}"));
        const SCENTS: [&str; 5] = ["rosso", "nero", "grigio", "blu", "verde"];
        match n {
            "scent" => text(SCENTS[i % 5]),
            "image_large" | "image_small" if &**kind == "slide" => {
                let want = format!("-{}-{}", SCENTS[i % 5], if n == "image_large" { "760" } else { "420" });
                self.all_files.iter().find(|f| f.contains(&want)).map_or_else(picture, |f| text(format!("/{f}")))
            }
            "product" => Made("product".into(), i),
            "order" | "user" | "customer" => Made(n.into(), i),
            "order_items" | "items" => list((0..2).map(|i| Made("item".into(), i)).collect()),
            "size" if &**kind == "product" => text("100ml"),
            "product_type" if &**kind != n => text("Eau de Parfum"),
            "collection" | "product_type" | "size" => choice(n, i).map_or(Undef, text),
            "top_notes" => text(self.say("Bergamot, Lemon", "ברגמוט, לימון", "برغموت, ليمون")),
            "middle_notes" => text(self.say("Rose, Jasmine", "ורד, יסמין", "ورد, ياسمين")),
            "base_notes" => text(self.say("Amber, Musk", "ענבר, מאסק", "عنبر, مسك")),
            "longevity" | "sillage" => {
                // Use a value the website has a word for.
                let start = format!("{n}_");
                let w = self.words.get("en").and_then(|w| w.keys().filter(|k| k.starts_with(&start)).max());
                w.map_or(Undef, |w| text(&w[start.len()..]))
            }
            "description" | "comment" | "text" | "message" | "body" => text(self.say("An example text. The real one comes from your website.", "טקסט לדוגמה. הטקסט האמיתי מגיע מהאתר.", "نص للمثال. النص الحقيقي يأتي من موقعك.")),
            "status" => text("pending"),
            "rating" => Num(5.0),
            "quantity" | "stock" => Num(if &**kind == "item" { 1.0 } else { 20.0 }),
            "is_visible" | "is_active" => Bool(true),
            "first_name" => text(self.say("Noa", "נועה", "نور")),
            "last_name" => text(self.say("Example", "דוגמה", "مثال")),
            "city" => text(self.say("Haifa", "חיפה", "حيفا")),
            "address" | "street" => text(self.say("1 Example Street", "רחוב הדוגמה 1", "شارع المثال 1")),
            "threshold" => Num(600.0),
            "cost" => Num(50.0),
            "compare_at_price" => None,
            _ if end("id") || end("number") && &**kind != "store" => Num(1001.0 + i as f64),
            _ if end("name") => {
                let what = match &**kind {
                    "store" => return text(self.say("Your business name", "שם העסק", "اسم المتجر")),
                    "user" | "customer" | "review" | "address" => return text(self.say("Noa Example", "נועה דוגמה", "نور مثال")),
                    _ => self.say("Example product", "מוצר לדוגמה", "منتج للمثال"),
                };
                text(format!("{what} {}", i + 1))
            }
            _ if end("price") || end("total") || end("amount") => Num([189.0, 249.0, 129.0, 319.0][i % 4]),
            _ if end("path") || end("image") || end("img") || end("photo") => picture(),
            _ if end("at") || end("date") => text("15 Jan 2026"),
            _ if end("email") => text("name@example.com"),
            _ if end("phone") || end("mobile") => text("050-000-0000"),
            _ => Undef,
        }
    }
}

fn glue(all: &[Val], with: &str) -> Val {
    let safe = all.iter().any(|v| matches!(v, Str(_, true)));
    let parts: Vec<String> = all.iter().map(|v| if safe && !matches!(v, Str(_, true)) { escape(&v.show()) } else { v.show() }).collect();
    Str(parts.join(with).into(), safe)
}

/// "%.2f" and its family.
fn percent(s: &str, args: &[Val]) -> String {
    let (mut out, mut n) = (String::new(), 0);
    let mut c = s.chars().peekable();
    while let Some(x) = c.next() {
        if x != '%' {
            out.push(x);
            continue;
        }
        let mut spec = String::new();
        while c.peek().is_some_and(|c| "0123456789.+-, ".contains(*c)) {
            spec.push(c.next().unwrap());
        }
        let v = args.get(n).cloned().unwrap_or(Undef);
        match c.next() {
            Some('%') => {
                out.push('%');
                continue;
            }
            Some('f') => out += &format!("{:.*}", spec.split('.').nth(1).and_then(|p| p.parse().ok()).unwrap_or(6), v.num()),
            Some('d' | 'i') => {
                let w = spec.trim_start_matches('0').parse().unwrap_or(0);
                out += &if spec.starts_with('0') { format!("{:0w$}", v.num() as i64) } else { format!("{:w$}", v.num() as i64) };
            }
            Some(_) => out += &v.show(),
            Option::None => out.push('%'),
        }
        n += 1;
    }
    out
}

fn method(s: &str, safe: bool, n: &str, args: &[Val]) -> Val {
    let a = args.first().map(Val::show);
    let first = a.clone().unwrap_or_default();
    let t = |x: String| Str(x.into(), safe);
    let set: Vec<char> = a.as_ref().map_or(vec![' ', '\n', '\t', '\r'], |a| a.chars().collect());
    match n {
        "split" => match a {
            Some(a) if !a.is_empty() => {
                let max = args.get(1).map_or(usize::MAX, |n| n.num() as usize + 1);
                list(s.splitn(max, &a).map(text).collect())
            }
            _ => list(s.split_whitespace().map(text).collect()),
        },
        "splitlines" => list(s.lines().map(text).collect()),
        "upper" => t(s.to_uppercase()),
        "lower" => t(s.to_lowercase()),
        "strip" => t(s.trim_matches(&set[..]).into()),
        "lstrip" => t(s.trim_start_matches(&set[..]).into()),
        "rstrip" => t(s.trim_end_matches(&set[..]).into()),
        "startswith" => Bool(s.starts_with(&first)),
        "endswith" => Bool(s.ends_with(&first)),
        "replace" => t(s.replace(&first, &args.get(1).map(Val::show).unwrap_or_default())),
        "join" => glue(&args.first().map(Val::items).unwrap_or_default(), s),
        "count" => Num(s.matches(&first).count() as f64),
        "find" => Num(s.find(&first).map_or(-1.0, |i| s[..i].chars().count() as f64)),
        "title" | "capitalize" => {
            let mut c = s.chars();
            t(c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()))
        }
        "format" => {
            let mut out = s.to_string();
            for v in args {
                // "{}", "{:,}" or "{:,.2f}".
                let Some(i) = out.find("{}").into_iter().chain(out.find("{:")).min() else { break };
                let Some(n) = out[i..].find('}') else { break };
                let spec = out[i + 1..i + n].trim_start_matches(':').to_string();
                let mut t = match spec.trim_end_matches('f').rsplit_once('.') {
                    Some((_, d)) => format!("{:.*}", d.parse().unwrap_or(2), v.num()),
                    _ if spec.is_empty() => v.show(),
                    _ => format!("{}", v.num()),
                };
                if spec.contains(',') {
                    let end = t.find('.').unwrap_or(t.len());
                    let start = t.starts_with('-') as usize;
                    (start + 1..end).rev().filter(|k| (end - k) % 3 == 0).for_each(|k| t.insert(k, ','));
                }
                out.replace_range(i..i + n + 1, &t);
            }
            t(out)
        }
        _ => Undef,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(files: &[(&str, &str)], page: &str) -> String {
        let mut m = Maker { lang: "he".into(), ..Default::default() };
        m.sources = files.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        words("X = 1\nTRANSLATIONS = {\n 'en': {'home': 'Home', 'only': \"It's\"},  # note\n 'he': {'home': 'בית' ' שלי'},\n}\nTRANSLATIONS['he'].update({\n  'shop': 'חנות',\n})\n", &mut m.words);
        m.page(page).unwrap()
    }
    fn one(t: &str) -> String {
        make(&[("a.html", t)], "a.html")
    }

    #[test]
    fn joins_a_page_with_its_base() {
        let base = "<html dir=\"{{ 'rtl' if current_lang in ('he', 'ar') else 'ltr' }}\"><link href=\"{{ url_for('static', filename='css/output.css') }}\">{% block head %}<i>{% endblock %}<h1>{{ x }}</h1>{% block content %}{% endblock %}{% include 'p/foot.html' %}";
        let page = "{% extends 'base.html' %}{% set x = 'A&B' %}{% block head %}{{ super() }}<b>{% endblock %} lost {% block content %}{{ _('home') }}|{{ _('only') }}|{{ _('shop') }}{% endblock %}";
        assert_eq!(
            make(&[("base.html", base), ("p.html", page), ("p/foot.html", "<footer>{# no #}</footer>")], "p.html"),
            "<html dir=\"rtl\"><link href=\"/static/css/output.css\"><i><b><h1>A&amp;B</h1>בית שלי|It&#39;s|חנות<footer></footer>"
        );
    }

    #[test]
    fn loops_macros_and_filters() {
        assert_eq!(one("{% for a, b in (('x', 1), ('y', 2)) %}{{ loop.index }}{{ a }}{{ b }}{% if not loop.last %}, {% endif %}{% else %}no{% endfor %}"), "1x1, 2y2");
        assert_eq!(one("{% macro m(p, q='z') %}{%- set l = [] -%}{%- for n in p.split(',') -%}{% set _ = l.append(n|trim) %}{%- endfor -%}<u>{{ l|join('+') }}{{ q }}</u>{% endmacro %}{{ m('a, b') }}{{ m('c', q='<') }}{{ _('home') }}"), "<u>a+bz</u><u>c&lt;</u>בית שלי");
        assert_eq!(one("{{ '%.2f'|format(3.14159) }} {{ [2, 3]|max }} {{ (100 / 3)|round|int }} {{ {'a': {'b': 1}}['a'].b }} {{ nothing.at.all or 'x' }} {{ 'abc'[1:] }} {{ [1,2,3][-1] }}"), "3.14 3 33 1 x bc 3");
        assert_eq!(one("{% with s = 'k' %}{{ s|upper ~ 1 }}{% endwith %}{{ s }}{{ {'a': '<'}|tojson }}{% if 3 is odd and not 1 > 2 %}y{% endif %}"), "K1{\"a\": \"\\u003c\"}y");
        assert_eq!(one("<a b=\"{{ {'k': 1, 'a': 'x'}|tojson|forceescape }}\">"), "<a b=\"{&#34;a&#34;: &#34;x&#34;, &#34;k&#34;: 1}\">");
        assert_eq!(one("{{ '{:,} {} {:,.2f}'.format(1234567, 'x', 1234.5) }}"), "1,234,567 x 1,234.50");
        assert_eq!(one("{% raw %}{{ no }}{% endraw %}{% set b %}<i>{% endset %}{{ b }}"), "{{ no }}<i>");
    }

    #[test]
    fn fills_in_examples() {
        assert_eq!(one("{% for p in mens_products[:2] %}{{ p.product_id }} {{ p.price|format_price }};{% endfor %}"), "1001 ₪189.00;1002 ₪249.00;");
        assert_eq!(one("{% if error %}bad{% endif %}{% for c, m in get_flashed_messages() %}x{% endfor %}"), "");
    }
}
