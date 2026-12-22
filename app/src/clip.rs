//! Copy, cut and paste, also from one page to another.

use crate::add::{blob_url, holds, Pic, Tool};
use crate::changes::{Added, StyleChange};
use crate::edit::{put_inline, Pick};
use crate::files;
use crate::import::FileSet;
use crate::item;
use crate::ui::App;
use js_sys::futures::spawn_local;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::*;

type Styles = BTreeMap<(usize, u32, String), StyleChange>;

/// An item as it was when it was copied. It stays complete when its page changes or closes.
#[derive(Clone)]
pub struct Clip {
    page: String,
    screen: usize,
    tag: String,
    /// The numbers of the item and everything inside it.
    ids: Vec<u32>,
    html: String,
    styles: Styles,
    names: BTreeMap<u32, String>,
    /// What it is, for Claude, when it is pasted where the original isn't known.
    here: String,
    elsewhere: String,
    pictures: Vec<(String, Data)>,
    look: Vec<String>,
}

#[derive(Clone)]
enum Data {
    /// Added from the computer: name, type, content.
    Own(String, String, Vec<u8>),
    /// A file of the page.
    File(String, Rc<FileSet>, usize),
}

fn urls(text: &str) -> BTreeSet<String> {
    text.match_indices("blob:")
        .map(|(i, _)| {
            let end = text[i..].find(['"', '\'', ')', ' ', '<', '&', ',']).map_or(text.len(), |e| i + e);
            text[i..end].to_string()
        })
        .collect()
}

/// Enough to notice that another page has no CSS for this item.
fn look(el: &Element) -> Vec<String> {
    let list = el.query_selector_all("*").unwrap();
    let inside = (0..list.length().min(40)).filter_map(|i| Some(list.item(i)?.unchecked_into::<Element>()));
    std::iter::once(el.clone())
        .chain(inside)
        .map(|e| ["background-color", "border-top-width", "border-top-left-radius"].map(|n| item::css(&e, n)).join(" "))
        .collect()
}

fn next_after(parent: &Element, id: u32) -> Option<u32> {
    let ids = item::ids(parent);
    ids.iter().position(|i| *i == id).and_then(|i| ids.get(i + 1)).copied()
}

impl App {
    pub fn connect_clip(&self) {
        self.click("layer-clip", |a| {
            a.copy_item();
        });
        self.click("add-paste", |a| {
            let on = matches!(*a.tool.borrow(), Some(Tool::Paste));
            a.stop_typing();
            a.close_note(true);
            a.set_tool((!on).then_some(Tool::Paste));
        });
    }

    /// The item without this screen's edits, and the edits of every screen.
    fn snapshot(&self, screen: usize, el: &Element) -> Option<(Vec<u32>, String, Styles)> {
        let copy: Element = el.clone_node_with_deep(true).ok()?.unchecked_into();
        let ids = item::all_ids(el);
        let c = self.changes.borrow();
        for id in &ids {
            let part = if Some(*id) == item::id(el) { Some(copy.clone()) } else { copy.query_selector(&format!("[data-nudge=\"{id}\"]")).ok().flatten() };
            if let Some(part) = part {
                c.of(screen, *id).iter().for_each(|(n, s)| put_inline(&part, n, &s.inline));
            }
        }
        let styles = c.styles.iter().filter(|(k, _)| ids.contains(&k.1)).map(|(k, v)| (k.clone(), v.clone())).collect();
        Some((ids, copy.outer_html(), styles))
    }

    fn take(&self) -> Option<Clip> {
        self.stop_typing();
        let (p, el) = (self.pick.get()?, self.picked()?);
        if item::is_body(&el) {
            return None;
        }
        let (ids, html, styles) = self.snapshot(p.screen, &el)?;
        let page = self.page.borrow();
        let page = page.as_ref()?;
        let c = self.changes.borrow();
        let kind = c.added.get(&p.id).map_or("item", |a| if matches!(a.kind.as_str(), "copy" | "pasted") { "item" } else { &a.kind }).to_string();
        let title = if page.title.trim().is_empty() { &page.file } else { page.title.trim() };
        let from = format!("copy of {} (from my page \"{title}\", {})", self.short_name(p.id), page.file);
        let mut text = html.clone();
        styles.values().for_each(|s: &StyleChange| text += &format!(" {} {} {}", s.old, s.new, s.inline.0));
        let pictures = urls(&text).into_iter().filter_map(|u| {
            let own = self.pics.borrow().iter().find(|x| x.url == u).map(|x| Data::Own(x.name.clone(), x.mime.clone(), x.data.clone()));
            let data = own.or_else(|| page.asset(&u).map(|(set, i)| Data::File(files::name(&set.paths[i]).to_string(), set, i)))?;
            Some((u, data))
        });
        Some(Clip {
            page: page.key.clone(),
            screen: p.screen,
            tag: el.local_name(),
            pictures: pictures.collect(),
            look: look(&el),
            names: c.names.iter().filter(|n| ids.contains(n.0)).map(|(k, v)| (*k, v.clone())).collect(),
            elsewhere: if page.source(p.id).is_some() { from } else { kind.clone() },
            here: kind,
            ids,
            html,
            styles,
        })
    }

    pub fn copy_item(&self) -> bool {
        let Some(clip) = self.take() else { return false };
        *self.clip.borrow_mut() = Some(clip);
        let paste: HtmlButtonElement = self.el("add-paste").unchecked_into();
        paste.set_disabled(false);
        paste.set_title("Paste what you copied");
        self.toast("Copied. Press Ctrl + V to paste it here or on another page. Or press Paste and click where it should go.", false);
        true
    }

    pub fn cut_item(&self) -> bool {
        let locked = self.pick.get().is_some_and(|p| self.changes.borrow().locked.contains(&p.id));
        let ok = !locked && self.copy_item();
        if ok {
            self.delete();
        }
        ok
    }

    pub fn duplicate(&self) {
        let (Some(clip), Some(p), Some(el)) = (self.take(), self.pick.get(), self.picked()) else { return };
        if self.changes.borrow().locked.contains(&p.id) {
            return;
        }
        if let Some(parent) = el.parent_element() {
            self.put(&clip, p.screen, &parent, next_after(&parent, p.id));
        }
    }

    /// Paste right after the selected item. Without one: after the original, or in the middle of what is on the screen.
    pub fn paste(&self) {
        self.stop_typing();
        self.close_note(true);
        self.set_tool(None);
        let Some(clip) = self.clip.borrow().clone() else { return };
        let screen = self.active.get();
        let first = Pick { screen, id: clip.ids[0] };
        let near = self.pick.get().filter(|p| self.element(*p).is_some_and(|e| !item::is_body(&e)));
        let near = near.or_else(|| (self.is_from_here(&clip) && self.element(first).is_some()).then_some(first));
        let place = near.and_then(|p| {
            let parent = self.element(p)?.parent_element()?;
            Some((p.screen, parent.clone(), next_after(&parent, p.id)))
        });
        let place = place.or_else(|| {
            let (w, h) = self.stage_size();
            self.spot(w / 2.0, h / 2.0).map(|s| (s.screen, s.parent, s.before))
        });
        let place = place.or_else(|| {
            let body: Element = self.page_doc(screen)?.body()?.into();
            let last = item::children(&body).into_iter().rfind(item::is_item).and_then(|e| item::id(&e));
            let before = last.and_then(|l| next_after(&body, l));
            Some((screen, body, before))
        });
        if let Some((screen, parent, before)) = place {
            self.paste_into(clip, screen, parent, before);
        }
    }

    fn is_from_here(&self, clip: &Clip) -> bool {
        self.page.borrow().as_ref().is_some_and(|p| p.key == clip.page)
    }

    pub fn paste_into(&self, mut clip: Clip, screen: usize, parent: Element, before: Option<u32>) {
        self.show("toast", false);
        let Some((parent, before)) = self.room(parent, before, &clip.tag) else { return };
        if self.is_from_here(&clip) {
            self.put(&clip, screen, &parent, before);
            return self.reveal();
        }
        // The pictures of the other page must become pictures of this one.
        let Some(key) = self.page.borrow().as_ref().map(|p| p.key.clone()) else { return };
        let app = self.rc();
        spawn_local(async move {
            let mut ready = vec![];
            for (url, data) in std::mem::take(&mut clip.pictures) {
                match data {
                    Data::Own(name, mime, data) => ready.push((url, name, mime, data)),
                    Data::File(name, set, i) => match set.bytes(i).await {
                        Ok(data) => ready.push((url, name, files::mime(&set.paths[i], &data).to_string(), data)),
                        Err(e) => console::error_1(&e),
                    },
                }
            }
            if app.page.borrow().as_ref().map(|p| &p.key) != Some(&key) || !parent.is_connected() {
                return;
            }
            for (old, name, mime, data) in ready {
                match app.add_pic(&name, &mime, data) {
                    Ok((new, _)) => {
                        clip.html = clip.html.replace(&old, &new);
                        for s in clip.styles.values_mut() {
                            for part in [&mut s.old, &mut s.new, &mut s.inline.0] {
                                *part = part.replace(&old, &new);
                            }
                        }
                    }
                    Err(e) => console::error_1(&e),
                }
            }
            app.put(&clip, screen, &parent, before);
            app.reveal();
            if app.picked().is_some_and(|e| look(&e) != clip.look) && screen == clip.screen {
                app.toast("Pasted. It looks different here, because this page doesn't have the same CSS.", false);
            }
        });
    }

    /// Not every group can hold every item: a box can't go inside a line of text. Then it goes after that group.
    fn room(&self, mut parent: Element, mut before: Option<u32>, tag: &str) -> Option<(Element, Option<u32>)> {
        let picky = matches!(tag, "li" | "tr" | "td" | "th" | "tbody" | "thead" | "tfoot" | "option" | "dt" | "dd" | "source");
        loop {
            let id = item::id(&parent)?;
            let same = item::children(&parent).iter().any(|c| c.local_name() == tag);
            let free = !self.changes.borrow().locked.contains(&id);
            if item::is_body(&parent) || (free && (same || (holds(&parent) && !picky))) {
                return Some((parent, before));
            }
            let up = parent.parent_element()?;
            before = next_after(&up, id);
            parent = up;
        }
    }

    /// "Duplicate that one" is only true while the original is still what was copied.
    fn is_same_as_original(&self, clip: &Clip) -> bool {
        let id = clip.ids[0];
        let known = self.page.borrow().as_ref().is_some_and(|p| p.source(id).is_some()) || self.element(Pick { screen: clip.screen, id }).is_some();
        let el = self.frames.borrow().get(clip.screen).and_then(|f| f.find(id));
        known && el.and_then(|e| self.snapshot(clip.screen, &e)).is_some_and(|(_, html, styles)| html == clip.html && styles == clip.styles)
    }

    fn put(&self, clip: &Clip, screen: usize, parent: &Element, before: Option<u32>) {
        let Some(group) = item::id(parent) else { return };
        let here = self.is_from_here(clip);
        let linked = here && self.is_same_as_original(clip);
        let new: BTreeMap<u32, u32> = clip.ids.iter().map(|o| (*o, self.new_id())).collect();
        let Ok(t) = self.doc.create_element("template") else { return };
        t.set_inner_html(&clip.html);
        let Some(copy) = t.unchecked_into::<HtmlTemplateElement>().content().first_element_child() else { return };
        let list = copy.query_selector_all("[data-nudge]").unwrap();
        for part in std::iter::once(copy.clone()).chain((0..list.length()).filter_map(|i| Some(list.item(i)?.unchecked_into()))) {
            if let Some(n) = item::id(&part).and_then(|i| new.get(&i)) {
                let _ = part.set_attribute("data-nudge", &n.to_string());
            }
        }
        let id = new[&clip.ids[0]];
        let added = Added {
            kind: if linked { "copy" } else { "pasted" }.into(),
            html: copy.outer_html(),
            from: clip.ids.iter().map(|o| (new[o], if linked { *o } else { 0 })).collect(),
            what: if linked { String::new() } else if here { clip.here.clone() } else { clip.elsewhere.clone() },
        };
        self.insert(group, parent, before, id, added, |c| {
            c.styles.extend(clip.styles.iter().map(|((s, o, n), v)| ((*s, new[o], n.clone()), v.clone())));
            c.names.extend(clip.names.iter().map(|(o, n)| (new[o], n.clone())));
        });
        // An item with a fixed place would cover another one exactly, as if nothing happened.
        for screen in 0..self.frames.borrow().len() {
            let p = Pick { screen, id };
            let Some(el) = self.element(p) else { continue };
            let r = item::rect(&el);
            let covers = |e: &Element| item::id(e) != Some(id) && item::rect(e) == r;
            if r.w > 0.0 && r.h > 0.0 && el.parent_element().is_some_and(|u| item::children(&u).iter().any(covers)) {
                self.move_by(p, 24.0, 24.0);
            }
        }
        self.pick.set(Some(Pick { screen, id }));
        self.active.set(screen);
        self.done("");
    }

    /// Keep a picture with this page. The same picture is kept once; two different ones never share a name.
    pub fn add_pic(&self, name: &str, mime: &str, data: Vec<u8>) -> Result<(String, String), JsValue> {
        if let Some(p) = self.pics.borrow().iter().find(|p| p.data == data && p.mime == mime) {
            return Ok((p.url.clone(), p.name.clone()));
        }
        let taken = |n: &str| self.pics.borrow().iter().any(|p| p.name == n);
        let (stem, end) = name.rsplit_once('.').map_or((name, String::new()), |(a, b)| (a, format!(".{b}")));
        let name = std::iter::once(name.to_string()).chain((2..).map(|i| format!("{stem}-{i}{end}"))).find(|n| !taken(n)).unwrap();
        let url = blob_url(&data, mime)?;
        self.keep_picture(&name, mime, &data);
        self.pics.borrow_mut().push(Pic { url: url.clone(), name: name.clone(), mime: mime.into(), data });
        Ok((url, name))
    }
}
