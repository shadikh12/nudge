//! The list of everything on the page.

use crate::edit::Pick;
use crate::item;
use crate::ui::{on, App};
use wasm_bindgen::JsCast;
use web_sys::*;

const SHOWN: &str = r#"<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M1.5 10s3-5.5 8.5-5.5S18.5 10 18.5 10s-3 5.5-8.5 5.5S1.5 10 1.5 10z"/><circle cx="10" cy="10" r="2.5"/></svg>"#;
const HIDDEN: &str = r#"<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M1.5 9s3 4.5 8.5 4.5S18.5 9 18.5 9M4 12l-1.5 2M10 13.5V16M16 12l1.5 2"/></svg>"#;
const OPEN: &str = r#"<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M5.5 9V6.5a4.5 4.5 0 0 1 8.7-1.5M4 9h12v8H4z"/></svg>"#;
const LOCKED: &str = r#"<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M5.5 9V6.5a4.5 4.5 0 0 1 9 0V9M4 9h12v8H4z"/></svg>"#;

pub struct Row {
    id: u32,
    depth: usize,
}

impl App {
    pub fn connect_layers(&self) {
        let list = self.el("layer-list");
        let app = self.rc();
        on::<MouseEvent>(&list, "click", move |e| {
            let Some((id, what)) = app.row_at(&e) else { return };
            match what.as_str() {
                "open" => {
                    let mut o = app.opened.borrow_mut();
                    if !o.remove(&id) {
                        o.insert(id);
                    }
                    drop(o);
                    app.show_layers();
                }
                "eye" => app.hide(id),
                "lock" => app.lock(id),
                "rename" => {}
                _ => {
                    app.stop_typing();
                    app.select_from_list(id);
                }
            }
        });
        let app = self.rc();
        on::<MouseEvent>(&list, "dblclick", move |e| {
            if app.row_at(&e).is_some_and(|(_, what)| what == "row") {
                app.rename();
            }
        });
        // Drag a row up or down to change the order.
        let app = self.rc();
        on::<PointerEvent>(&list, "pointerdown", move |e| {
            if let Some((id, what)) = app.row_at(&e) {
                if e.button() == 0 && what == "row" {
                    app.row_drag.set(Some((id, e.client_y() as f64, None)));
                }
            }
        });
        let app = self.rc();
        on::<PointerEvent>(&list, "pointermove", move |e| {
            let Some((id, from, _)) = app.row_drag.get() else { return };
            let y = e.client_y() as f64;
            if (y - from).abs() < 5.0 && app.el("row-line").has_attribute("hidden") {
                return;
            }
            let _ = app.el("layer-list").set_pointer_capture(e.pointer_id());
            let spot = app.row_spot(id, y);
            app.row_drag.set(Some((id, from, spot.map(|s| s.0))));
            app.show("row-line", spot.is_some());
            if let Some((_, top)) = spot {
                let _ = app.el("row-line").style().set_property("top", &format!("{top}px"));
            }
        });
        for name in ["pointerup", "pointercancel"] {
            let app = self.rc();
            on::<PointerEvent>(&list, name, move |_| {
                app.show("row-line", false);
                if let Some((id, _, Some(before))) = app.row_drag.take() {
                    if name == "pointerup" {
                        app.place_before(id, (before != 0).then_some(before));
                    }
                }
            });
        }
        self.click("layer-up", |a| a.step_order(false));
        self.click("layer-down", |a| a.step_order(true));
        self.click("layer-rename", |a| a.rename());
        self.click("layer-copy", |a| a.duplicate());
        self.click("layer-hide", |a| {
            if let Some(p) = a.pick.get() {
                a.hide(p.id);
            }
        });
        self.click("layer-lock", |a| {
            if let Some(p) = a.pick.get() {
                a.lock(p.id);
            }
        });
        self.click("layer-delete", |a| a.delete());
    }

    fn row_at(&self, e: &MouseEvent) -> Option<(u32, String)> {
        let t: Element = e.target()?.dyn_into().ok()?;
        let row = t.closest(".layer").ok()??;
        let what = t.closest("[data-do]").ok().flatten().and_then(|b| b.get_attribute("data-do")).unwrap_or("row".into());
        Some((row.get_attribute("data-id")?.parse().ok()?, what))
    }

    fn select_from_list(&self, id: u32) {
        let screen = self.active.get();
        self.select(Some(Pick { screen, id }));
        self.reveal();
    }

    /// Move the canvas if the selected item is out of sight.
    pub fn reveal(&self) {
        let (Some(p), Some(el)) = (self.pick.get(), self.picked()) else { return };
        let r = item::rect(&el);
        if item::is_body(&el) || (r.w == 0.0 && r.h == 0.0) {
            return;
        }
        let mut v = self.view.get();
        let (x, y) = self.on_canvas(p.screen, r.x, r.y);
        let (w, h) = self.stage_size();
        let (rw, rh) = (r.w * v.zoom, r.h * v.zoom);
        if x + rw < 40.0 || x > w - 40.0 {
            v.x += w / 2.0 - (x + rw / 2.0);
        }
        if y < 0.0 || y + rh.min(h - 160.0) > h - 80.0 {
            v.y += if rh > h - 200.0 { 90.0 - y } else { h / 2.0 - (y + rh / 2.0) };
        }
        if v != self.view.get() {
            self.move_to(v);
        }
    }

    /// The items inside a group that are worth showing. Groups without a size of their own are skipped.
    fn inside(&self, el: &Element) -> Vec<Element> {
        if matches!(el.local_name().as_str(), "svg" | "picture" | "select") || (!item::is_body(el) && item::is_text(el)) {
            return vec![];
        }
        let screen = self.active.get();
        let mut out = vec![];
        for c in item::children(el) {
            let Some(id) = item::id(&c) else { continue };
            if item::is_item(&c) || self.changes.borrow().hidden(screen, id) {
                out.push(c);
            } else if item::css(&c, "display") != "none" {
                out.extend(self.inside(&c));
            }
        }
        out
    }

    /// Show the name of an item: its kind, then its first words in their own direction.
    pub fn put_name(&self, place: &Element, id: u32, el: &Element) {
        place.set_text_content(None);
        let (kind, hint) = self.name_of(id, el);
        for (part, class) in [(kind, "kind"), (hint, "hint")] {
            if part.is_empty() {
                continue;
            }
            let s = self.doc.create_element("span").unwrap();
            s.set_class_name(class);
            let _ = s.set_attribute("dir", "auto");
            s.set_text_content(Some(&part));
            let _ = place.append_child(&s);
        }
    }

    fn name_of(&self, id: u32, el: &Element) -> (String, String) {
        if let Some(n) = self.changes.borrow().names.get(&id) {
            return (String::new(), n.clone());
        }
        if item::is_body(el) {
            return ("Whole page".into(), String::new());
        }
        let hint = item::words(el, 40);
        let hint = if hint.is_empty() { el.get_attribute("alt").unwrap_or_default() } else { hint };
        (item::name(el).into(), hint)
    }

    pub fn show_layers(&self) {
        let list = self.el("layer-list");
        let old = std::mem::take(&mut *self.rows.borrow_mut());
        drop(old);
        let Some(body) = self.page_doc(self.active.get()).and_then(|d| d.body()) else {
            let line = self.el("row-line");
            list.set_text_content(None);
            let _ = list.append_child(&line);
            return;
        };
        // Open the groups around the selected item.
        if let Some(el) = self.picked() {
            let mut up = el.parent_element();
            while let Some(p) = up {
                if let Some(i) = item::id(&p) {
                    self.opened.borrow_mut().insert(i);
                }
                up = p.parent_element();
            }
        }
        let box_ = self.doc.create_document_fragment();
        let line = self.el("row-line");
        self.add_row(&box_, &body, 0);
        list.set_text_content(None);
        let _ = list.append_child(&box_);
        let _ = list.append_child(&line);
        self.el("layers-screen").set_text_content(Some(["Computer", "Phone"][self.active.get()]));
        if let Ok(Some(row)) = list.query_selector("[aria-selected=true]") {
            let (a, b) = (row.get_bounding_client_rect(), list.get_bounding_client_rect());
            if a.top() < b.top() || a.bottom() > b.bottom() {
                list.set_scroll_top(list.scroll_top() + (a.top() - b.top() - b.height() / 2.0) as i32);
            }
        }
        self.show_layer_buttons();
    }

    fn add_row(&self, box_: &DocumentFragment, el: &Element, depth: usize) {
        let Some(id) = item::id(el) else { return };
        let screen = self.active.get();
        let page = depth == 0;
        let open = page || self.opened.borrow().contains(&id);
        let kids = self.inside(el);
        let (hidden, locked) = {
            let c = self.changes.borrow();
            (c.hidden(screen, id), c.locked.contains(&id))
        };
        self.rows.borrow_mut().push(Row { id, depth });
        let row = self.doc.create_element("div").unwrap();
        row.set_class_name(if hidden { "layer off" } else { "layer" });
        let picked = self.pick.get().is_some_and(|p| p.id == id);
        for (n, v) in [("data-id", id.to_string()), ("role", "treeitem".into()), ("aria-level", (depth + 1).to_string()), ("aria-selected", picked.to_string()), ("style", format!("--depth:{}", depth.min(12)))] {
            let _ = row.set_attribute(n, &v);
        }
        let button = |what: &str, label: &str, inner: &str, on: bool| {
            let b = self.doc.create_element("button").unwrap();
            let _ = b.set_attribute("data-do", what);
            let _ = b.set_attribute("aria-label", label);
            let _ = b.set_attribute("title", label);
            if on {
                b.set_class_name("on");
            }
            b.set_inner_html(inner);
            let _ = row.append_child(&b);
        };
        if !page && !kids.is_empty() {
            let _ = row.set_attribute("aria-expanded", &open.to_string());
            button("open", if open { "Close this group" } else { "Show what is inside" }, r#"<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M7.5 5l5 5-5 5"/></svg>"#, open);
        }
        let name = self.doc.create_element("span").unwrap();
        name.set_class_name("name");
        self.put_name(&name, id, el);
        let _ = row.append_child(&name);
        if !page {
            button("eye", if hidden { "Show" } else { "Hide" }, if hidden { HIDDEN } else { SHOWN }, hidden);
            button("lock", if locked { "Unlock" } else { "Lock" }, if locked { LOCKED } else { OPEN }, locked);
        }
        let _ = box_.append_child(&row);
        if open {
            kids.iter().for_each(|k| self.add_row(box_, k, depth + 1));
        }
    }

    fn show_layer_buttons(&self) {
        let pick = self.pick.get();
        let page = self.picked().is_some_and(|e| item::is_body(&e));
        let c = self.changes.borrow();
        let hidden = pick.is_some_and(|p| c.hidden(p.screen, p.id));
        let locked = pick.is_some_and(|p| c.locked.contains(&p.id));
        self.el("layer-hide").set_text_content(Some(if hidden { "Show" } else { "Hide" }));
        self.el("layer-lock").set_text_content(Some(if locked { "Unlock" } else { "Lock" }));
        let (up, down) = pick.map_or((false, false), |p| (self.neighbour(p.id, false).is_some(), self.neighbour(p.id, true).is_some()));
        let some = pick.is_some() && !page;
        for (id, on) in [
            ("layer-up", some && !locked && up),
            ("layer-down", some && !locked && down),
            ("layer-rename", some),
            ("layer-clip", some),
            ("layer-copy", some && !locked),
            ("layer-hide", some),
            ("layer-lock", some),
            ("layer-delete", some && !locked),
        ] {
            self.el(id).unchecked_into::<HtmlButtonElement>().set_disabled(!on);
        }
    }

    // ---- order ----------------------------------------------------------------------------

    fn on_active(&self, id: u32) -> Option<Element> {
        self.element(Pick { screen: self.active.get(), id })
    }

    /// The items around this one, in the same group, that can be seen in the list.
    fn siblings(&self, id: u32) -> Option<(Element, Vec<u32>)> {
        let parent = self.on_active(id)?.parent_element()?;
        let rows = self.rows.borrow();
        let ids = item::ids(&parent).into_iter().filter(|i| rows.iter().any(|r| r.id == *i)).collect();
        Some((parent, ids))
    }

    fn neighbour(&self, id: u32, down: bool) -> Option<u32> {
        let (_, ids) = self.siblings(id)?;
        let i = ids.iter().position(|x| *x == id)?;
        if down { ids.get(i + 1).copied() } else { ids.get(i.checked_sub(1)?).copied() }
    }

    fn step_order(&self, down: bool) {
        let Some(p) = self.pick.get() else { return };
        let Some(next) = self.neighbour(p.id, down) else { return };
        if down {
            // Below the next one means: before the one after it.
            self.place_before(p.id, self.neighbour(next, true));
        } else {
            self.place_before(p.id, Some(next));
        }
    }

    /// Where a dragged row would land: before which item (0 = at the end), and where to draw the line.
    fn row_spot(&self, id: u32, y: f64) -> Option<(u32, f64)> {
        if self.changes.borrow().locked.contains(&id) {
            return None;
        }
        let (_, ids) = self.siblings(id)?;
        let list = self.el("layer-list");
        let base = list.get_bounding_client_rect().top() - list.scroll_top() as f64;
        let rows = self.rows.borrow();
        let (mut best, mut at) = (None, f64::MAX);
        let mut check = |before: u32, edge: f64| {
            if (edge - y).abs() < at {
                at = (edge - y).abs();
                best = Some((before, edge - base));
            }
        };
        let rect = |id: u32| list.query_selector(&format!("[data-id=\"{id}\"]")).ok()?.map(|r| r.get_bounding_client_rect());
        for i in &ids {
            check(*i, rect(*i)?.top());
        }
        // The end is below everything inside the last one.
        let last = rows.iter().position(|r| Some(&r.id) == ids.last())?;
        let end = rows[last + 1..].iter().take_while(|r| r.depth > rows[last].depth).last().unwrap_or(&rows[last]);
        check(0, rect(end.id)?.bottom());
        best
    }

    fn place_before(&self, id: u32, before: Option<u32>) {
        let Some((parent, seen)) = self.siblings(id) else { return };
        let Some(group) = item::id(&parent) else { return };
        if before == Some(id) {
            return;
        }
        let now = item::ids(&parent);
        let mut new: Vec<u32> = now.iter().copied().filter(|i| *i != id).collect();
        let at = match before {
            Some(b) => new.iter().position(|i| *i == b),
            // After the last item that can be seen, but before scripts and other invisible parts.
            None => seen.iter().rfind(|i| **i != id).and_then(|l| new.iter().position(|i| i == l)).map(|i| i + 1),
        };
        new.insert(at.unwrap_or(new.len()), id);
        self.edit(|c| c.set_place(group, now, new));
        self.done("");
    }

    // ---- name, hide, lock, delete ------------------------------------------------------------

    fn rename(&self) {
        let Some(p) = self.pick.get() else { return };
        let Ok(Some(name)) = self.el("layer-list").query_selector(&format!("[data-id=\"{}\"] .name", p.id)) else { return };
        if name.query_selector("input").ok().flatten().is_some() {
            return;
        }
        let input: HtmlInputElement = self.doc.create_element("input").unwrap().unchecked_into();
        let parts = item::children(&name);
        input.set_value(&parts.last().and_then(|e| e.text_content()).unwrap_or_default());
        let _ = input.set_attribute("aria-label", "Name");
        let _ = input.set_attribute("data-do", "rename");
        let _ = input.set_attribute("dir", "auto");
        let old = input.value();
        name.set_text_content(None);
        let _ = name.append_child(&input);
        let _ = input.focus();
        input.select();
        let (app, field) = (self.rc(), input.clone());
        on::<Event>(&input, "blur", move |_| {
            let new = field.value().trim().to_string();
            if new != old && field.get_attribute("data-stop").is_none() {
                app.edit(|c| {
                    if new.is_empty() {
                        c.names.remove(&p.id);
                    } else {
                        c.names.insert(p.id, new.clone());
                    }
                });
                app.done("");
            } else {
                app.show_layers();
            }
        });
        let field = input.clone();
        on::<KeyboardEvent>(&input, "keydown", move |e| {
            e.stop_propagation();
            if e.key() == "Escape" {
                let _ = field.set_attribute("data-stop", "");
            }
            if (e.key() == "Enter" || e.key() == "Escape") && !e.is_composing() {
                let _ = field.blur();
            }
        });
    }

    pub fn hide(&self, id: u32) {
        self.stop_typing();
        let screen = self.active.get();
        let hidden = self.changes.borrow().hidden(screen, id);
        let screens = if self.both.get() { (0..self.frames.borrow().len()).collect() } else { vec![screen] };
        for screen in screens {
            let p = Pick { screen, id };
            if !hidden {
                self.set_style(p, "display", "none");
                continue;
            }
            let old = self.changes.borrow().styles.get(&(screen, id, "display".into())).map(|c| c.old.clone());
            let Some(old) = old else { continue };
            self.unset(p, "display");
            // A resized word inside a line needs this to keep its size.
            let sized = ["width", "height"].iter().any(|n| self.changes.borrow().styles.contains_key(&(screen, id, n.to_string())));
            if old == "inline" && sized {
                self.set_style(p, "display", "inline-block");
            }
        }
        self.done("");
    }

    pub fn lock(&self, id: u32) {
        self.stop_typing();
        self.edit(|c| {
            if !c.locked.remove(&id) {
                c.locked.insert(id);
            }
        });
        self.done("");
    }

    pub fn delete(&self) {
        self.stop_typing();
        let (Some(p), Some(el)) = (self.pick.get(), self.picked()) else { return };
        if item::is_body(&el) || self.changes.borrow().locked.contains(&p.id) {
            return;
        }
        let Some(parent) = el.parent_element() else { return };
        let Some(group) = item::id(&parent) else { return };
        let now = item::ids(&parent);
        let new = now.iter().copied().filter(|i| *i != p.id).collect();
        self.edit(|c| {
            c.set_place(group, now, new);
            if c.added.contains_key(&p.id) {
                c.forget(&item::all_ids(&el));
            }
        });
        self.pick.set(None);
        self.done("");
    }
}
