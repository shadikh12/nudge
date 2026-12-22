//! Working on the page by hand: select, move, resize, edit text.

use crate::changes::{px, shift, StyleChange, TextChange};
use crate::item;
use crate::snap::{self, Guide, Rect};
use crate::ui::{on, App};
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::*;

#[derive(Clone, Copy, PartialEq)]
pub struct Pick {
    pub screen: usize,
    pub id: u32,
}

/// What the mouse is doing right now.
#[derive(Default)]
pub enum Act {
    #[default]
    Nothing,
    Pan { x: f64, y: f64 },
    /// Pressed to put a new item here.
    Place { x: f64, y: f64 },
    /// Pressed, but not moved far enough to be sure it is a drag.
    Press { x: f64, y: f64, on_pick: bool, straight: bool },
    Move(Drag),
    Resize(Drag, Handle),
}

pub struct Drag {
    x: f64,
    y: f64,
    rect: Rect,
    before: Vec<(String, StyleChange)>,
    others: Vec<Rect>,
}

/// Which edges a handle pulls (-1, 0 or 1), and how the page reacts when the item grows.
#[derive(Clone, Copy)]
pub struct Handle {
    sx: f64,
    sy: f64,
    grow_x: f64,
    grow_y: f64,
}

pub struct Typing {
    pick: Pick,
    before_html: String,
    before_tidy: String,
    white_space: (String, String),
}

const REACH: f64 = 6.0;

impl App {
    pub fn picked(&self) -> Option<Element> {
        self.element(self.pick.get()?)
    }

    pub fn element(&self, p: Pick) -> Option<Element> {
        item::find(&self.page_doc(p.screen)?, p.id)
    }

    /// Screen and position inside its page, for a point on the canvas.
    pub fn locate(&self, px: f64, py: f64) -> Option<(usize, f64, f64)> {
        let v = self.view.get();
        let (x, y) = ((px - v.x) / v.zoom, (py - v.y) / v.zoom);
        let frames = self.frames.borrow();
        let i = frames.iter().position(|f| f.holds(x, y))?;
        Some((i, x - frames[i].x.get(), y - frames[i].y.get()))
    }

    pub fn select(&self, pick: Option<Pick>) {
        self.pick.set(pick);
        self.hover.set(None);
        if let Some(p) = pick {
            self.active.set(p.screen);
        }
        self.refresh();
        self.draw();
    }

    /// The items under a point. Locked items, and everything in them, are left out.
    fn path(&self, doc: &Document, x: f64, y: f64) -> Vec<Element> {
        let mut path = item::path(doc, x, y);
        let locked = &self.changes.borrow().locked;
        if let Some(i) = path.iter().position(|e| item::id(e).is_some_and(|i| locked.contains(&i))) {
            path.truncate(i);
        }
        path
    }

    /// Can't be moved, resized or typed in.
    pub fn still(&self, p: Pick) -> bool {
        self.changes.borrow().locked.contains(&p.id) || self.element(p).is_none_or(|e| item::is_body(&e) || item::css(&e, "display") == "none")
    }

    fn select_el(&self, screen: usize, el: Option<Element>) {
        self.select(el.and_then(|e| Some(Pick { screen, id: item::id(&e)? })));
    }

    fn click_at(&self, px: f64, py: f64, straight: bool) {
        let Some((screen, x, y)) = self.locate(px, py) else { return self.select(None) };
        let Some(doc) = self.page_doc(screen) else { return };
        let path = self.path(&doc, x, y);
        let current = self.pick.get().filter(|p| p.screen == screen).and_then(|p| self.element(p));
        self.select_el(screen, if straight { path.last().cloned() } else { item::click(&path, current.as_ref()) });
    }

    pub fn double_click_at(self: &Rc<Self>, px: f64, py: f64) {
        let (Some((screen, x, y)), Some(current)) = (self.locate(px, py), self.picked()) else { return };
        if item::is_text(&current) {
            return self.start_typing(Some((x, y)));
        }
        let Some(doc) = self.page_doc(screen) else { return };
        if let Some(el) = item::deeper(&self.path(&doc, x, y), &current) {
            self.select_el(screen, Some(el));
        }
    }

    pub fn go_out(&self) {
        if let (Some(p), Some(el)) = (self.pick.get(), self.picked()) {
            if let Some(up) = item::parent(&el) {
                self.select_el(p.screen, Some(up));
            }
        }
    }

    pub fn go_inside(&self) {
        if let (Some(p), Some(el)) = (self.pick.get(), self.picked()) {
            if let Some(part) = item::first_inside(&el) {
                self.select_el(p.screen, Some(part));
            }
        }
    }

    // ---- changing how an item looks -------------------------------------------------------

    /// Change one property on one screen, and remember the old value.
    pub fn set_style(&self, p: Pick, name: &str, value: &str) {
        let Some(el) = self.element(p) else { return };
        let own = item::html(&el).style();
        let key = (p.screen, p.id, name.to_string());
        let mut changes = self.changes.borrow_mut();
        let old = changes.styles.entry(key.clone()).or_insert_with(|| StyleChange {
            old: item::css(&el, name),
            new: String::new(),
            inline: (own.get_property_value(name).unwrap_or_default(), own.get_property_priority(name)),
        });
        if old.old == value {
            let inline = old.inline.clone();
            changes.styles.remove(&key);
            put_inline(&el, name, &inline);
        } else {
            old.new = value.to_string();
            let _ = own.set_property_with_priority(name, value, "important");
            // The browser may write the value in another way. If the result is the old look, nothing changed.
            // Sizes and places are different: several of them work together, and one alone may not show yet.
            let alone = ["color", "background", "border", "font", "opacity", "box-shadow", "padding", "margin", "backdrop"].iter().any(|p| name.starts_with(p));
            if alone && item::css(&el, name) == old.old {
                let inline = old.inline.clone();
                changes.styles.remove(&key);
                put_inline(&el, name, &inline);
            }
        }
    }

    /// Put one property back to the original.
    pub fn unset(&self, p: Pick, name: &str) {
        let gone = self.changes.borrow_mut().styles.remove(&(p.screen, p.id, name.to_string()));
        if let (Some(c), Some(el)) = (gone, self.element(p)) {
            put_inline(&el, name, &c.inline);
        }
    }

    /// Go back to an earlier state of one item.
    fn restore(&self, p: Pick, before: &[(String, StyleChange)]) {
        let Some(el) = self.element(p) else { return };
        let mut changes = self.changes.borrow_mut();
        for (name, c) in changes.of(p.screen, p.id) {
            changes.styles.remove(&(p.screen, p.id, name.clone()));
            put_inline(&el, &name, &c.inline);
        }
        for (name, c) in before {
            let _ = item::html(&el).style().set_property_with_priority(name, &c.new, "important");
            changes.styles.insert((p.screen, p.id, name.clone()), c.clone());
        }
    }

    pub fn move_by(&self, p: Pick, dx: f64, dy: f64) {
        let Some(el) = self.element(p) else { return };
        // Words inside a line can't be shifted with "translate"; they need "left" and "top".
        let drawn = matches!(el.local_name().as_str(), "img" | "svg" | "video" | "iframe" | "canvas" | "input");
        if item::css(&el, "display") == "inline" && !drawn {
            if item::css(&el, "position") == "static" {
                self.set_style(p, "position", "relative");
            }
            for (name, d) in [("left", dx), ("top", dy)] {
                let now: f64 = item::css(&el, name).trim_end_matches("px").parse().unwrap_or(0.0);
                if d != 0.0 {
                    self.set_style(p, name, &px(now + d));
                }
            }
        } else {
            self.set_style(p, "translate", &shift(&item::css(&el, "translate"), dx, dy));
        }
    }

    /// Give an item this size on screen. Some pages hold sizes back with other rules, so those are
    /// loosened, but only when needed.
    pub fn set_size(&self, p: Pick, w: Option<f64>, h: Option<f64>) {
        let Some(el) = self.element(p) else { return };
        if item::css(&el, "display") == "inline" && !matches!(el.local_name().as_str(), "img" | "svg" | "video" | "iframe" | "canvas" | "input") {
            self.set_style(p, "display", "inline-block");
        }
        let num = |n: &str| item::css(&el, n).trim_end_matches("px").parse::<f64>().unwrap_or(0.0);
        let whole = item::css(&el, "box-sizing") == "border-box";
        for (name, want, sides, wide) in [("width", w, ["left", "right"], true), ("height", h, ["top", "bottom"], false)] {
            let Some(want) = want else { continue };
            let extra: f64 =
                if whole { 0.0 } else { sides.iter().map(|s| num(&format!("padding-{s}")) + num(&format!("border-{s}-width"))).sum() };
            self.set_style(p, name, &px((want - extra).max(0.0)));
            let off = || {
                let r = item::rect(&el);
                (if wide { r.w } else { r.h }) - want
            };
            if off() < -0.6 && item::css(&el, &format!("max-{name}")) != "none" {
                self.set_style(p, &format!("max-{name}"), "none");
            }
            if off() > 0.6 && !matches!(item::css(&el, &format!("min-{name}")).as_str(), "0px" | "auto") {
                self.set_style(p, &format!("min-{name}"), "0px");
            }
            if off().abs() > 0.6 && el.parent_element().is_some_and(|e| item::css(&e, "display").ends_with("flex")) {
                self.set_style(p, "flex-grow", "0");
                self.set_style(p, "flex-shrink", "0");
                self.set_style(p, "flex-basis", "auto");
                if off() > 0.6 {
                    self.set_style(p, &format!("min-{name}"), "0px");
                }
            }
        }
    }

    // ---- mouse ----------------------------------------------------------------------------

    pub fn press(self: &Rc<Self>, e: &PointerEvent) {
        let (x, y) = self.point(e);
        if self.typing.borrow().is_some() {
            self.stop_typing();
        }
        let target: Option<Element> = e.target().and_then(|t| t.dyn_into().ok());
        let handle = target.and_then(|t| t.get_attribute("data-pull"));
        let act = if e.button() == 1 || self.space.get() {
            Act::Pan { x, y }
        } else if self.tool.borrow().is_some() {
            Act::Place { x, y }
        } else if let Some(h) = handle {
            match self.start_drag(x, y) {
                Some(d) => {
                    let handle = self.learn_growth(&d, &h);
                    Act::Resize(d, handle)
                }
                None => Act::Nothing,
            }
        } else {
            Act::Press { x, y, on_pick: self.over_pick(x, y), straight: e.ctrl_key() || e.meta_key() }
        };
        self.act.replace(act);
        self.draw();
    }

    fn over_pick(&self, px: f64, py: f64) -> bool {
        let (Some(p), Some(el), Some((screen, x, y))) = (self.pick.get(), self.picked(), self.locate(px, py)) else { return false };
        let r = item::rect(&el);
        !self.still(p) && p.screen == screen && x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
    }

    fn start_drag(&self, x: f64, y: f64) -> Option<Drag> {
        let (p, el) = (self.pick.get()?, self.picked()?);
        if self.still(p) {
            return None;
        }
        // Line up with neighbours, with the groups around the item, and with parts of its neighbours.
        let mut others = vec![];
        let mut here = el.clone();
        while let Some(up) = here.parent_element() {
            for near in item::children(&up).iter().filter(|c| **c != here && item::is_item(c)) {
                others.push(item::rect(near));
                if here == el {
                    others.extend(item::children(near).iter().filter(|c| item::is_item(c)).map(item::rect));
                }
            }
            if item::is_body(&up) {
                break;
            }
            others.push(item::rect(&up));
            here = up;
        }
        let f = &self.frames.borrow()[p.screen];
        others.push(Rect { x: 0.0, y: 0.0, w: f.vp.w, h: f.height.get() });
        others.truncate(600);
        Some(Drag { x, y, rect: item::rect(&el), before: self.changes.borrow().of(p.screen, p.id), others })
    }

    /// Try a slightly bigger size for an instant to see which way the item grows: a right-to-left
    /// item grows to the left, a centred one to both sides. The handle can then follow the mouse.
    fn learn_growth(&self, d: &Drag, name: &str) -> Handle {
        let side = |a: char, b: char| if name.contains(a) { -1.0 } else if name.contains(b) { 1.0 } else { 0.0 };
        let mut h = Handle { sx: side('w', 'e'), sy: side('n', 's'), grow_x: 1.0, grow_y: 1.0 };
        let (Some(p), Some(el)) = (self.pick.get(), self.picked()) else { return h };
        let r = d.rect;
        let share = |s: f64, at: (f64, f64), was: (f64, f64)| {
            let total = at.1 - was.1;
            if s == 0.0 || total < 1.0 {
                return 1.0;
            }
            let toward = if s > 0.0 { (at.0 + at.1) - (was.0 + was.1) } else { was.0 - at.0 };
            (toward / total).clamp(0.0, 1.0)
        };
        self.set_size(p, (h.sx != 0.0).then_some(r.w + 10.0), None);
        let n = item::rect(&el);
        h.grow_x = share(h.sx, (n.x, n.w), (r.x, r.w));
        self.restore(p, &d.before);
        self.set_size(p, None, (h.sy != 0.0).then_some(r.h + 10.0));
        let n = item::rect(&el);
        h.grow_y = share(h.sy, (n.y, n.h), (r.y, r.h));
        self.restore(p, &d.before);
        h
    }

    pub fn drag_to(&self, e: &PointerEvent) {
        let (x, y) = self.point(e);
        let zoom = self.view.get().zoom;
        let mut act = self.act.take();
        if let Act::Press { x: ox, y: oy, on_pick, .. } = act {
            if (x - ox).hypot(y - oy) >= 4.0 {
                act = match on_pick.then(|| self.start_drag(ox, oy)).flatten() {
                    Some(d) => Act::Move(d),
                    None => Act::Pan { x: ox, y: oy },
                };
            }
        }
        let mut lines = vec![];
        match &mut act {
            Act::Nothing if self.tool.borrow().is_some() => self.show_spot(x, y),
            Act::Nothing => self.hover_at(x, y),
            Act::Press { .. } | Act::Place { .. } => {}
            Act::Pan { x: ox, y: oy } => {
                let mut v = self.view.get();
                v.x += x - *ox;
                v.y += y - *oy;
                (*ox, *oy) = (x, y);
                self.act.replace(act);
                return self.move_to(v);
            }
            Act::Move(d) => {
                let Some(p) = self.pick.get() else { return };
                let (mut dx, mut dy) = (((x - d.x) / zoom).round(), ((y - d.y) / zoom).round());
                if e.shift_key() {
                    // Shift keeps the move perfectly straight.
                    if dx.abs() > dy.abs() { dy = 0.0 } else { dx = 0.0 }
                }
                if !e.alt_key() {
                    let at = Rect { x: d.rect.x + dx, y: d.rect.y + dy, ..d.rect };
                    let (sx, sy, g) = snap::moving(at, &d.others, REACH / zoom);
                    let free = |v: f64, other: f64| !e.shift_key() || v != 0.0 || other == 0.0;
                    if free(dx, dy) {
                        dx += sx.unwrap_or(0.0);
                    }
                    if free(dy, dx) {
                        dy += sy.unwrap_or(0.0);
                    }
                    lines = g;
                }
                self.restore(p, &d.before);
                self.move_by(p, dx, dy);
            }
            Act::Resize(d, h) => {
                let Some(p) = self.pick.get() else { return };
                lines = self.resize(p, d, *h, (x - d.x) / zoom, (y - d.y) / zoom, REACH / zoom, e);
            }
        }
        self.act.replace(act);
        self.guides.replace(lines);
        self.draw();
    }

    #[allow(clippy::too_many_arguments)]
    fn resize(&self, p: Pick, d: &Drag, h: Handle, dx: f64, dy: f64, reach: f64, e: &PointerEvent) -> Vec<Guide> {
        let r = d.rect;
        let mut lines = vec![];
        // How far the dragged edge should travel, in one direction.
        let mut pull = |s: f64, d_mouse: f64, start: f64, size: f64, upright: bool| -> f64 {
            if s == 0.0 {
                return 0.0;
            }
            let at = if s > 0.0 { start + size } else { start };
            let to = d_mouse.round();
            let (extra, g) = if e.alt_key() { (None, vec![]) } else { snap::edge(r, at + to, upright, &d.others, reach) };
            lines.extend(g);
            s * (to + extra.unwrap_or(0.0))
        };
        let grown_x = pull(h.sx, dx, r.x, r.w, true);
        let grown_y = pull(h.sy, dy, r.y, r.h, false);
        // Centred items grow on both sides, so they need double the size for the edge to follow.
        let need = |g: f64, share: f64| if share > 0.25 { g / share } else { g };
        let mut w = (r.w + need(grown_x, h.grow_x)).max(4.0);
        let mut hh = (r.h + need(grown_y, h.grow_y)).max(4.0);
        let picture = self.picked().is_some_and(|el| matches!(el.local_name().as_str(), "img" | "svg" | "video" | "picture"));
        let corner = h.sx != 0.0 && h.sy != 0.0;
        if corner && picture != e.shift_key() {
            let k = if (w / r.w - 1.0).abs() > (hh / r.h - 1.0).abs() { w / r.w } else { hh / r.h };
            (w, hh) = (r.w * k, r.h * k);
            lines.clear();
        }
        self.restore(p, &d.before);
        let sizes = |w: f64, hh: f64| self.set_size(p, (h.sx != 0.0).then_some(w), (h.sy != 0.0).then_some(hh));
        sizes(w, hh);
        let Some(el) = self.picked() else { return lines };
        // Where the dragged edges should be, and how far off they are now.
        let goal_x = if h.sx > 0.0 { r.x + (r.w + grown_x).max(4.0) } else { r.x + r.w - (r.w + grown_x).max(4.0) };
        let goal_y = if h.sy > 0.0 { r.y + (r.h + grown_y).max(4.0) } else { r.y + r.h - (r.h + grown_y).max(4.0) };
        let off = || {
            let n = item::rect(&el);
            let x = if h.sx > 0.0 { goal_x - n.x - n.w } else { n.x - goal_x };
            let y = if h.sy > 0.0 { goal_y - n.y - n.h } else { n.y - goal_y };
            (if h.sx == 0.0 { 0.0 } else { x }, if h.sy == 0.0 { 0.0 } else { y })
        };
        if corner && picture != e.shift_key() {
            return lines; // The shape is kept, so the size is already decided.
        }
        // The rest of the page can shift as an item grows, so look where the edge landed and correct.
        let (mut share_x, mut share_y) = (h.grow_x, h.grow_y);
        for _ in 0..5 {
            let (x, y) = off();
            let (fix_x, fix_y) = (x.abs() > 0.4 && share_x > 0.25, y.abs() > 0.4 && share_y > 0.25);
            if !fix_x && !fix_y {
                break;
            }
            let (add_x, add_y) = (if fix_x { x / share_x } else { 0.0 }, if fix_y { y / share_y } else { 0.0 });
            (w, hh) = ((w + add_x).max(4.0), (hh + add_y).max(4.0));
            sizes(w, hh);
            let (nx, ny) = off();
            if fix_x {
                share_x = ((x - nx) / add_x).clamp(0.0, 1.0);
            }
            if fix_y {
                share_y = ((y - ny) / add_y).clamp(0.0, 1.0);
            }
        }
        // If the page holds the dragged edge in place, shift the item so the edge follows the mouse.
        let (x, y) = off();
        let n = item::rect(&el);
        let mx = if x.abs() > 0.4 && (n.w - w).abs() < 1.0 { h.sx * x } else { 0.0 };
        let my = if y.abs() > 0.4 && (n.h - hh).abs() < 1.0 { h.sy * y } else { 0.0 };
        if mx != 0.0 || my != 0.0 {
            self.move_by(p, mx, my);
        }
        lines
    }

    pub fn release(&self, e: &PointerEvent) {
        self.guides.borrow_mut().clear();
        match self.act.take() {
            Act::Press { x, y, straight, .. } if e.button() == 0 => self.click_at(x, y, straight),
            Act::Place { x, y } => return self.use_tool(x, y),
            Act::Move(d) | Act::Resize(d, _) => {
                if let Some(p) = self.pick.get().filter(|_| self.both.get()) {
                    // "Both screens" is on: give the other screen the same values.
                    let mine = self.changes.borrow().of(p.screen, p.id);
                    for (name, c) in mine.iter().filter(|m| !d.before.contains(m)) {
                        self.scope().into_iter().filter(|o| o.screen != p.screen).for_each(|o| self.set_style(o, name, &c.new));
                    }
                }
                return self.done("");
            }
            _ => {}
        }
        self.draw();
    }

    /// Stop a move or resize and put the item back.
    pub fn cancel_drag(&self) -> bool {
        self.guides.borrow_mut().clear();
        match (self.act.take(), self.pick.get()) {
            (Act::Move(d) | Act::Resize(d, _), Some(p)) => {
                self.restore(p, &d.before);
                self.draw();
                true
            }
            _ => false,
        }
    }

    fn hover_at(&self, px: f64, py: f64) {
        let found = self.locate(px, py).filter(|_| self.typing.borrow().is_none()).and_then(|(screen, x, y)| {
            let path = self.path(&self.page_doc(screen)?, x, y);
            let current = self.pick.get().filter(|p| p.screen == screen).and_then(|p| self.element(p));
            Some(Pick { screen, id: item::id(&item::click(&path, current.as_ref())?)? })
        });
        self.hover.set(found.filter(|p| Some(*p) != self.pick.get()));
        let _ = self.stage.class_list().toggle_with_force("on-pick", self.over_pick(px, py));
    }

    /// After a change, frames may need to become taller or shorter.
    pub fn refit(&self) {
        for i in 0..self.frames.borrow().len() {
            self.measure(i);
        }
        self.lay_out();
    }

    // ---- keyboard -------------------------------------------------------------------------

    /// Returns true when the key was used.
    pub fn key(self: &Rc<Self>, e: &KeyboardEvent) -> bool {
        let Some(p) = self.pick.get() else { return false };
        let step = if e.shift_key() { 10.0 } else { 1.0 };
        let (dx, dy) = match e.key().as_str() {
            "ArrowLeft" => (-step, 0.0),
            "ArrowRight" => (step, 0.0),
            "ArrowUp" => (0.0, -step),
            "ArrowDown" => (0.0, step),
            "Escape" => {
                if !self.cancel_drag() {
                    self.select(None);
                }
                return true;
            }
            "Delete" | "Backspace" => {
                self.delete();
                return true;
            }
            "Enter" => {
                if self.picked().is_some_and(|el| item::is_text(&el)) { self.start_typing(None) } else { self.go_inside() }
                return true;
            }
            _ => return false,
        };
        if !self.still(p) {
            self.scope().into_iter().for_each(|p| self.move_by(p, dx, dy));
            self.done("move");
        }
        true
    }

    // ---- text -----------------------------------------------------------------------------

    pub fn start_typing(self: &Rc<Self>, at: Option<(f64, f64)>) {
        self.stop_typing();
        let (Some(p), Some(el)) = (self.pick.get(), self.picked()) else { return };
        if !item::is_text(&el) || self.still(p) {
            return;
        }
        let own = item::html(&el).style();
        let before_html = self.plain_html(p.screen, &el);
        // Show line ends while typing; on the page they become real line breaks.
        let kept = match item::css(&el, "white-space").as_str() {
            "pre" | "pre-wrap" | "break-spaces" => None,
            "nowrap" => Some("pre"),
            _ => Some("pre-wrap"),
        };
        let white_space = (own.get_property_value("white-space").unwrap_or_default(), own.get_property_priority("white-space"));
        if let Some(v) = kept {
            item::tidy(&el);
            let _ = own.set_property_with_priority("white-space", v, "important");
        }
        let before_tidy = self.plain_html(p.screen, &el);
        let _ = el.set_attribute("contenteditable", "plaintext-only");
        {
            let frames = self.frames.borrow();
            let f = &frames[p.screen].iframe;
            let _ = f.remove_attribute("inert");
            let _ = f.class_list().add_1("typing");
            if let Some(w) = f.content_window() {
                let _ = w.focus();
            }
        }
        *self.typing.borrow_mut() = Some(Typing { pick: p, before_html, before_tidy, white_space });
        let quiet = FocusOptions::new();
        quiet.set_prevent_scroll(true);
        let _ = item::html(&el).focus_with_options(&quiet);
        let doc = el.owner_document().unwrap();
        if let Ok(Some(s)) = doc.get_selection() {
            let _ = s.select_all_children(&el);
            let spot = at.and_then(|(x, y)| doc.caret_position_from_point(x as f32, y as f32));
            if let Some((node, offset)) = spot.and_then(|c| Some((c.offset_node()?, c.offset()))) {
                if el.contains(Some(&node)) {
                    let _ = s.collapse_with_offset(Some(&node), offset);
                }
            }
        }
        self.draw();
    }

    pub fn stop_typing(&self) {
        let Some(t) = self.typing.borrow_mut().take() else { return };
        if let Some(el) = self.element(t.pick) {
            let _ = el.remove_attribute("contenteditable");
            put_inline(&el, "white-space", &t.white_space);
            let typed = self.plain_html(t.pick.screen, &el);
            if typed == t.before_tidy {
                item::put_html(&el, &t.before_html);
            } else {
                self.set_text(t, &el, &typed);
            }
        }
        for f in self.frames.borrow().iter() {
            let _ = f.iframe.set_attribute("inert", "");
            let _ = f.iframe.class_list().remove_1("typing");
        }
        let _ = self.stage.focus();
        self.done("");
    }

    /// What is inside an item, without the look changes of this screen.
    fn plain_html(&self, screen: usize, el: &Element) -> String {
        let Ok(copy) = el.clone_node_with_deep(true) else { return el.inner_html() };
        let copy: Element = copy.unchecked_into();
        let changes = self.changes.borrow();
        for id in item::all_ids(&copy).into_iter().skip(1) {
            if let Ok(Some(part)) = copy.query_selector(&format!("[data-nudge=\"{id}\"]")) {
                changes.of(screen, id).iter().for_each(|(n, c)| put_inline(&part, n, &c.inline));
            }
        }
        copy.inner_html()
    }

    /// The words are the same on every screen, so change them everywhere.
    fn set_text(&self, t: Typing, el: &Element, typed: &str) {
        let id = t.pick.id;
        let mut changes = self.changes.borrow_mut();
        let old = changes.texts.get(&id).map(|c| (c.old_html.clone(), c.old_tidy.clone()));
        let (old_html, old_tidy) = old.unwrap_or((t.before_html, t.before_tidy));
        let html = if typed == old_tidy {
            changes.texts.remove(&id);
            old_html
        } else {
            item::line_breaks(el);
            drop(changes);
            let new_html = self.plain_html(t.pick.screen, el);
            changes = self.changes.borrow_mut();
            changes.texts.insert(id, TextChange { old_html, new_html: new_html.clone(), old_tidy });
            new_html
        };
        for screen in 0..self.frames.borrow().len() {
            if let Some(el) = self.element(Pick { screen, id }) {
                item::put_html(&el, &html);
            }
        }
    }

    /// Listen inside a page. These run in Nudge; the page itself still can't run anything.
    pub fn connect_page(self: &Rc<Self>, screen: usize) {
        let Some(doc) = self.page_doc(screen) else { return };
        let app = self.clone();
        on::<PointerEvent>(&doc, "pointerdown", move |e| {
            let inside = app.typing.borrow().as_ref().and_then(|t| app.element(t.pick)).is_some_and(|el| {
                // Items in the page come from another window, where "is this an element?" always says no.
                e.target().is_some_and(|t| el.contains(Some(t.unchecked_ref::<Node>())))
            });
            if !inside {
                e.prevent_default();
                app.stop_typing();
                let (px, py) = app.on_canvas(screen, e.client_x() as f64, e.client_y() as f64);
                app.click_at(px, py, false);
            }
        });
        // A picture that has just loaded can change the height of the page.
        let (app, page) = (self.clone(), doc.clone());
        on_capture(&doc, "load", move |e| {
            // Only pictures: style sheets also report here, and measuring the page changes one.
            if e.target().is_some_and(|t| t.unchecked_ref::<Element>().local_name() == "img") {
                app.measure_page(&page);
                app.draw();
            }
        });
        for name in ["click", "submit", "dragstart", "drop"] {
            on::<Event>(&doc, name, |e| e.prevent_default());
        }
        let app = self.clone();
        on::<KeyboardEvent>(&doc, "keydown", move |e| {
            if e.is_composing() {
                return;
            }
            let zooming = (e.ctrl_key() || e.meta_key()) && matches!(e.key().as_str(), "+" | "=" | "-" | "0");
            if e.key() == "Escape" {
                e.prevent_default();
                app.stop_typing();
            } else if e.key() == "Tab" || zooming {
                e.prevent_default();
            } else if matches!(e.key().as_str(), " " | "Enter") {
                // Real buttons treat these keys as a press. Type them instead.
                let button = e.target().and_then(|t| t.unchecked_into::<Element>().closest("button, summary").ok()?);
                if let Some(doc) = button.and_then(|b| b.owner_document()) {
                    e.prevent_default();
                    let text = if e.key() == " " { " " } else { "\n" };
                    let _ = doc.unchecked_into::<HtmlDocument>().exec_command_with_show_ui_and_value("insertText", false, text);
                }
            }
        });
        let app = self.clone();
        on::<Event>(&doc, "input", move |_| {
            app.grow(screen);
            app.draw();
        });
        let app = self.clone();
        on::<WheelEvent>(&doc, "wheel", move |e| {
            e.prevent_default();
            let (px, py) = app.on_canvas(screen, e.client_x() as f64, e.client_y() as f64);
            app.wheel(&e, px, py);
        });
    }

    pub fn on_canvas(&self, screen: usize, x: f64, y: f64) -> (f64, f64) {
        let v = self.view.get();
        let f = &self.frames.borrow()[screen];
        (v.x + (f.x.get() + x) * v.zoom, v.y + (f.y.get() + y) * v.zoom)
    }

    // ---- drawing outlines -----------------------------------------------------------------

    pub fn draw_marks(&self) {
        let v = self.view.get();
        let place = |id: &str, r: Rect| {
            let s = self.el(id).style();
            for (n, x) in [("left", r.x), ("top", r.y), ("width", r.w), ("height", r.h)] {
                let _ = s.set_property(n, &format!("{x}px"));
            }
        };
        let seen = |p: Pick| -> Option<(Rect, Rect, Element)> {
            let el = self.element(p)?;
            let r = item::rect(&el);
            let (x, y) = self.on_canvas(p.screen, r.x, r.y);
            Some((r, Rect { x, y, w: r.w * v.zoom, h: r.h * v.zoom }, el))
        };
        let act = self.act.borrow();
        let busy = !matches!(*act, Act::Nothing | Act::Press { .. });
        let typing = self.typing.borrow().is_some();

        let hover = self.hover.get().filter(|_| !busy).and_then(seen);
        self.show("hover", hover.is_some());
        if let Some((_, r, _)) = hover {
            place("hover", r);
        }

        let pick = self.pick.get().and_then(seen).filter(|p| p.1.w > 0.0 || p.1.h > 0.0);
        self.show("pick", pick.is_some());
        self.show("size", pick.is_some() && !typing);
        let still = self.pick.get().is_some_and(|p| self.still(p));
        let page = pick.as_ref().is_some_and(|p| item::is_body(&p.2));
        self.show("tools", pick.is_some() && !page && self.tool.borrow().is_none() && (!busy || matches!(*act, Act::Pan { .. })));
        if let Some((real, r, el)) = pick {
            place("pick", r);
            let list = self.el("pick").class_list();
            let _ = list.toggle_with_force("typing", typing);
            let _ = list.toggle_with_force("still", still);
            let _ = list.toggle_with_force("narrow", r.w < 40.0);
            let _ = list.toggle_with_force("flat", r.h < 40.0);
            let _ = list.toggle_with_force("tiny", r.w < 28.0 || r.h < 28.0);
            let (stage_w, stage_h) = self.stage_size();
            let size = self.el("size");
            size.set_text_content(Some(&format!("{} × {}", real.w.round(), real.h.round())));
            let _ = size.style().set_property("transform", &format!("translate({}px,{}px)", r.x, (r.y + r.h + 10.0).min(stage_h - 34.0)));

            let text = item::is_text(&el);
            self.el("item-name").set_text_content(Some(item::name(&el)));
            self.show("item-name", !typing);
            self.show("edit-text", text && !typing && !still);
            self.show("go-inside", !typing && item::first_inside(&el).is_some());
            self.show("go-out", !typing && item::parent(&el).is_some());
            self.show("done", typing);
            let tools = self.el("tools");
            let (tw, th) = (tools.offset_width() as f64, tools.offset_height() as f64);
            let above = r.y - th - 12.0;
            let y = if above >= 8.0 { above } else { (r.y + r.h + 44.0).min(stage_h - th - 70.0).max(8.0) };
            let x = r.x.min(stage_w - tw - 8.0).max(8.0);
            let _ = tools.style().set_property("transform", &format!("translate({x}px,{y}px)"));
        }

        let box_ = self.el("guides");
        box_.set_text_content(None);
        if let Some(p) = self.pick.get() {
            for g in self.guides.borrow().iter() {
                let line = self.doc.create_element("i").unwrap();
                let (a, b) = if g.upright { ((g.at, g.from), (0.0, g.to - g.from)) } else { ((g.from, g.at), (g.to - g.from, 0.0)) };
                let (x, y) = self.on_canvas(p.screen, a.0, a.1);
                let _ = line.set_attribute(
                    "style",
                    &format!("left:{x}px;top:{y}px;width:{}px;height:{}px", (b.0 * v.zoom).max(1.0), (b.1 * v.zoom).max(1.0)),
                );
                let _ = box_.append_child(&line);
            }
        }
    }
}

pub fn put_inline(el: &Element, name: &str, (value, priority): &(String, String)) {
    let own = item::html(el).style();
    if value.is_empty() {
        let _ = own.remove_property(name);
        if el.get_attribute("style").is_some_and(|s| s.trim().is_empty()) {
            let _ = el.remove_attribute("style");
        }
    } else {
        let _ = own.set_property_with_priority(name, value, priority);
    }
}

fn on_capture(target: &EventTarget, name: &str, mut f: impl FnMut(Event) + 'static) {
    let c = wasm_bindgen::closure::Closure::<dyn FnMut(Event)>::new(move |e| f(e));
    let _ = target.add_event_listener_with_callback_and_bool(name, c.as_ref().unchecked_ref(), true);
    c.forget();
}
