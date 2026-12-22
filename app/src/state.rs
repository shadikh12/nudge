//! Applying changes to the page, and undo / redo.

use crate::changes::{Added, Changes};
use crate::edit::{put_inline, Pick};
use crate::item;
use crate::ui::{App, Frame};
use std::collections::BTreeSet;
use wasm_bindgen::JsCast;
use web_sys::*;

#[derive(Default)]
pub struct History {
    undo: Vec<Changes>,
    redo: Vec<Changes>,
    /// The state after the last finished action.
    now: Changes,
    tag: String,
    at: f64,
}

impl History {
    pub fn starting_with(now: Changes) -> Self {
        History { now, ..Default::default() }
    }
}

impl Frame {
    /// Find an item, also when it is deleted (it is kept aside, so undo can bring it back).
    pub fn find(&self, id: u32) -> Option<Element> {
        let doc = self.iframe.content_document()?;
        item::find(&doc, id).or_else(|| {
            let shelf = self.shelf.borrow();
            shelf.get(&id).cloned().or_else(|| shelf.values().find_map(|e| e.query_selector(&format!("[data-nudge=\"{id}\"]")).ok()?))
        })
    }

    /// Put exactly these items in a group, in this order. Spaces between items stay where they were.
    fn arrange(&self, parent: &Element, id: u32, want: &[u32], added: &std::collections::BTreeMap<u32, Added>) -> bool {
        let doc = parent.owner_document().unwrap();
        let mut gaps = self.gaps.borrow_mut();
        let gaps = gaps.entry(id).or_insert_with(|| {
            let mut all = vec![vec![]];
            let list = parent.child_nodes();
            for n in (0..list.length()).filter_map(|i| list.item(i)) {
                if n.node_type() == Node::ELEMENT_NODE {
                    all.push(vec![]);
                } else {
                    all.last_mut().unwrap().push(n);
                }
            }
            all
        });
        let now = item::ids(parent);
        if now == want {
            return false;
        }
        let mut made = false;
        let mut shelf = self.shelf.borrow_mut();
        for el in item::children(parent) {
            if let Some(i) = item::id(&el) {
                shelf.insert(i, el);
            }
        }
        while let Some(n) = parent.first_child() {
            let _ = parent.remove_child(&n);
        }
        let put = |n: &Node| {
            let _ = parent.append_child(n);
        };
        let spaced = gaps.iter().skip(1).any(|g| !g.is_empty());
        let last = gaps.len() - 1;
        for (k, i) in want.iter().enumerate() {
            let el = shelf.remove(i).or_else(|| {
                made = true;
                let t: HtmlTemplateElement = doc.create_element("template").ok()?.unchecked_into();
                t.set_inner_html(&added.get(i)?.html);
                let el = t.content().first_element_child()?;
                doc.adopt_node(&el).ok()?;
                Some(el)
            });
            if k < last {
                gaps[k].iter().for_each(put);
            } else if spaced {
                put(&doc.create_text_node("\n"));
            }
            if let Some(el) = el {
                put(&el);
            }
        }
        for g in &gaps[want.len().min(last)..last] {
            // Loose words between items are never lost, even when the items around them are gone.
            g.iter().filter(|n| n.node_value().is_some_and(|t| !t.trim().is_empty())).for_each(put);
        }
        gaps[last].iter().for_each(put);
        made
    }

    /// The CSS of pasted items.
    fn put_looks(&self, css: &str) {
        let Some(doc) = self.iframe.content_document() else { return };
        let style = doc.query_selector("style[data-looks]").ok().flatten().or_else(|| {
            let s = doc.create_element("style").ok()?;
            s.set_attribute("data-looks", "").ok()?;
            doc.query_selector("head").ok()??.append_child(&s).ok()?;
            Some(s)
        });
        if let Some(s) = style {
            s.set_text_content(Some(css));
        }
    }

    fn apply(&self, screen: usize, old: &Changes, new: &Changes) {
        let mut made = false;
        let parents: BTreeSet<u32> = old.places.keys().chain(new.places.keys()).copied().collect();
        for id in parents {
            let want = new.places.get(&id).map(|p| &p.new).or(old.places.get(&id).map(|p| &p.old)).unwrap();
            if let Some(parent) = self.find(id) {
                made |= self.arrange(&parent, id, want, &new.added);
            }
        }
        let looks = |c: &Changes| c.added.values().filter_map(|a| a.look.get(screen)).filter(|l| !l.is_empty()).cloned().collect::<Vec<_>>();
        let want = looks(new);
        if want != looks(old) {
            self.put_looks(&want.join("\n"));
        }
        for id in old.texts.keys().chain(new.texts.keys()).copied().collect::<BTreeSet<u32>>() {
            let was = old.texts.get(&id).map(|t| &t.new_html);
            let want = new.texts.get(&id).map(|t| &t.new_html);
            if was == want && !made {
                continue;
            }
            let html = want.or(old.texts.get(&id).map(|t| &t.old_html)).unwrap();
            if let Some(el) = self.find(id) {
                item::put_html(&el, html);
            }
        }
        let set = |id: u32, name: &str, value: &Option<String>| {
            let Some(el) = self.find(id) else { return };
            if el.get_attribute(name) != *value {
                let _ = match value {
                    Some(v) => el.set_attribute(name, v),
                    None => el.remove_attribute(name),
                };
            }
        };
        for (id, p) in &old.pictures {
            if !new.pictures.contains_key(id) {
                p.attrs.iter().for_each(|a| set(a.id, &a.name, &a.old));
            }
        }
        for a in new.pictures.values().flat_map(|p| &p.attrs) {
            set(a.id, &a.name, &a.new);
        }
        for ((s, id, name), c) in &old.styles {
            if *s == screen && !new.styles.contains_key(&(*s, *id, name.clone())) {
                if let Some(el) = self.find(*id) {
                    put_inline(&el, name, &c.inline);
                }
            }
        }
        for ((s, id, name), c) in &new.styles {
            if *s == screen {
                if let Some(el) = self.find(*id) {
                    let _ = item::html(&el).style().set_property_with_priority(name, &c.new, "important");
                }
            }
        }
    }
}

impl App {
    /// Show this state on every screen.
    pub fn apply(&self, new: Changes) {
        let old = self.changes.replace(new.clone());
        for (screen, f) in self.frames.borrow().iter().enumerate() {
            f.apply(screen, &old, &new);
        }
    }

    pub fn edit(&self, change: impl FnOnce(&mut Changes)) {
        let mut c = self.changes.borrow().clone();
        change(&mut c);
        self.apply(c);
    }

    /// An action is finished: remember it for undo, save it and bring everything on screen up to date.
    /// Quick repeats with the same tag (holding an arrow key) count as one action.
    pub fn done(&self, tag: &str) {
        self.refit();
        let now = self.changes.borrow().clone();
        let mut h = self.history.borrow_mut();
        if h.now != now {
            let t = js_sys::Date::now();
            let same = !tag.is_empty() && h.tag == tag && t - h.at < 1000.0 && !h.undo.is_empty();
            let before = std::mem::replace(&mut h.now, now);
            if !same {
                h.undo.push(before);
                if h.undo.len() > 300 {
                    h.undo.remove(0);
                }
            }
            h.redo.clear();
            h.tag = tag.into();
            h.at = t;
            drop(h);
            self.save_soon();
        } else {
            drop(h);
        }
        self.refresh();
        self.draw();
    }

    pub fn undo(&self, back: bool) {
        self.cancel_drag();
        self.stop_typing();
        self.close_note(true);
        self.set_tool(None);
        self.done("");
        let mut h = self.history.borrow_mut();
        let Some(target) = (if back { h.undo.pop() } else { h.redo.pop() }) else { return };
        let was = std::mem::replace(&mut h.now, target.clone());
        if back { h.redo.push(was) } else { h.undo.push(was) }
        h.tag.clear();
        drop(h);
        self.apply(target);
        if self.pick.get().is_some_and(|p| self.element(p).is_none()) {
            self.pick.set(None);
        }
        self.refit();
        self.save_soon();
        self.refresh();
        self.draw();
    }

    /// Bring the panels up to date with the page and the selection.
    pub fn refresh(&self) {
        {
            let h = self.history.borrow();
            let off = |id: &str, off: bool| self.el(id).unchecked_into::<HtmlButtonElement>().set_disabled(off);
            off("undo", h.undo.is_empty());
            off("redo", h.redo.is_empty());
        }
        self.show_layers();
        self.show_panel();
        self.show_pins();
        self.show_count();
    }

    /// The screens a change in the side panel applies to.
    pub fn scope(&self) -> Vec<Pick> {
        let Some(p) = self.pick.get() else { return vec![] };
        if self.both.get() { (0..self.frames.borrow().len()).map(|screen| Pick { screen, id: p.id }).collect() } else { vec![p] }
    }

    pub fn set_both(&self, on: bool) {
        self.both.set(on);
        for (id, on) in [("this-screen", !on), ("both-screens", on)] {
            let _ = self.el(id).set_attribute("aria-pressed", if on { "true" } else { "false" });
        }
    }
}
