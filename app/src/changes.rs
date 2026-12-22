//! What the person changed, with the old and new value of each thing.

use crate::json::{map, Json};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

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

#[derive(Clone, PartialEq, Debug)]
pub struct AttrChange {
    pub id: u32,
    pub name: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct PictureChange {
    pub old_name: String,
    pub new_name: String,
    pub attrs: Vec<AttrChange>,
}

/// The items inside a group: before, and now. Covers adding, deleting and a new order.
#[derive(Clone, PartialEq, Debug)]
pub struct Place {
    pub old: Vec<u32>,
    pub new: Vec<u32>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Added {
    /// "text", "box", "button", "picture", "copy", or "pasted" when there is no original on this page
    pub kind: String,
    pub html: String,
    /// For a copy: each new number and the number it was copied from.
    pub from: Vec<(u32, u32)>,
    /// For something pasted: what it is.
    pub what: String,
    /// CSS it needs to look as it did where it was copied, for each screen.
    pub look: Rc<[String]>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Comment {
    pub id: u32,
    pub screen: usize,
    pub item: u32,
    /// Where on the item, from 0 to 1, and where on the page in pixels.
    pub across: f64,
    pub down: f64,
    pub x: f64,
    pub y: f64,
    pub text: String,
}

/// Look and position belong to one screen; everything else belongs to the page.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Changes {
    pub styles: BTreeMap<(usize, u32, String), StyleChange>,
    pub texts: BTreeMap<u32, TextChange>,
    pub pictures: BTreeMap<u32, PictureChange>,
    pub places: BTreeMap<u32, Place>,
    pub added: BTreeMap<u32, Added>,
    pub names: BTreeMap<u32, String>,
    pub locked: BTreeSet<u32>,
    pub comments: Vec<Comment>,
}

impl Changes {
    pub fn of(&self, screen: usize, id: u32) -> Vec<(String, StyleChange)> {
        self.styles.iter().filter(|(k, _)| k.0 == screen && k.1 == id).map(|(k, c)| (k.2.clone(), c.clone())).collect()
    }

    pub fn hidden(&self, screen: usize, id: u32) -> bool {
        self.styles.get(&(screen, id, "display".into())).is_some_and(|c| c.new == "none")
    }

    /// Set which items a group holds. Back to how it was means there is no change.
    pub fn set_place(&mut self, parent: u32, now: Vec<u32>, new: Vec<u32>) {
        let p = self.places.entry(parent).or_insert(Place { old: now, new: vec![] });
        p.new = new;
        if p.old == p.new {
            self.places.remove(&parent);
        }
    }

    /// Drop everything known about these items.
    pub fn forget(&mut self, ids: &[u32]) {
        self.styles.retain(|k, _| !ids.contains(&k.1));
        self.texts.retain(|k, _| !ids.contains(k));
        self.pictures.retain(|k, _| !ids.contains(k));
        self.places.retain(|k, _| !ids.contains(k));
        self.added.retain(|k, _| !ids.contains(k));
        self.names.retain(|k, _| !ids.contains(k));
        self.locked.retain(|k| !ids.contains(k));
    }

    /// The highest number in use for new items and comments.
    pub fn last_id(&self) -> u32 {
        let copies = self.added.iter().flat_map(|(k, a)| a.from.iter().map(|f| f.0).chain([*k]));
        copies.chain(self.comments.iter().map(|c| c.id)).max().unwrap_or(0)
    }

    pub fn to_json(&self) -> Json {
        let ids = |v: &[u32]| Json::from(v.to_vec());
        map([
            ("version", 1.0.into()),
            ("styles", Json::List(self.styles.iter().map(|((s, i, p), c)| Json::List(vec![(*s).into(), (*i).into(), p.clone().into(), c.old.clone().into(), c.new.clone().into(), c.inline.0.clone().into(), c.inline.1.clone().into()])).collect())),
            ("texts", Json::List(self.texts.iter().map(|(i, t)| Json::List(vec![(*i).into(), t.old_html.clone().into(), t.new_html.clone().into(), t.old_tidy.clone().into()])).collect())),
            ("pictures", Json::List(self.pictures.iter().map(|(i, p)| map([
                ("id", (*i).into()), ("old", p.old_name.clone().into()), ("new", p.new_name.clone().into()),
                ("attrs", Json::List(p.attrs.iter().map(|a| Json::List(vec![a.id.into(), a.name.clone().into(), a.old.clone().into(), a.new.clone().into()])).collect())),
            ])).collect())),
            ("places", Json::List(self.places.iter().map(|(i, p)| Json::List(vec![(*i).into(), ids(&p.old), ids(&p.new)])).collect())),
            ("added", Json::List(self.added.iter().map(|(i, a)| map([
                ("id", (*i).into()), ("kind", a.kind.clone().into()), ("html", a.html.clone().into()), ("what", a.what.clone().into()), ("look", a.look.to_vec().into()),
                ("from", Json::List(a.from.iter().map(|f| Json::List(vec![f.0.into(), f.1.into()])).collect())),
            ])).collect())),
            ("names", Json::List(self.names.iter().map(|(i, n)| Json::List(vec![(*i).into(), n.clone().into()])).collect())),
            ("locked", ids(&self.locked.iter().copied().collect::<Vec<_>>())),
            ("comments", Json::List(self.comments.iter().map(|c| map([
                ("id", c.id.into()), ("screen", c.screen.into()), ("item", c.item.into()), ("across", c.across.into()), ("down", c.down.into()),
                ("x", c.x.into()), ("y", c.y.into()), ("text", c.text.clone().into()),
            ])).collect())),
        ])
    }

    pub fn from_json(j: &Json) -> Option<Changes> {
        if j.get("version").num() != 1.0 {
            return None;
        }
        let id = |j: Option<&Json>| j.map_or(0, |n| n.num() as u32);
        let text = |j: Option<&Json>| j.map(Json::text).unwrap_or_default();
        let ids = |j: Option<&Json>| j.map_or(vec![], |l| l.list().iter().map(|n| n.num() as u32).collect::<Vec<u32>>());
        let rows = |k: &str| j.get(k).list().iter();
        Some(Changes {
            styles: rows("styles").map(|r| {
                let r = r.list();
                let c = StyleChange { old: text(r.get(3)), new: text(r.get(4)), inline: (text(r.get(5)), text(r.get(6))) };
                ((id(r.first()) as usize, id(r.get(1)), text(r.get(2))), c)
            }).collect(),
            texts: rows("texts").map(|r| {
                let r = r.list();
                (id(r.first()), TextChange { old_html: text(r.get(1)), new_html: text(r.get(2)), old_tidy: text(r.get(3)) })
            }).collect(),
            pictures: rows("pictures").map(|r| {
                let attrs = r.get("attrs").list().iter().map(|a| {
                    let a = a.list();
                    AttrChange { id: id(a.first()), name: text(a.get(1)), old: a.get(2).and_then(Json::maybe), new: a.get(3).and_then(Json::maybe) }
                });
                (id(Some(r.get("id"))), PictureChange { old_name: r.get("old").text(), new_name: r.get("new").text(), attrs: attrs.collect() })
            }).collect(),
            places: rows("places").map(|r| {
                let r = r.list();
                (id(r.first()), Place { old: ids(r.get(1)), new: ids(r.get(2)) })
            }).collect(),
            added: rows("added").map(|r| {
                let from = r.get("from").list().iter().map(|f| (id(f.list().first()), id(f.list().get(1))));
                (id(Some(r.get("id"))), Added { kind: r.get("kind").text(), html: r.get("html").text(), from: from.collect(), what: r.get("what").text(), look: r.get("look").list().iter().map(Json::text).collect() })
            }).collect(),
            names: rows("names").map(|r| (id(r.list().first()), text(r.list().get(1)))).collect(),
            locked: ids(Some(j.get("locked"))).into_iter().collect(),
            comments: rows("comments").map(|c| Comment {
                id: id(Some(c.get("id"))),
                screen: c.get("screen").num() as usize,
                item: id(Some(c.get("item"))),
                across: c.get("across").num(),
                down: c.get("down").num(),
                x: c.get("x").num(),
                y: c.get("y").num(),
                text: c.get("text").text(),
            }).collect(),
        })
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
    fn saved_work_comes_back_the_same() {
        let mut c = Changes::default();
        c.styles.insert((1, 7, "color".into()), StyleChange { old: "a".into(), new: "b".into(), inline: ("c".into(), "important".into()) });
        c.texts.insert(3, TextChange { old_html: "ישן".into(), new_html: "חדש<br>".into(), old_tidy: "x".into() });
        let attr = |old: Option<&str>| AttrChange { id: 4, name: "src".into(), old: old.map(Into::into), new: None };
        c.pictures.insert(4, PictureChange { old_name: "a.svg".into(), new_name: "b.png".into(), attrs: vec![attr(None), attr(Some(""))] });
        c.set_place(2, vec![3, 4], vec![4, 90, 3]);
        c.added.insert(90, Added { kind: "copy".into(), html: "<p>".into(), from: vec![(90, 3), (91, 5)], what: String::new(), look: Rc::default() });
        c.added.insert(92, Added { kind: "pasted".into(), html: "<i>".into(), from: vec![(92, 0)], what: "box".into(), look: vec!["a{}".to_string(), String::new()].into() });
        c.names.insert(3, "כותרת".into());
        c.locked.insert(4);
        c.comments.push(Comment { id: 95, screen: 1, item: 3, across: 0.5, down: 0.25, x: 1.0, y: 2.0, text: "שלום\n\"".into() });
        assert_eq!(c.last_id(), 95);
        assert_eq!(Changes::from_json(&Json::parse(&c.to_json().write(false)).unwrap()), Some(c.clone()));
        c.set_place(2, vec![], vec![3, 4]);
        assert!(c.places.is_empty());
        assert_eq!(Changes::from_json(&Json::Null), None);
    }

    #[test]
    fn no_minus_zero() {
        assert_eq!(px(-0.001), "0px");
    }
}
