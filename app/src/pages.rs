//! Several pages open at the same time. The page being worked on lives in App; the others wait here, complete.

use crate::add::Pic;
use crate::changes::Changes;
use crate::edit::Pick;
use crate::import::{is_single, FileSet, Page};
use crate::json::{map, Json};
use crate::save::{object, read, get, write};
use crate::site::{self, Lone};
use crate::state::History;
use crate::ui::{on, App, Frame, SCREENS};
use js_sys::{futures::{spawn_local, JsFuture}, Array, Promise};
use std::collections::HashSet;
use std::mem::swap;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::*;

/// One open page. While it is the current one, everything after "variant" is in App instead.
#[derive(Default)]
pub struct Slot {
    pub key: String,
    pub name: String,
    pub file: String,
    /// The language, for a page put together from templates.
    variant: Option<String>,
    pub frames: Vec<Frame>,
    pub originals: Vec<Frame>,
    pub comparing: bool,
    page: Option<Page>,
    pick: Option<Pick>,
    changes: Changes,
    history: History,
    next: u32,
    active: usize,
    opened: HashSet<u32>,
    pics: Vec<Pic>,
    count: usize,
}

/// Something to open.
#[derive(Clone)]
pub enum Job {
    File(Rc<FileSet>, usize),
    /// A page of the website, in the language chosen now.
    Page(String),
    Template(String),
    /// From earlier work, by its key.
    Saved(String),
}

pub struct Batch {
    pub jobs: Vec<Job>,
    /// When Nudge starts: the page that was in front.
    pub front: Option<String>,
}

/// How many pages stand next to each other before a new row starts.
pub fn columns(n: usize) -> usize {
    if n <= 3 { n.max(1) } else { ((n as f64 * 1.5).sqrt().ceil() as usize).max(3) }
}

pub async fn sleep(ms: i32) {
    let p = Promise::new(&mut |ok, _| {
        let _ = window().unwrap().set_timeout_with_callback_and_timeout_and_arguments_0(ok.unchecked_ref(), ms);
    });
    let _ = JsFuture::from(p).await;
}

fn plural(n: usize) -> String {
    if n == 1 { "1 page".into() } else { format!("{n} pages") }
}

impl App {
    /// Exchange what is in App with what is kept for this page.
    fn trade(&self, i: usize) {
        let mut open = self.open.borrow_mut();
        let Some(s) = open.get_mut(i) else { return };
        swap(&mut *self.frames.borrow_mut(), &mut s.frames);
        swap(&mut *self.originals.borrow_mut(), &mut s.originals);
        swap(&mut *self.page.borrow_mut(), &mut s.page);
        swap(&mut *self.changes.borrow_mut(), &mut s.changes);
        swap(&mut *self.history.borrow_mut(), &mut s.history);
        swap(&mut *self.opened.borrow_mut(), &mut s.opened);
        swap(&mut *self.pics.borrow_mut(), &mut s.pics);
        s.comparing = self.comparing.replace(s.comparing);
        s.pick = self.pick.replace(s.pick);
        s.next = self.next.replace(s.next);
        s.active = self.active.replace(s.active);
        s.count = self.count.replace(s.count);
    }

    fn turn_to(&self, i: usize) {
        if i != self.current.get() {
            self.trade(self.current.get());
            self.trade(i);
            self.current.set(i);
        }
    }

    /// Look at another page for a moment, without showing it as the current one.
    fn with_page<R>(&self, i: usize, f: impl FnOnce() -> R) -> R {
        let now = self.current.get();
        self.turn_to(i);
        let r = f();
        self.turn_to(now);
        r
    }

    /// The screens of any open page, their originals, and if it is being compared.
    pub fn with_frames<R>(&self, i: usize, f: impl FnOnce(&[Frame], &[Frame], bool) -> R) -> Option<R> {
        if i == self.current.get() {
            return Some(f(&self.frames.borrow(), &self.originals.borrow(), self.comparing.get()));
        }
        let open = self.open.borrow();
        let s = open.get(i)?;
        Some(f(&s.frames, &s.originals, s.comparing))
    }

    /// A page is still loading, or a whole list of pages is being opened.
    fn loading(&self) -> bool {
        self.many.get() || (self.page.borrow().is_some() && self.ready.get() < SCREENS.len())
    }

    pub async fn settled(&self) {
        for _ in 0..800 {
            if self.page.borrow().is_none() || self.ready.get() >= SCREENS.len() {
                return;
            }
            sleep(20).await;
        }
    }

    /// Finish what is going on, so the page can be put aside.
    fn leave(&self) {
        self.cancel_drag();
        self.stop_typing();
        self.close_note(true);
        self.flush();
    }

    /// Make room for a page: a new place, or the place of the same page when it is already open.
    pub fn place_for(&self, page: &Page) {
        let variant = page.built.as_ref().map(|b| b.split([';', ',']).next().unwrap_or("").trim_start_matches("language ").to_string());
        let mut open = self.open.borrow_mut();
        let same = |s: &Slot| s.key == page.key || (variant.is_some() && s.variant == variant && s.file == page.file);
        let at = open.iter().position(same).unwrap_or_else(|| {
            open.push(Slot::default());
            open.len() - 1
        });
        let title = page.title.trim();
        let name = if page.built.is_some() { site::title(&page.file) } else if title.is_empty() { page.file.clone() } else { title.to_string() };
        let s = &mut open[at];
        (s.key, s.name, s.file, s.variant) = (page.key.clone(), name, page.file.clone(), variant);
        drop(open);
        self.flush();
        self.turn_to(at);
    }

    /// Work on this page now.
    pub fn go_to(&self, i: usize) {
        if i == self.current.get() || i >= self.open.borrow().len() || self.loading() {
            return;
        }
        self.leave();
        self.turn_to(i);
        self.arrive();
        self.remember_open();
    }

    /// Bring everything around the canvas up to date with the current page.
    pub fn arrive(&self) {
        self.hover.set(None);
        self.replacing.set(None);
        let (name, missing) = match self.page.borrow().as_ref() {
            Some(p) => (if p.title.trim().is_empty() { p.file.clone() } else { p.title.trim().to_string() }, p.missing.clone()),
            None => Default::default(),
        };
        self.el("page-name").set_text_content(Some(&name));
        let _ = self.list_missing(&missing);
        self.el("saved").set_text_content(Some(if self.count.get() > 0 { "Saved on this computer" } else { "" }));
        let _ = self.el("compare").set_attribute("aria-pressed", if self.comparing.get() { "true" } else { "false" });
        self.lay_out();
        self.show_open();
        self.refresh();
        self.draw();
    }

    /// A press on another page makes it the current one.
    pub fn step_onto(&self, px: f64, py: f64) {
        let v = self.view.get();
        let (x, y) = ((px - v.x) / v.zoom, (py - v.y) / v.zoom);
        let n = self.open.borrow().len();
        let hit = (0..n).find(|i| self.with_frames(*i, |mine, _, _| mine.iter().any(|f| f.holds(x, y))) == Some(true));
        if let Some(i) = hit {
            self.go_to(i);
        }
    }

    pub fn close_page(&self, i: usize) {
        if self.loading() || i >= self.open.borrow().len() {
            return;
        }
        let now = self.current.get();
        if i == now {
            self.leave();
            self.trade(i);
        }
        let gone = self.open.borrow_mut().remove(i);
        gone.frames.iter().chain(&gone.originals).for_each(Frame::remove);
        drop(gone);
        let left = self.open.borrow().len();
        if i == now {
            let next = i.min(left.saturating_sub(1));
            self.current.set(next);
            self.trade(next);
        } else if i < now {
            self.current.set(now - 1);
        }
        self.remember_open();
        self.arrive();
        if left == 0 {
            self.set_tool(None);
            for id in ["work", "close-start", "toast", "missing"] {
                self.show(id, false);
            }
            let _ = self.doc.body().unwrap().class_list().remove_1("working");
            self.show("message", false);
            self.show_recent();
            self.rc().show_site();
            self.show("start", true);
        } else {
            self.look();
        }
    }

    /// The list of open pages, shown when there is more than one.
    pub fn show_open(&self) {
        let open = self.open.borrow();
        self.show("open-pages", open.len() > 1);
        self.el("open-title").set_text_content(Some(&format!("Pages ({})", open.len())));
        let list = self.el("open-list");
        list.set_text_content(None);
        for (i, s) in open.iter().enumerate() {
            let twins: Vec<&Slot> = open.iter().filter(|o| o.name == s.name).collect();
            let more = match &s.variant {
                _ if twins.len() < 2 => None,
                Some(l) if twins.iter().filter(|o| o.file == s.file).count() > 1 => Some(site::lang_name(l).to_string()),
                _ => Some(s.file.trim_start_matches("templates/").to_string()),
            };
            let row = self.doc.create_element("div").unwrap();
            row.set_class_name("open-page");
            row.set_inner_html("<button><b dir=\"auto\"></b><span></span><i></i></button><button class=\"close\"><svg viewBox=\"0 0 20 20\" aria-hidden=\"true\"><path d=\"m5.5 5.5 9 9M14.5 5.5l-9 9\"/></svg></button>");
            let (go, close) = (row.first_element_child().unwrap(), row.last_element_child().unwrap());
            go.first_element_child().unwrap().set_text_content(Some(&s.name));
            go.children().item(1).unwrap().set_text_content(more.as_deref());
            let _ = go.set_attribute("title", &s.file);
            let _ = close.set_attribute("aria-label", &format!("Close {}", s.name));
            let _ = close.set_attribute("title", "Close this page. Your changes stay saved.");
            if i == self.current.get() {
                let _ = go.set_attribute("aria-current", "page");
            }
            let app = self.rc();
            on::<Event>(&go, "click", move |_| {
                app.go_to(i);
                app.focus_page();
            });
            let app = self.rc();
            on::<Event>(&close, "click", move |_| app.close_page(i));
            let _ = list.append_child(&row);
        }
        drop(open);
        self.show_marks();
        if let Some(row) = list.children().item(self.current.get() as u32) {
            // Only the list itself scrolls.
            let row: HtmlElement = row.unchecked_into();
            let (top, h) = (row.offset_top(), list.client_height());
            if top < list.scroll_top() || top + row.offset_height() > list.scroll_top() + h {
                list.set_scroll_top(top - h / 2);
            }
        }
    }

    fn count_of(&self, i: usize) -> usize {
        if i == self.current.get() { self.count.get() } else { self.open.borrow().get(i).map_or(0, |s| s.count) }
    }

    /// The number of changes, for each page and together.
    pub fn show_marks(&self) {
        let rows = self.el("open-list").children();
        let n = self.open.borrow().len();
        for i in 0..n {
            let c = self.count_of(i);
            if let Some(mark) = rows.item(i as u32).and_then(|r| r.query_selector("i").ok()?) {
                mark.set_text_content(Some(&if c > 0 { c.to_string() } else { String::new() }));
                let _ = mark.set_attribute("title", if c == 1 { "1 change" } else { "Changes" });
            }
        }
        let all = self.total();
        self.el("count").set_text_content(Some(&all.to_string()));
        self.show("count", all > 0);
    }

    pub fn total(&self) -> usize {
        (0..self.open.borrow().len().max(1)).map(|i| self.count_of(i)).sum()
    }

    pub fn changed_pages(&self) -> Vec<usize> {
        (0..self.open.borrow().len()).filter(|i| self.count_of(*i) > 0).collect()
    }

    /// The list for Claude, for every open page that was changed.
    pub fn export_all(&self) -> (String, Json) {
        let pages = self.changed_pages();
        match pages[..] {
            [] => return self.export(),
            [one] => return self.with_page(one, || self.export()),
            _ => {}
        }
        let n = pages.len();
        let mut t = format!("I changed {n} pages of my website by hand. Each page has its own list below, with its own numbers; please do all of them. When the same change to a shared part (such as the header) is in more than one list, make it once.\n");
        let mut list = vec![];
        for (k, i) in pages.into_iter().enumerate() {
            let (text, json) = self.with_page(i, || self.export());
            let name = self.open.borrow()[i].name.clone();
            t += &format!("\n===== Page {} of {n}: {name} =====\n\n{}\n", k + 1, text.trim_end());
            list.push(match json {
                Json::Map(m) => Json::Map(m.into_iter().filter(|x| x.0 != "made_with" && x.0 != "version").collect()),
                other => other,
            });
        }
        (t, map([("made_with", "Nudge".into()), ("version", 1.0.into()), ("pages", Json::List(list))]))
    }

    /// Do something with every open page that was changed.
    pub fn each_changed(&self, mut f: impl FnMut()) {
        for i in self.changed_pages() {
            self.with_page(i, &mut f);
        }
    }

    // ---- remembering which pages are open ----------------------------------------------------

    pub fn remember_open(&self) {
        if self.many.get() {
            return;
        }
        let open = self.open.borrow();
        let keys: Array = open.iter().map(|s| JsValue::from(&s.key)).collect();
        let front = open.get(self.current.get()).map_or(JsValue::NULL, |s| (&s.key).into());
        let value = object(&[("keys", keys.into()), ("front", front)]);
        spawn_local(async move {
            let _ = write(vec![("site", "open".into(), value)]).await;
        });
    }

    /// The pages that were open last time. None when Nudge never kept such a list.
    pub async fn last_open(&self) -> Option<Batch> {
        let v = read("site", "open").await.ok()?;
        let keys = get(&v, "keys").dyn_into::<Array>().ok()?;
        let jobs = keys.iter().filter_map(|k| JsValue::from(k).as_string()).map(Job::Saved).collect();
        Some(Batch { jobs, front: Some(get(&v, "front").as_string().unwrap_or_default()) })
    }

    // ---- opening -------------------------------------------------------------------------------

    /// Open one or more pages, one after the other, next to the pages that are open already.
    pub fn open_jobs(&self, batch: Batch) {
        self.queue.borrow_mut().push_back(batch);
        if self.running.replace(true) {
            return;
        }
        let app = self.rc();
        spawn_local(async move {
            loop {
                let next = app.queue.borrow_mut().pop_front();
                let Some(b) = next else { break };
                app.run(b).await;
            }
            app.running.set(false);
        });
    }

    async fn run(self: &Rc<Self>, b: Batch) {
        let n = b.jobs.len();
        let many = n > 1;
        self.settled().await;
        self.leave();
        if many {
            self.many.set(true);
            self.stop.set(false);
            self.back.set(0);
            self.show("loading", true);
            let _ = self.el("loading-stop").focus();
        }
        let mut first = None;
        let (mut opened, mut failed) = (0, vec![]);
        for (i, job) in b.jobs.iter().enumerate() {
            if many {
                if self.stop.get() {
                    break;
                }
                self.el("loading-text").set_text_content(Some(&format!("Opening page {} of {n}…", i + 1)));
                let bar = self.el("loading-bar");
                let _ = bar.set_attribute("max", &n.to_string());
                let _ = bar.set_attribute("value", &i.to_string());
            }
            match self.open_one(job).await {
                Ok(true) => {
                    self.settled().await;
                    opened += 1;
                    first.get_or_insert(self.open.borrow()[self.current.get()].key.clone());
                }
                Ok(false) => break, // A question is on the screen now.
                Err((name, why)) if many => {
                    console::warn_1(&format!("{name}: {why}").into());
                    failed.push(name);
                }
                Err((_, why)) => self.say(&why),
            }
        }
        if many {
            self.many.set(false);
            self.show("loading", false);
            if opened > 0 {
                let front = b.front.clone().filter(|f| !f.is_empty()).or(first);
                let at = self.open.borrow().iter().position(|s| Some(&s.key) == front.as_ref());
                if let Some(at) = at {
                    self.go_to(at);
                }
                if b.front.is_some() { self.focus_page() } else { self.fit() }
                let _ = self.stage.focus();
            }
            if !failed.is_empty() {
                let text = format!("{} couldn't be opened: {}.", plural(failed.len()), failed.join(", "));
                if opened > 0 { self.toast(&text, false) } else { self.say(&text) }
            } else if self.back.get() > 0 && b.front.is_none() {
                self.toast(&format!("Your earlier changes to {} are back.", plural(self.back.get())), false);
            }
        }
        if opened > 0 {
            self.remember_open();
            self.show_open();
        }
    }

    /// Ok(false): it can't open before the person does something, which is explained on the screen.
    async fn open_one(self: &Rc<Self>, job: &Job) -> Result<bool, (String, String)> {
        const HOW: &str = "Nudge couldn't open this page. Save it again in Chrome as “Webpage, Single File” and retry.";
        let mut job = job.clone();
        if !self.many.get() {
            self.busy(if matches!(job, Job::Page(_) | Job::Template(_)) { "Putting the page together…" } else { "Opening the page…" });
        }
        loop {
            let name = match &job {
                Job::File(set, i) => set.paths[*i].clone(),
                Job::Page(n) | Job::Template(n) => n.clone(),
                Job::Saved(k) => k.split('|').next().unwrap_or("").to_string(),
            };
            let bad = |e: JsValue, why: &str| {
                console::error_1(&e);
                (name.clone(), why.to_string())
            };
            match job {
                Job::File(set, i) => {
                    // Its own copy of the list, so every page knows which files it uses itself.
                    let work = async {
                        let (set, i) = if is_single(&set.paths[i]) { (set.unpack(i).await?, 0) } else { (set.fork(), i) };
                        let text = if set.is_template(i).await? { Some(set.text(i).await?) } else { None };
                        Ok::<_, JsValue>((set, i, text))
                    };
                    let (set, i, text) = work.await.map_err(|e| bad(e, HOW))?;
                    let Some(text) = text else {
                        self.open_set(Rc::new(set), i).await.map_err(|e| bad(e, HOW))?;
                        return Ok(true);
                    };
                    match self.find_lone(Lone { name: set.paths[i].clone(), text }).await {
                        Some(t) => job = Job::Template(t),
                        None => return Ok(false),
                    }
                }
                Job::Page(n) => job = Job::Template(self.in_language(n)),
                Job::Template(n) => {
                    let (set, i) = self.make_page(&n).map_err(|e| {
                        console::error_1(&e.as_str().into());
                        (n.clone(), format!("Nudge couldn't put this page together ({e}). Open it in Chrome as a visitor and save it with Ctrl + S as “Webpage, Single File” instead."))
                    })?;
                    self.open_set(Rc::new(set), i).await.map_err(|e| bad(e, HOW))?;
                    return Ok(true);
                }
                Job::Saved(k) => {
                    self.open_kept(&k).await.map_err(|e| bad(e, "Nudge couldn't open this saved page. Choose its folder again."))?;
                    return Ok(true);
                }
            }
        }
    }

    // ---- choosing ------------------------------------------------------------------------------

    /// The list to choose from: press one, tick some, or take all.
    pub fn show_offers(&self, rows: Vec<(String, String, Job)>) {
        let box_ = self.el("pages");
        let same = rows.len() == self.offers.borrow().len();
        let ticked = if same { self.ticked() } else { vec![] };
        box_.set_text_content(None);
        let mut jobs = vec![];
        for (i, (name, more, job)) in rows.into_iter().enumerate() {
            let row = self.doc.create_element("div").unwrap();
            row.set_inner_html("<label><input type=\"checkbox\"></label><button dir=\"auto\"><b></b><span></span></button>");
            let tick: HtmlInputElement = row.query_selector("input").unwrap().unwrap().unchecked_into();
            let _ = tick.set_attribute("aria-label", &format!("Choose {name}"));
            tick.set_checked(ticked.contains(&i));
            let b = row.last_element_child().unwrap();
            b.first_element_child().unwrap().set_text_content(Some(&name));
            b.last_element_child().unwrap().set_text_content(Some(&more));
            let (app, j) = (self.rc(), job.clone());
            on::<Event>(&b, "click", move |_| app.open_jobs(Batch { jobs: vec![j.clone()], front: None }));
            let app = self.rc();
            on::<Event>(&tick, "change", move |_| app.show_choice());
            let _ = box_.append_child(&row);
            jobs.push(job);
        }
        *self.offers.borrow_mut() = jobs;
        self.show_choice();
    }

    fn offered(&self, want: impl Fn(&HtmlElement) -> bool) -> Vec<usize> {
        let rows = self.el("pages").children();
        (0..rows.length()).filter(|i| rows.item(*i).is_some_and(|r| want(r.unchecked_ref()))).map(|i| i as usize).collect()
    }

    fn ticked(&self) -> Vec<usize> {
        self.offered(|r| r.query_selector("input:checked").ok().flatten().is_some())
    }

    /// The two buttons above the list say exactly what they will open.
    pub fn show_choice(&self) {
        let (seen, ticked) = (self.offered(|r| !r.has_attribute("hidden")).len(), self.ticked().len());
        let all = seen == self.offers.borrow().len();
        self.show("open-many", self.offers.borrow().len() > 1);
        let (a, b): (HtmlButtonElement, HtmlButtonElement) = (self.el("open-all").unchecked_into(), self.el("open-ticked").unchecked_into());
        a.set_text_content(Some(&if all { format!("Open all {seen} pages") } else { format!("Open {} found", plural(seen)) }));
        a.set_disabled(seen == 0);
        b.set_text_content(Some(&if ticked == 0 { "Open ticked pages".into() } else { format!("Open the {ticked} ticked page{}", if ticked == 1 { "" } else { "s" }) }));
        b.set_disabled(ticked == 0);
    }

    pub fn connect_pages(&self) {
        self.click("open-all", |a| a.open_offers(a.offered(|r| !r.has_attribute("hidden"))));
        self.click("open-ticked", |a| a.open_offers(a.ticked()));
        self.click("loading-stop", |a| {
            a.stop.set(true);
            a.el("loading-text").set_text_content(Some("Stopping after this page…"));
        });
        self.click("close-all", |a| {
            if a.loading() {
                return;
            }
            // From the last one, so the others keep their numbers.
            let n = a.open.borrow().len();
            for i in (0..n).rev() {
                a.close_page(i);
            }
        });
    }

    fn open_offers(&self, which: Vec<usize>) {
        let jobs: Vec<Job> = which.iter().filter_map(|i| self.offers.borrow().get(*i).cloned()).collect();
        if !jobs.is_empty() {
            self.open_jobs(Batch { jobs, front: None });
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rows_of_pages() {
        let c: Vec<usize> = [0, 1, 2, 3, 4, 6, 35].into_iter().map(super::columns).collect();
        assert_eq!(c, [1, 1, 2, 3, 3, 3, 8]);
    }
}
