//! "Copy changes for Claude": a short text and a JSON file with only what really changed.

use crate::changes::{Added, Changes};
use crate::describe::{self, Line};
use crate::edit::Pick;
use crate::item;
use crate::json::{map, Json};
use crate::ui::{App, SCREENS};
use js_sys::futures::{spawn_local, JsFuture};
use wasm_bindgen::{closure::Closure, JsCast};
use web_sys::*;

struct Entry {
    kind: &'static str,
    /// Which screens it is for; empty means the page itself (all screens).
    screens: Vec<usize>,
    item: u32,
    property: String,
    old: String,
    new: String,
    also: Vec<(String, String)>,
    words: String,
}

/// Without Nudge's own marks: what a person or Claude should see.
pub fn clean(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find(" data-nudge=\"") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 13..];
        rest = after.find('"').map_or("", |e| &after[e + 1..]);
    }
    (out + rest).replace("&nbsp;", " ").trim().to_string()
}

impl App {
    pub fn history_now(&self) -> Changes {
        self.changes.borrow().clone()
    }

    fn item_info(&self, id: u32) -> Json {
        let page = self.page.borrow();
        let c = self.changes.borrow();
        let name = c.names.get(&id).cloned();
        let source = page.as_ref().and_then(|p| p.source(id));
        let (el, selector) = match &source {
            Some((el, selector)) => (Some(el.clone()), Some(selector.clone())),
            None => ((0..SCREENS.len()).find_map(|screen| self.element(Pick { screen, id })), None),
        };
        let Some(el) = el else { return map([]) };
        let class = el.get_attribute("class").unwrap_or_default();
        let mut out = vec![
            ("tag".to_string(), el.local_name().into()),
            ("id".into(), el.get_attribute("id").into()),
            ("classes".into(), class.split_whitespace().map(str::to_string).collect::<Vec<_>>().into()),
            ("text".into(), item::words(&el, 80).into()),
            ("selector".into(), selector.into()),
        ];
        if source.is_none() {
            let from = c.added.values().filter(|a| self.is_copy(a)).flat_map(|a| &a.from).find(|f| f.0 == id).map(|f| f.1);
            let what = from.map_or("new item, added in this list".to_string(), |f| format!("part of a copy of {}", self.short_name(f)));
            out.push(("note".into(), what.into()));
        }
        if let Some(n) = name {
            out.push(("my_name_for_it".into(), n.into()));
        }
        Json::Map(out)
    }

    /// a.button "לקנייה"
    pub fn short_name(&self, id: u32) -> String {
        let page = self.page.borrow();
        let el = page.as_ref().and_then(|p| p.source(id)).map(|s| s.0).or_else(|| (0..SCREENS.len()).find_map(|screen| self.element(Pick { screen, id })));
        let Some(el) = el else { return "?".into() };
        let mut out = el.local_name();
        if let Some(i) = el.get_attribute("id").filter(|i| !i.is_empty()) {
            out += &format!("#{i}");
        }
        let class = el.get_attribute("class").unwrap_or_default();
        class.split_whitespace().take(3).for_each(|c| out += &format!(".{c}"));
        let words = if item::is_body(&el) { String::new() } else { item::words(&el, 40) };
        let words = if words.is_empty() { el.get_attribute("alt").unwrap_or_default() } else { words };
        if words.is_empty() { out } else { format!("{out} \"{words}\"") }
    }

    /// Without an original that can be named, a copy is just a new item.
    fn is_copy(&self, a: &Added) -> bool {
        let known = |i: u32| self.alive(i) || self.page.borrow().as_ref().is_some_and(|p| p.source(i).is_some());
        a.kind == "copy" && a.from.first().is_some_and(|f| known(f.1))
    }

    /// Is it on the page now? Changes to items that were deleted afterwards don't count.
    fn alive(&self, id: u32) -> bool {
        self.element(Pick { screen: 0, id }).is_some()
    }

    fn value(&self, v: &str) -> String {
        // Pictures live in memory under odd addresses; show their file names.
        let mut out = String::new();
        let mut rest = v;
        while let Some(i) = rest.find("blob:") {
            let end = rest[i..].find(['"', ')', '\'', ' ', '<']).map_or(rest.len(), |e| i + e);
            out.push_str(&rest[..i]);
            out.push_str(&self.picture_name(&rest[i..end]));
            rest = &rest[end..];
        }
        out + rest
    }

    fn lines(&self, screen: usize, id: u32, skip: &Changes) -> Vec<Line> {
        let c = self.changes.borrow();
        let source = c.added.values().flat_map(|a| &a.from).find(|f| f.0 == id).map(|f| f.1);
        let list: Vec<_> = c
            .of(screen, id)
            .into_iter()
            // A copy starts with the changes of the original. Only what differs is news.
            .filter(|(n, s)| source.is_none_or(|o| skip.styles.get(&(screen, o, n.clone())).is_none_or(|x| x.new != s.new)))
            .map(|(n, s)| (n, self.value(&s.old), self.value(&s.new)))
            .collect();
        drop(c);
        let el = self.element(Pick { screen, id });
        describe::group(&list, &|p| el.as_ref().map_or(String::new(), |e| self.value(&item::css(e, p))))
    }

    fn entries(&self) -> Vec<Entry> {
        let c = self.changes.borrow().clone();
        let new = |kind, item| Entry { kind, screens: vec![], item, property: String::new(), old: String::new(), new: String::new(), also: vec![], words: String::new() };
        let mut out: Vec<Entry> = vec![];

        for (group, p) in &c.places {
            if !self.alive(*group) {
                continue;
            }
            let place = |i: u32| {
                let at = p.new.iter().position(|x| *x == i).unwrap_or(0);
                let seen = |i: &&u32| self.element(Pick { screen: 0, id: **i }).is_some_and(|e| !matches!(e.local_name().as_str(), "script" | "style" | "template" | "noscript" | "link" | "meta"));
                let inside = self.short_name(*group);
                match (p.new[..at].iter().rfind(seen), p.new[at + 1..].iter().find(seen)) {
                    (Some(b), _) => format!("inside {inside}, right after {}", self.short_name(*b)),
                    (None, Some(a)) => format!("inside {inside}, before {}", self.short_name(*a)),
                    _ => format!("inside {inside}"),
                }
            };
            for i in p.old.iter().filter(|i| !p.new.contains(i)) {
                out.push(Entry { old: "on the page".into(), new: "deleted".into(), ..new("delete", *i) });
            }
            for i in describe::reordered(&p.old, &p.new) {
                let was = p.old.iter().position(|x| *x == i).unwrap_or(0);
                let old = was.checked_sub(1).map_or("first in its group".to_string(), |b| format!("right after {}", self.short_name(p.old[b])));
                out.push(Entry { property: "order".into(), old, new: place(i), ..new("order", i) });
            }
            for i in p.new.iter().filter(|i| !p.old.contains(i)) {
                let Some(a) = c.added.get(i) else { continue };
                if self.is_copy(a) {
                    let of = a.from.first().map_or(String::new(), |f| self.short_name(f.1));
                    out.push(Entry { property: "copy".into(), old: of, new: place(*i), ..new("duplicate", *i) });
                } else {
                    let mut html = a.html.clone();
                    if let Some(t) = c.texts.get(i) {
                        // Show the final words, not the ones it started with.
                        html = html.replace(&format!(">{}</", t.old_html), &format!(">{}</", t.new_html));
                    }
                    if let Some(url) = c.pictures.get(i).and_then(|p| p.attrs.iter().find(|a| a.name == "src")) {
                        html = html.replace(url.old.as_deref().unwrap_or("\0"), url.new.as_deref().unwrap_or(""));
                    }
                    out.push(Entry { property: match a.kind.as_str() { "pasted" => a.what.clone(), "copy" => "item".into(), k => k.into() }, old: place(*i), new: self.value(&clean(&html)), ..new("add", *i) });
                }
            }
        }
        let is_new = |i: &u32| c.added.get(i).is_some_and(|a| !self.is_copy(a));
        for (i, t) in &c.texts {
            if self.alive(*i) && !is_new(i) {
                out.push(Entry { property: "text".into(), old: self.value(&clean(&t.old_tidy)), new: self.value(&clean(&t.new_html)), ..new("text", *i) });
            }
        }
        for (i, p) in &c.pictures {
            if self.alive(*i) && !is_new(i) {
                out.push(Entry { property: "picture".into(), old: p.old_name.clone(), new: p.new_name.clone(), ..new("picture", *i) });
            }
        }
        let mut ids: Vec<u32> = c.styles.keys().map(|k| k.1).filter(|i| self.alive(*i)).collect();
        ids.sort();
        ids.dedup();
        for i in ids {
            let mut found: Vec<Entry> = vec![];
            for screen in 0..SCREENS.len() {
                for l in self.lines(screen, i, &c) {
                    let twin = found.iter_mut().find(|e| e.property == l.property && e.new == l.new && e.also == l.also && !e.screens.contains(&screen));
                    if let Some(e) = twin {
                        if e.old != l.old {
                            e.old = format!("{} ({}), {} ({})", e.old, SCREENS[e.screens[0]].0, l.old, SCREENS[screen].0);
                        }
                        e.screens.push(screen);
                        continue;
                    }
                    let kind = if l.property == "display" && l.new == "none" { "hide" } else { "style" };
                    found.push(Entry { screens: vec![screen], property: l.property, old: l.old, new: l.new, also: l.also, words: l.words, ..new(kind, i) });
                }
            }
            out.extend(found);
        }
        out
    }

    pub fn show_count(&self) {
        let n = self.entries().len();
        let notes = self.changes.borrow().comments.len();
        self.count.set(n + notes);
        self.show_marks();
    }

    /// A copy that would look different in its new place: say how it should look.
    fn look_text(&self, id: u32, a: &Added) -> Option<String> {
        if a.look.iter().all(String::is_empty) {
            return None;
        }
        let sizes = (0..SCREENS.len()).filter_map(|screen| {
            let r = item::rect(&self.element(Pick { screen, id })?);
            (r.w > 0.0).then(|| format!("{} × {} px on {}", r.w.round(), r.h.round(), SCREENS[screen].0))
        });
        let sizes: Vec<_> = sizes.collect();
        Some(format!("It must look the same as where I copied it. The CSS there doesn't all apply in the new place, so add what is missing. Size: {}.", sizes.join(", ")))
    }

    fn screens_text(&self, s: &[usize]) -> String {
        if s.is_empty() || s.len() == SCREENS.len() {
            "all screens".into()
        } else {
            s.iter().map(|i| format!("{} ({} px wide)", SCREENS[*i].0, SCREENS[*i].1.w)).collect::<Vec<_>>().join(", ")
        }
    }

    pub fn export(&self) -> (String, Json) {
        let entries = self.entries();
        let c = self.changes.borrow().clone();
        let page = self.page.borrow();
        let Some(page) = page.as_ref() else { return (String::new(), Json::Null) };
        let title = page.title.trim();
        let mut t = format!("Please make these changes to my website page \"{}\" ({}: {}", if title.is_empty() { &page.file } else { title }, if page.built.is_some() { "template" } else { "saved file" }, page.file);
        if let Some(a) = &page.address {
            t += &format!(", address: {a}");
        }
        t += ").\n";
        if let Some(o) = page.origin() {
            t += &o;
        } else {
        t += "I made them by hand on a saved copy, so find each item in the real source code first. The saved copy may have generated class names; match by the text if needed.\n";
        }
        if entries.iter().any(|e| e.screens.len() == 1) {
            t += "A change for one screen only must not affect the other one: use a media query (or the project's own breakpoints).\n";
        }
        if entries.iter().any(|e| e.property == "translate" || e.property == "left, top") {
            t += "\"Moved\" is how far I dragged an item from its normal place. Use spacing or alignment that gives the same result.\n";
        }
        t += "\n";
        let mut list = vec![];
        // Say which copy or new item a later change is about; it can't be found in the original.
        let made = |id: u32| {
            let at = |i: u32| entries.iter().position(|x| x.item == i && matches!(x.kind, "add" | "duplicate")).map(|n| n + 1);
            let copy = c.added.iter().find(|a| a.1.from.iter().any(|f| f.0 == id)).and_then(|a| at(*a.0));
            match (copy, at(id)) {
                (Some(n), _) => format!(" (the copy from change {n})"),
                (_, Some(n)) => format!(" (the new item from change {n})"),
                _ => String::new(),
            }
        };
        for (n, e) in entries.iter().enumerate() {
            let mut info = self.item_info(e.item);
            let which = made(e.item);
            if let (Json::Map(m), false) = (&mut info, which.is_empty() || matches!(e.kind, "add" | "duplicate")) {
                m.push(("made_in".into(), which.trim_matches([' ', '(', ')']).into()));
            }
            let name = self.short_name(e.item) + &which;
            let screens = self.screens_text(&e.screens);
            t += &format!("{}. ", n + 1);
            t += &match e.kind {
                "delete" => format!("Delete {name}\n"),
                "order" => format!("Move {name}\n   from: {}\n   to: {}\n", e.old, e.new),
                "duplicate" => {
                    let of = c.added.get(&e.item).and_then(|a| a.from.first()).map_or(String::new(), |f| made(f.1));
                    format!("Duplicate {}{of}\n   put the copy {}\n", e.old, e.new)
                }
                "add" => format!("Add a new {} {}\n   {}\n", e.property, e.old, e.new),
                "hide" => format!("Hide {name}\n   on: {screens}\n"),
                _ => format!("{name}\n   on: {screens}\n   {}: {} → {}\n", e.property, show(&e.old), show(&e.new)),
            };
            if !e.words.is_empty() && e.kind != "hide" {
                t += &format!("   ({})\n", e.words);
            }
            if !e.also.is_empty() {
                t += &format!("   for this to work I also set: {}\n", e.also.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("; "));
            }
            let look = c.added.get(&e.item).filter(|_| matches!(e.kind, "add" | "duplicate")).and_then(|a| self.look_text(e.item, a));
            if let Some(l) = &look {
                t += &format!("   {l}\n");
            }
            if let Some(s) = info.get("selector").maybe() {
                t += &format!("   find it: {s}\n");
            }
            t.push('\n');
            let which: Vec<usize> = if e.screens.is_empty() { (0..SCREENS.len()).collect() } else { e.screens.clone() };
            let mut one = vec![
                ("number".to_string(), (n + 1).into()),
                ("type".into(), e.kind.into()),
                ("page".into(), page.file.clone().into()),
                ("screens".into(), which.iter().map(|s| SCREENS[*s].0).collect::<Vec<_>>().into()),
                ("screen_widths".into(), which.iter().map(|s| SCREENS[*s].1.w).collect::<Vec<_>>().into()),
                ("item".into(), info),
            ];
            match e.kind {
                "add" => one.extend([("what".to_string(), e.property.clone().into()), ("place".into(), e.old.clone().into()), ("html".into(), e.new.clone().into())]),
                "duplicate" => one.extend([("copy_of".to_string(), e.old.clone().into()), ("place".into(), e.new.clone().into())]),
                _ => one.extend([("property".to_string(), if e.property.is_empty() { Json::Null } else { e.property.clone().into() }), ("old".into(), e.old.clone().into()), ("new".into(), e.new.clone().into())]),
            }
            if !e.also.is_empty() {
                one.push(("also_set".into(), Json::Map(e.also.iter().map(|(k, v)| (k.clone(), v.clone().into())).collect())));
            }
            if let Some(l) = look {
                one.push(("look".into(), l.into()));
            }
            if !e.words.is_empty() {
                one.push(("in_words".into(), e.words.clone().into()));
            }
            list.push(Json::Map(one));
        }
        let mut notes = vec![];
        if !c.comments.is_empty() {
            t += "My notes:\n";
        }
        for (n, m) in c.comments.iter().enumerate() {
            let (name, w) = (SCREENS[m.screen].0, SCREENS[m.screen].1.w);
            let alive = self.element(Pick { screen: m.screen, id: m.item }).is_some();
            let on = if alive { self.short_name(m.item) } else { "an item I deleted".into() };
            let (across, down) = ((m.across * 100.0).round(), (m.down * 100.0).round());
            t += &format!("{}. {name} ({w} px wide), on {on}, {across}% from its left and {down}% from its top:\n   {}\n", n + 1, m.text.replace('\n', "\n   "));
            notes.push(map([
                ("number", (n + 1).into()),
                ("page", page.file.clone().into()),
                ("screen", name.into()),
                ("screen_width", w.into()),
                ("item", self.item_info(m.item)),
                ("place_on_item_percent", map([("from_left", across.into()), ("from_top", down.into())])),
                ("place_on_page_px", map([("x", m.x.round().into()), ("y", m.y.round().into())])),
                ("text", m.text.clone().into()),
            ]));
        }
        let pics = self.new_pictures();
        if !pics.is_empty() {
            t += &format!("\nNew picture files (I will add them to the project, ask me if they are missing): {}\n", pics.join(", "));
        }
        let json = map([
            ("made_with", "Nudge".into()),
            ("version", 1.0.into()),
            ("page", map([("title", title.into()), ("file", page.file.clone().into()), ("address", page.address.clone().into()), ("made_from", page.built.clone().into())])),
            ("screens", Json::List(SCREENS.iter().map(|s| map([("name", s.0.into()), ("width", s.1.w.into())])).collect())),
            ("changes", Json::List(list)),
            ("notes", Json::List(notes)),
            ("new_pictures", pics.into()),
        ]);
        (t, json)
    }

    /// Names of the pictures from the computer that are used on the page now.
    fn new_pictures(&self) -> Vec<String> {
        let c = self.changes.borrow().to_json().write(false);
        self.pics.borrow().iter().filter(|p| c.contains(&p.url)).map(|p| p.name.clone()).collect()
    }

    // ---- the window with the result -------------------------------------------------------

    pub fn connect_export(&self) {
        self.click("export-open", |a| a.show_export());
        self.click("export-close", |a| a.show("export", false));
        self.click("export-copy", |a| a.copy_text());
        self.click("export-json", |a| {
            let name = if a.changed_pages().len() > 1 { "website-changes.json".into() } else { format!("{}-changes.json", a.changed_stem()) };
            a.download(&name, a.export_all().1.write(true).as_bytes(), "application/json");
            a.el("export-status").set_text_content(Some(&format!("Saved {name} in your downloads folder.")));
        });
        self.click("export-pictures", |a| {
            a.each_changed(|| {
                let names = a.new_pictures();
                for p in a.pics.borrow().iter().filter(|p| names.contains(&p.name)) {
                    a.download(&p.name, &p.data, &p.mime);
                }
            });
            a.el("export-status").set_text_content(Some("Saved the new pictures in your downloads folder. Put them in your website's project."));
        });
        for (id, screen) in [("png-computer", 0), ("png-phone", 1)] {
            self.click(id, move |a| {
                a.el("export-status").set_text_content(Some("Making the picture…"));
                let app = a.clone();
                spawn_local(async move {
                    let name = format!("{}-{}.png", app.file_stem(), SCREENS[screen].0.to_lowercase());
                    let say = match app.png(screen).await {
                        Ok(data) => {
                            app.download(&name, &data, "image/png");
                            format!("Saved {name} in your downloads folder.")
                        }
                        Err(e) => {
                            console::error_1(&e);
                            "Chrome couldn't make this picture.".into()
                        }
                    };
                    app.el("export-status").set_text_content(Some(&say));
                });
            });
        }
    }

    /// The name of the one page that was changed.
    fn changed_stem(&self) -> String {
        let mut name = self.file_stem();
        self.each_changed(|| name = self.file_stem());
        name
    }

    fn file_stem(&self) -> String {
        let file = self.page.borrow().as_ref().map_or("page".into(), |p| p.file.clone());
        let name = crate::files::name(&file);
        name.rsplit_once('.').map_or(name, |n| n.0).to_string()
    }

    fn show_export(&self) {
        self.stop_typing();
        self.close_note(true);
        self.set_tool(None);
        let (text, _) = self.export_all();
        let n = self.total();
        let pages = self.changed_pages().len();
        let where_ = if pages > 1 { format!(" on {pages} pages") } else { String::new() };
        self.el("export-title").set_text_content(Some(&match n {
            0 => "You haven't changed anything yet".to_string(),
            1 => "1 change for Claude".into(),
            n => format!("{n} changes for Claude{where_}"),
        }));
        self.el("export-text").set_text_content(Some(&text));
        for id in ["export-text", "export-how", "export-copy", "export-json"] {
            self.show(id, n > 0);
        }
        let mut pictures = false;
        self.each_changed(|| pictures |= !self.new_pictures().is_empty());
        self.show("export-pictures", pictures);
        let open = self.open.borrow();
        let of = if open.len() > 1 { format!("“\u{2068}{}\u{2069}”", open[self.current.get()].name) } else { "the page".into() };
        drop(open);
        self.el("png-title").set_text_content(Some(&format!("Save a picture of {of} (PNG)")));
        self.el("export-status").set_text_content(None);
        self.show("export", true);
        if n > 0 {
            self.copy_text();
            let _ = self.el("export-copy").focus();
        }
    }

    fn copy_text(&self) {
        let text = self.el("export-text").text_content().unwrap_or_default();
        let app = self.rc();
        spawn_local(async move {
            let ok = JsFuture::from(window().unwrap().navigator().clipboard().write_text(&text)).await.is_ok() || app.copy_old_way(&text);
            app.el("export-status").set_text_content(Some(if ok { "Copied. Paste it in Claude." } else { "Chrome didn't allow copying. Select the text below and press Ctrl + C." }));
        });
    }

    fn copy_old_way(&self, text: &str) -> bool {
        let Ok(area) = self.doc.create_element("textarea") else { return false };
        let area: HtmlTextAreaElement = area.unchecked_into();
        area.set_value(text);
        let _ = self.el("export").append_child(&area);
        area.select();
        let ok = self.doc.unchecked_ref::<HtmlDocument>().exec_command("copy").unwrap_or(false);
        area.remove();
        ok
    }

    pub fn download(&self, name: &str, data: &[u8], mime: &str) {
        let Ok(url) = crate::add::blob_url(data, mime) else { return };
        let Ok(a) = self.doc.create_element("a") else { return };
        let _ = a.set_attribute("href", &url);
        let _ = a.set_attribute("download", name);
        item::html(&a).click();
        let later = Closure::once_into_js(move || drop(Url::revoke_object_url(&url)));
        let _ = window().unwrap().set_timeout_with_callback_and_timeout_and_arguments_0(later.unchecked_ref(), 20000);
    }
}

fn show(v: &str) -> String {
    if v.is_empty() { "(empty)".into() } else { v.into() }
}

#[cfg(test)]
mod tests {
    #[test]
    fn marks_are_removed() {
        assert_eq!(super::clean("<p data-nudge=\"12\" class=\"a\">א<b data-nudge=\"3\">ב</b></p>"), "<p class=\"a\">א<b>ב</b></p>");
    }
}
