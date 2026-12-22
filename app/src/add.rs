//! New items, copies, pictures from the computer, and notes for Claude.

use crate::changes::{Added, Changes, Comment};
use crate::edit::{put_inline, Pick};
use crate::files;
use crate::item;
use crate::snap::Rect;
use crate::ui::{on, App};
use js_sys::{futures::{spawn_local, JsFuture}, Array, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::*;

#[derive(Clone, PartialEq)]
pub enum Tool {
    Text,
    Box,
    Button,
    /// Address and name of the chosen picture.
    Picture(String, String),
    Comment,
}

/// A picture brought in from the computer.
pub struct Pic {
    pub url: String,
    pub name: String,
    pub mime: String,
    pub data: Vec<u8>,
}

pub fn blob_url(data: &[u8], mime: &str) -> Result<String, JsValue> {
    let options = BlobPropertyBag::new();
    options.set_type(mime);
    let parts = Array::of1(&Uint8Array::from(data).into());
    Url::create_object_url_with_blob(&Blob::new_with_u8_array_sequence_and_options(&parts, &options)?)
}

/// Where a new item would go.
struct Spot {
    screen: usize,
    parent: Element,
    /// Before this item, or at the end.
    before: Option<u32>,
    line: Rect,
}

fn holds(el: &Element) -> bool {
    const NO: [&str; 38] = [
        "ul", "ol", "dl", "table", "thead", "tbody", "tfoot", "tr", "select", "svg", "img", "picture", "video", "audio", "canvas", "iframe", "embed", "object",
        "a", "button", "p", "h1", "h2", "h3", "h4", "h5", "h6", "input", "textarea", "label", "span", "summary", "details", "pre", "hr", "colgroup", "br", "head",
    ];
    item::is_body(el) || (!NO.contains(&el.local_name().as_str()) && !item::is_text(el) && !matches!(item::css(el, "display").as_str(), "inline" | "contents"))
}

impl App {
    pub fn connect_add(&self) {
        self.click("add-text", |a| a.toggle_tool(Tool::Text));
        self.click("add-box", |a| a.toggle_tool(Tool::Box));
        self.click("add-button", |a| a.toggle_tool(Tool::Button));
        self.click("add-comment", |a| a.toggle_tool(Tool::Comment));
        self.click("add-picture", |a| {
            if matches!(*a.tool.borrow(), Some(Tool::Picture(..))) {
                return a.set_tool(None);
            }
            a.choose_picture(false);
        });
        let app = self.rc();
        on::<Event>(&self.el("picture"), "change", move |_| {
            let input: HtmlInputElement = app.el("picture").unchecked_into();
            let file = input.files().and_then(|l| l.item(0));
            input.set_value("");
            if let Some(file) = file {
                let app = app.clone();
                spawn_local(async move {
                    if app.take_picture(file).await.is_err() {
                        app.toast("Chrome can't show this picture. Use a JPG, PNG, WebP, GIF or SVG file.", false);
                    }
                });
            }
        });
        self.click("note-save", |a| a.close_note(true));
        self.click("note-delete", |a| {
            a.el("note-text").unchecked_into::<HtmlTextAreaElement>().set_value("");
            a.close_note(true);
        });
        let app = self.rc();
        on::<KeyboardEvent>(&self.el("note"), "keydown", move |e| {
            e.stop_propagation();
            if e.key() == "Escape" || (e.key() == "Enter" && (e.ctrl_key() || e.meta_key())) {
                e.prevent_default();
                app.close_note(true);
            }
        });
    }

    fn toggle_tool(&self, t: Tool) {
        let same = self.tool.borrow().as_ref() == Some(&t);
        self.stop_typing();
        self.close_note(true);
        self.set_tool((!same).then_some(t));
    }

    pub fn set_tool(&self, t: Option<Tool>) {
        let say = match &t {
            None => "",
            Some(Tool::Text) => "Click where the new text should go.",
            Some(Tool::Box) => "Click where the new box should go.",
            Some(Tool::Button) => "Click where the new button should go.",
            Some(Tool::Picture(..)) => "Click where the new picture should go.",
            Some(Tool::Comment) => "Click a spot on the page to write a note for Claude.",
        };
        let pressed = match &t {
            Some(Tool::Text) => "add-text",
            Some(Tool::Box) => "add-box",
            Some(Tool::Button) => "add-button",
            Some(Tool::Picture(..)) => "add-picture",
            Some(Tool::Comment) => "add-comment",
            None => "",
        };
        for id in ["add-text", "add-box", "add-button", "add-picture", "add-comment"] {
            let _ = self.el(id).set_attribute("aria-pressed", if id == pressed { "true" } else { "false" });
        }
        self.el("prompt-text").set_text_content(Some(say));
        self.show("prompt", t.is_some());
        self.show("spot", false);
        self.hover.set(None);
        let _ = self.stage.class_list().toggle_with_force("placing", t.is_some());
        *self.tool.borrow_mut() = t;
    }

    /// The tool is active and the mouse moved: show where the new item would go.
    pub fn show_spot(&self, px: f64, py: f64) {
        let spot = if matches!(*self.tool.borrow(), Some(Tool::Comment)) { None } else { self.spot(px, py) };
        self.show("spot", spot.is_some());
        if let Some(s) = spot {
            let z = self.view.get().zoom;
            let (x, y) = self.on_canvas(s.screen, s.line.x, s.line.y);
            let style = format!("left:{x}px;top:{y}px;width:{}px;height:{}px", (s.line.w * z).max(4.0), (s.line.h * z).max(4.0));
            let _ = self.el("spot").set_attribute("style", &style);
        }
    }

    fn spot(&self, px: f64, py: f64) -> Option<Spot> {
        let (screen, x, y) = self.locate(px, py)?;
        let doc = self.page_doc(screen)?;
        let mut parent = doc.element_from_point(x as f32, y as f32)?;
        let locked = &self.changes.borrow().locked;
        while !holds(&parent) || item::id(&parent).is_none_or(|i| locked.contains(&i)) {
            parent = parent.parent_element()?;
        }
        if parent.local_name() == "html" {
            parent = doc.body()?.into();
        }
        let kids: Vec<(Element, Rect)> = item::children(&parent).into_iter().filter(item::is_item).map(|e| (e.clone(), item::rect(&e))).collect();
        let far = |r: &Rect| (r.x - x).max(x - r.x - r.w).max(0.0).hypot((r.y - y).max(y - r.y - r.h).max(0.0));
        let Some((near, r)) = kids.iter().min_by(|a, b| far(&a.1).total_cmp(&far(&b.1))).cloned() else {
            let r = item::rect(&parent);
            return Some(Spot { screen, before: None, line: Rect { x: r.x, y: r.y + r.h / 2.0, w: r.w, h: 0.0 }, parent });
        };
        // Items next to each other: go left or right of one. Otherwise: above or below.
        let beside = |o: &Rect| o.y < r.y + r.h * 0.6 && o.y + o.h > r.y + r.h * 0.4 && (o.x >= r.x + r.w - 1.0 || o.x + o.w <= r.x + 1.0);
        let row = kids.iter().any(|(k, o)| *k != near && beside(o));
        let rtl = item::css(&parent, "direction") == "rtl";
        let first = if row { (x < r.x + r.w / 2.0) != rtl } else { y < r.y + r.h / 2.0 };
        let line = if row {
            Rect { x: if x < r.x + r.w / 2.0 { r.x } else { r.x + r.w }, y: r.y, w: 0.0, h: r.h }
        } else {
            Rect { x: r.x, y: if first { r.y } else { r.y + r.h }, w: r.w, h: 0.0 }
        };
        let ids = item::ids(&parent);
        let i = ids.iter().position(|i| Some(*i) == item::id(&near))?;
        let before = if first { Some(ids[i]) } else { ids.get(i + 1).copied() };
        Some(Spot { screen, parent, before, line })
    }

    pub fn new_id(&self) -> u32 {
        self.next.set(self.next.get() + 1);
        self.next.get()
    }

    /// The tool is active and the person clicked.
    pub fn use_tool(&self, px: f64, py: f64) {
        let Some(tool) = self.tool.borrow().clone() else { return };
        if tool == Tool::Comment {
            return self.new_note(px, py);
        }
        let Some(spot) = self.spot(px, py) else { return };
        self.set_tool(None);
        let doc = spot.parent.owner_document().unwrap();
        let lang = doc.document_element().and_then(|e| e.get_attribute("lang")).unwrap_or_default();
        let rtl = item::css(&spot.parent, "direction") == "rtl";
        let word = |en: &'static str, he: &'static str, ar: &'static str| match lang.get(..2) {
            Some("he" | "iw") => he,
            Some("ar") => ar,
            None if rtl => he,
            _ => en,
        };
        let id = self.new_id();
        let (kind, html) = match &tool {
            Tool::Text => ("text", format!("<p data-nudge=\"{id}\">{}</p>", word("New text", "טקסט חדש", "نص جديد"))),
            Tool::Box => ("box", format!("<div data-nudge=\"{id}\" style=\"width: 260px; max-width: 100%; height: 140px; background-color: #dfe5e9; border-radius: 12px\"></div>")),
            Tool::Button => {
                let text = word("New button", "כפתור חדש", "زر جديد");
                ("button", self.like_other_buttons(&spot.parent, id, text))
            }
            Tool::Picture(url, _) => ("picture", format!("<img data-nudge=\"{id}\" src=\"{url}\" alt=\"\" style=\"width: 320px; max-width: 100%; height: auto\">")),
            Tool::Comment => return,
        };
        let group = item::id(&spot.parent).unwrap();
        self.insert(group, &spot.parent, spot.before, id, Added { kind: kind.into(), html, from: vec![] }, |_| {});
        self.pick.set(Some(Pick { screen: spot.screen, id }));
        self.active.set(spot.screen);
        self.done("");
        if matches!(tool, Tool::Text | Tool::Button) {
            self.rc().start_typing(None);
        }
    }

    fn insert(&self, group: u32, parent: &Element, before: Option<u32>, id: u32, added: Added, more: impl FnOnce(&mut Changes)) {
        let now = item::ids(parent);
        let mut new = now.clone();
        let at = before.and_then(|b| new.iter().position(|i| *i == b)).unwrap_or(new.len());
        new.insert(at, id);
        self.edit(|c| {
            c.added.insert(id, added);
            c.set_place(group, now, new);
            more(c);
        });
    }

    /// A new button looks like the buttons the page already has.
    fn like_other_buttons(&self, parent: &Element, id: u32, text: &str) -> String {
        let doc = parent.owner_document().unwrap();
        let list = doc.query_selector_all("a[class], button[class]").unwrap();
        let old = (0..list.length().min(400))
            .filter_map(|i| Some(list.item(i)?.unchecked_into::<Element>()))
            .find(|e| item::is_item(e) && item::is_text(e) && item::name(e) == "Button" && item::rect(e).h > 24.0);
        if let Some(old) = old {
            let tag = old.local_name();
            let extra = if tag == "a" { " href=\"#\"" } else { " type=\"button\"" };
            let make = || -> Option<bool> {
                // Some looks only work in one place on the page, so try it here first.
                let e = doc.create_element(&tag).ok()?;
                e.set_attribute("class", &old.get_attribute("class")?).ok()?;
                e.set_text_content(Some(text));
                parent.append_child(&e).ok()?;
                let same = ["background-color", "background-image", "padding-top", "border-top-width"].iter().all(|n| item::css(&e, n) == item::css(&old, n));
                e.remove();
                Some(same)
            };
            if make() == Some(true) {
                let class = old.get_attribute("class").unwrap_or_default().replace('&', "&amp;").replace('"', "&quot;");
                return format!("<{tag} data-nudge=\"{id}\" class=\"{class}\"{extra}>{text}</{tag}>");
            }
        }
        format!("<button data-nudge=\"{id}\" type=\"button\" style=\"padding: 12px 28px; border: 0; border-radius: 8px; background-color: #1e2329; color: #ffffff; font: inherit; font-weight: 600; cursor: pointer\">{text}</button>")
    }

    pub fn duplicate(&self) {
        self.stop_typing();
        let (Some(p), Some(el)) = (self.pick.get(), self.picked()) else { return };
        if item::is_body(&el) || self.changes.borrow().locked.contains(&p.id) {
            return;
        }
        let (Some(parent), Ok(copy)) = (el.parent_element(), el.clone_node_with_deep(true)) else { return };
        let (Some(group), copy) = (item::id(&parent), copy.unchecked_into::<Element>()) else { return };
        let changes = self.changes.borrow().clone();
        let olds = item::all_ids(&el);
        // Take this screen's edits off the copy; each screen gets its own edits back below.
        for old in &olds {
            let part = if *old == p.id { Some(copy.clone()) } else { copy.query_selector(&format!("[data-nudge=\"{old}\"]")).ok().flatten() };
            if let Some(part) = part {
                changes.of(p.screen, *old).iter().for_each(|(n, c)| put_inline(&part, n, &c.inline));
            }
        }
        let from: Vec<(u32, u32)> = olds.iter().map(|o| (self.new_id(), *o)).collect();
        let list = copy.query_selector_all("[data-nudge]").unwrap();
        let parts = std::iter::once(copy.clone()).chain((0..list.length()).filter_map(|i| Some(list.item(i)?.unchecked_into())));
        for (part, (new, _)) in parts.collect::<Vec<Element>>().iter().zip(&from) {
            let _ = part.set_attribute("data-nudge", &new.to_string());
        }
        let id = from[0].0;
        let ids = item::ids(&parent);
        let next = ids.iter().position(|i| *i == p.id).and_then(|i| ids.get(i + 1)).copied();
        let added = Added { kind: "copy".into(), html: copy.outer_html(), from: from.clone() };
        self.insert(group, &parent, next, id, added, |c| {
            for (new, old) in &from {
                let styles: Vec<_> = changes.styles.iter().filter(|(k, _)| k.1 == *old).map(|(k, v)| ((k.0, *new, k.2.clone()), v.clone())).collect();
                c.styles.extend(styles);
            }
        });
        self.pick.set(Some(Pick { screen: p.screen, id }));
        self.done("");
    }

    // ---- pictures -------------------------------------------------------------------------

    /// Ask for a picture file: to replace the selected one, or for a new item.
    pub fn choose_picture(&self, replace: bool) {
        self.stop_typing();
        self.set_tool(None);
        self.replacing.set(if replace { self.pick.get() } else { None });
        self.el("picture").click();
    }

    pub fn picture_name(&self, url: &str) -> String {
        if let Some(p) = self.pics.borrow().iter().find(|p| p.url == url) {
            return p.name.clone();
        }
        let file = self.page.borrow().as_ref().and_then(|p| p.asset_name(url));
        file.unwrap_or_else(|| if url.starts_with("data:") { "picture inside the page".into() } else { "picture".into() })
    }

    async fn take_picture(&self, file: File) -> Result<(), JsValue> {
        let buffer: JsValue = JsFuture::from(file.array_buffer()).await?.into();
        let data = Uint8Array::new(&buffer).to_vec();
        let mime = files::mime(&file.name(), &data).to_string();
        let url = blob_url(&data, &mime)?;
        // Let Chrome try to read it before it goes on the page.
        let test = HtmlImageElement::new()?;
        test.set_src(&url);
        JsFuture::from(test.decode()).await?;
        // Two different pictures with one name would mix up the files for Claude.
        let same = |n: &str| self.pics.borrow().iter().any(|p| p.name == n && p.data != data);
        let full = file.name();
        let (stem, end) = full.rsplit_once('.').map_or((full.as_str(), String::new()), |(a, b)| (a, format!(".{b}")));
        let name = std::iter::once(full.clone()).chain((2..).map(|i| format!("{stem}-{i}{end}"))).find(|n| !same(n)).unwrap();
        self.keep_picture(&name, &mime, &data);
        self.pics.borrow_mut().push(Pic { url: url.clone(), name: name.clone(), mime, data });
        match self.replacing.take() {
            Some(p) => {
                self.put_picture(p, &url, &name)?;
                self.done("");
            }
            None => self.set_tool(Some(Tool::Picture(url, name))),
        }
        Ok(())
    }

    // ---- notes for Claude -----------------------------------------------------------------

    fn new_note(&self, px: f64, py: f64) {
        let Some((screen, x, y)) = self.locate(px, py) else { return };
        let Some(doc) = self.page_doc(screen) else { return };
        let el = item::path(&doc, x, y).pop().or_else(|| doc.body().map(Into::into));
        let Some((el, item)) = el.and_then(|e| Some((e.clone(), item::id(&e)?))) else { return };
        let r = item::rect(&el);
        let part = |v: f64, from: f64, size: f64| if size > 0.0 { ((v - from) / size).clamp(0.0, 1.0) } else { 0.0 };
        self.set_tool(None);
        let id = self.new_id();
        self.open_note(Comment { id, screen, item, across: part(x, r.x, r.w), down: part(y, r.y, r.h), x, y, text: String::new() });
    }

    pub fn open_note(&self, c: Comment) {
        self.stop_typing();
        self.close_note(true);
        let field: HtmlTextAreaElement = self.el("note-text").unchecked_into();
        field.set_value(&c.text);
        *self.note.borrow_mut() = Some(c);
        self.show("note", true);
        self.show_pins();
        self.draw();
        let _ = field.focus();
    }

    pub fn close_note(&self, keep: bool) {
        let Some(mut note) = self.note.borrow_mut().take() else { return };
        let text = self.el("note-text").unchecked_into::<HtmlTextAreaElement>().value().trim().to_string();
        self.show("note", false);
        if keep {
            note.text = text;
            self.edit(|c| {
                let at = c.comments.iter().position(|x| x.id == note.id);
                match (at, note.text.is_empty()) {
                    (Some(i), true) => drop(c.comments.remove(i)),
                    (Some(i), false) => c.comments[i] = note,
                    (None, false) => c.comments.push(note),
                    _ => {}
                }
            });
        }
        let _ = self.stage.focus();
        self.done("");
    }

    /// Where a note sits on the canvas now. It follows its item.
    pub fn note_spot(&self, c: &Comment) -> (f64, f64) {
        let item = self.element(Pick { screen: c.screen, id: c.item }).map(|e| item::rect(&e)).filter(|r| r.w > 0.0 && r.h > 0.0);
        let (x, y) = item.map_or((c.x, c.y), |r| (r.x + r.w * c.across, r.y + r.h * c.down));
        self.on_canvas(c.screen, x, y)
    }

    pub fn show_pins(&self) {
        let box_ = self.el("pins");
        box_.set_text_content(None);
        for (i, c) in self.all_notes().iter().enumerate() {
            let b = self.doc.create_element("button").unwrap();
            b.set_class_name("pin");
            b.set_text_content(Some(&(i + 1).to_string()));
            let _ = b.set_attribute("data-note", &c.id.to_string());
            let _ = b.set_attribute("aria-label", &format!("Note {}: {}", i + 1, c.text));
            let _ = b.set_attribute("title", &c.text);
            let _ = box_.append_child(&b);
        }
        self.move_pins();
    }

    /// The saved notes, and the new one that is being written.
    fn all_notes(&self) -> Vec<Comment> {
        let mut all = self.changes.borrow().comments.clone();
        all.extend(self.note.borrow().iter().filter(|n| !all.iter().any(|c| c.id == n.id)).cloned().collect::<Vec<_>>());
        all
    }

    pub fn move_pins(&self) {
        let pins = item::children(&self.el("pins"));
        for (c, pin) in self.all_notes().iter().zip(pins) {
            let (x, y) = self.note_spot(c);
            let _ = item::html(&pin).style().set_property("transform", &format!("translate({x}px,{y}px)"));
        }
        if let Some(c) = self.note.borrow().as_ref() {
            let (x, y) = self.note_spot(c);
            let (w, h) = self.stage_size();
            let note = self.el("note");
            let (nw, nh) = (note.offset_width() as f64, note.offset_height() as f64);
            let x = if x + nw + 30.0 > w { x - nw - 20.0 } else { x + 20.0 };
            let _ = note.style().set_property("transform", &format!("translate({}px,{}px)", x.max(8.0), y.min(h - nh - 8.0).max(8.0)));
        }
    }

    pub fn note_with(&self, id: u32) -> Option<Comment> {
        self.changes.borrow().comments.iter().find(|c| c.id == id).cloned()
    }
}
