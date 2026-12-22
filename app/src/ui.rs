//! The screen: buttons, canvas, opening files.

use crate::css::Viewport;
use crate::add::{Pic, Tool};
use crate::changes::{Changes, Comment};
use crate::edit::{Act, Pick, Typing};
use crate::import::{is_single, FileSet, Missing, Page, Source, OWN};
use crate::json::Json;
use crate::layers::Row;
use crate::snap::Guide;
use crate::site::{Known, Lone, Site};
use crate::state::History;
use crate::{sample, view::View};
use js_sys::{futures::spawn_local, Reflect};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use web_sys::*;

const GAP: f64 = 120.0;
pub const SCREENS: [(&str, Viewport); 2] =
    [("Computer", Viewport { w: 1280.0, h: 800.0 }), ("Phone", Viewport { w: 390.0, h: 844.0 })];

pub struct Frame {
    pub vp: Viewport,
    pub x: Cell<f64>,
    pub height: Cell<f64>,
    holder: HtmlElement,
    label: HtmlElement,
    pub iframe: HtmlIFrameElement,
    /// Deleted items, kept so undo can bring them back.
    pub shelf: RefCell<HashMap<u32, Element>>,
    /// The spaces between the items of each group that was rearranged.
    pub gaps: RefCell<HashMap<u32, Vec<Vec<Node>>>>,
}

pub struct App {
    me: Weak<App>,
    pub doc: Document,
    pub stage: HtmlElement,
    world: HtmlElement,
    pub view: Cell<View>,
    /// True until the person moves the canvas, so resizing the window can fit it again.
    fitted: Cell<bool>,
    pub frames: RefCell<Vec<Frame>>,
    /// The untouched page, shown next to each screen by "Before / after".
    originals: RefCell<Vec<Frame>>,
    comparing: Cell<bool>,
    pub page: RefCell<Option<Page>>,
    pub files: RefCell<Option<Rc<FileSet>>>,
    pub pick: Cell<Option<Pick>>,
    pub hover: Cell<Option<Pick>>,
    pub act: RefCell<Act>,
    pub guides: RefCell<Vec<Guide>>,
    pub typing: RefCell<Option<Typing>>,
    pub changes: RefCell<Changes>,
    pub history: RefCell<History>,
    /// Saved work, waiting until both screens are loaded.
    pending: RefCell<Option<Json>>,
    ready: Cell<usize>,
    /// The last number given to a new item.
    pub next: Cell<u32>,
    /// The screen the layers list is about.
    pub active: Cell<usize>,
    /// The side panel changes both screens at once.
    pub both: Cell<bool>,
    pub opened: RefCell<HashSet<u32>>,
    pub rows: RefCell<Vec<Row>>,
    pub row_drag: Cell<Option<(u32, f64, Option<u32>)>>,
    pub tool: RefCell<Option<Tool>>,
    pub replacing: Cell<Option<Pick>>,
    pub pics: RefCell<Vec<Pic>>,
    pub note: RefCell<Option<Comment>>,
    pub count: Cell<usize>,
    /// Zero when everything is saved.
    pub unsaved: Cell<u32>,
    toasts: Cell<u32>,
    /// The space bar is held: dragging moves the canvas, whatever is under the mouse.
    pub space: Cell<bool>,
    /// Counts "something is over the window" events, to know when dragging has really stopped.
    drags: Cell<u32>,
    /// The website folder that was chosen, and what was read from it.
    pub site: RefCell<Option<(Rc<Site>, Rc<Known>)>>,
    pub lang: RefCell<String>,
    pub light: Cell<bool>,
    /// A page that opens as soon as its website's folder is chosen.
    pub waiting: RefCell<Option<Lone>>,
}

pub fn on<E: JsCast + 'static>(target: &EventTarget, name: &str, f: impl FnMut(E) + 'static) {
    let mut f = f;
    let c = Closure::<dyn FnMut(Event)>::new(move |e: Event| f(e.unchecked_into()));
    // "passive: false" lets us stop Chrome from zooming its own window.
    let options = AddEventListenerOptions::new();
    options.set_passive(false);
    let _ = target.add_event_listener_with_callback_and_add_event_listener_options(name, c.as_ref().unchecked_ref(), &options);
    c.forget();
}

pub fn start() {
    let doc = window().unwrap().document().unwrap();
    let get = |id: &str| doc.get_element_by_id(id).unwrap().unchecked_into::<HtmlElement>();
    let app = Rc::new_cyclic(|me| App {
        me: me.clone(),
        stage: get("stage"),
        world: get("world"),
        doc: doc.clone(),
        view: Cell::new(View { x: 0.0, y: 0.0, zoom: 1.0 }),
        fitted: Cell::new(true),
        frames: RefCell::default(),
        originals: RefCell::default(),
        comparing: Cell::new(false),
        page: RefCell::default(),
        files: RefCell::default(),
        pick: Cell::new(None),
        hover: Cell::new(None),
        act: RefCell::default(),
        guides: RefCell::default(),
        typing: RefCell::default(),
        changes: RefCell::default(),
        history: RefCell::default(),
        pending: RefCell::default(),
        ready: Cell::new(0),
        next: Cell::new(0),
        active: Cell::new(0),
        both: Cell::new(false),
        opened: RefCell::default(),
        rows: RefCell::default(),
        row_drag: Cell::new(None),
        tool: RefCell::default(),
        replacing: Cell::new(None),
        pics: RefCell::default(),
        note: RefCell::default(),
        count: Cell::new(0),
        unsaved: Cell::new(0),
        toasts: Cell::new(0),
        space: Cell::new(false),
        drags: Cell::new(0),
        site: RefCell::default(),
        lang: RefCell::default(),
        light: Cell::new(false),
        waiting: RefCell::default(),
    });
    app.connect_buttons();
    app.connect_canvas();
    app.connect_drop();
    app.connect_layers();
    app.connect_panel();
    app.connect_add();
    app.connect_export();
    app.open_last();
}

impl App {
    pub fn rc(&self) -> Rc<App> {
        self.me.upgrade().unwrap()
    }

    /// A short message at the bottom. With "again" it offers to start over.
    pub fn toast(&self, text: &str, again: bool) {
        self.el("toast-text").set_text_content(Some(text));
        self.show("toast-again", again);
        self.show("toast", true);
        self.toasts.set(self.toasts.get() + 1);
        let (app, seen) = (self.rc(), self.toasts.get());
        let later = Closure::once_into_js(move || {
            if app.toasts.get() == seen {
                app.show("toast", false);
            }
        });
        let _ = window().unwrap().set_timeout_with_callback_and_timeout_and_arguments_0(later.unchecked_ref(), 12000);
    }

    pub fn el(&self, id: &str) -> HtmlElement {
        self.doc.get_element_by_id(id).unwrap().unchecked_into()
    }

    pub fn show(&self, id: &str, on: bool) {
        self.el(id).set_hidden(!on);
    }

    pub fn click(&self, id: &str, f: impl Fn(&Rc<App>) + 'static) {
        let app = self.rc();
        on::<Event>(&self.el(id), "click", move |_| f(&app));
    }

    fn connect_buttons(self: &Rc<Self>) {
        self.click("open", |a| {
            a.stop_typing();
            a.close_note(true);
            a.show_recent();
            a.show_site();
            a.show("message", false);
            a.show("start", true);
        });
        self.click("undo", |a| a.undo(true));
        self.click("redo", |a| a.undo(false));
        self.click("compare", |a| a.compare(!a.comparing.get()));
        self.click("prompt-cancel", |a| a.set_tool(None));
        self.click("toast-close", |a| a.show("toast", false));
        self.click("toast-again", |a| {
            a.show("toast", false);
            a.pick.set(None);
            a.apply(Changes::default());
            a.done("");
        });
        self.click("close-start", |a| a.show("start", false));
        self.click("choose-folder", |a| a.el("folder").click());
        let buttons = self.doc.query_selector_all(".theme").unwrap();
        for i in 0..buttons.length() {
            let app = self.clone();
            on::<Event>(&buttons.item(i).unwrap(), "click", move |_| {
                let root = app.doc.document_element().unwrap();
                let theme = if root.get_attribute("data-theme").as_deref() == Some("dark") { "light" } else { "dark" };
                let _ = root.set_attribute("data-theme", theme);
                if let Ok(Some(s)) = window().unwrap().local_storage() {
                    let _ = s.set_item("nudge-theme", theme);
                }
            });
        }
        self.click("site-again", |a| a.el("folder").click());
        let app = self.clone();
        on::<Event>(&self.el("page-search"), "input", move |_| app.search_pages());
        self.click("choose-files", |a| a.el("files").click());
        self.click("try-sample", |a| a.take_files(sample::files()));
        self.click("zoom-in", |a| a.zoom_middle(a.view.get().step(true)));
        self.click("zoom-out", |a| a.zoom_middle(a.view.get().step(false)));
        self.click("zoom-real", |a| a.zoom_middle(1.0));
        self.click("fit", |a| a.fit());
        self.click("go-out", |a| a.go_out());
        self.click("go-inside", |a| a.go_inside());
        self.click("edit-text", |a| a.start_typing(None));
        self.click("done", |a| a.stop_typing());
        self.click("missing-button", |a| {
            let hidden = a.el("missing").has_attribute("hidden");
            a.show("missing", hidden);
        });
        self.click("missing-close", |a| a.show("missing", false));
        for id in ["folder", "files"] {
            let app = self.clone();
            on::<Event>(&self.el(id), "change", move |_| {
                let input: HtmlInputElement = app.el(id).unchecked_into();
                let list = input.files().map_or(vec![], |l| (0..l.length()).filter_map(|i| l.item(i)).collect::<Vec<File>>());
                let named = list
                    .into_iter()
                    .map(|f| {
                        let path = Reflect::get(&f, &"webkitRelativePath".into()).ok().and_then(|p| p.as_string()).filter(|p| !p.is_empty());
                        (path.unwrap_or_else(|| f.name()), Source::File(f))
                    })
                    .collect::<Vec<_>>();
                input.set_value("");
                app.set_dropping(false);
                if !named.is_empty() {
                    app.take_files(named);
                }
            });
        }
        let app = self.clone();
        on::<KeyboardEvent>(&self.doc, "keydown", move |e| {
            let open = |id: &str| !app.el(id).has_attribute("hidden");
            let start_open = open("start");
            if e.key() == "Escape" {
                if app.tool.borrow().is_some() {
                    return app.set_tool(None);
                }
                if start_open || open("missing") || open("export") {
                    app.show("missing", false);
                    app.show("export", false);
                    if app.page.borrow().is_some() {
                        app.show("start", false);
                    }
                    return;
                }
            }
            if start_open || open("export") || app.page.borrow().is_none() {
                return;
            }
            let tag = e.target().and_then(|t| t.dyn_into::<Element>().ok()).map_or(String::new(), |t| t.local_name());
            let field = matches!(tag.as_str(), "input" | "select" | "textarea");
            let command = e.ctrl_key() || e.meta_key();
            if command && !e.alt_key() {
                let done = match e.key().to_lowercase().as_str() {
                    "z" | "ז" => Some(app.undo(!e.shift_key())),
                    "y" | "ט" => Some(app.undo(false)),
                    "d" | "ג" if !field => Some(app.duplicate()),
                    _ => None,
                };
                if done.is_some() {
                    return e.prevent_default();
                }
            }
            if field && e.key() == "Escape" {
                let _ = app.stage.focus();
            }
            // Keys for the canvas, unless something in a panel needs them.
            let on_button = tag == "button" && matches!(e.key().as_str(), " " | "Enter");
            if !field && !command && !e.alt_key() && !on_button {
                if e.key() == " " {
                    app.space.set(true);
                    let _ = app.stage.class_list().add_1("hand");
                    e.prevent_default();
                } else if app.key(&e) {
                    e.prevent_default();
                }
            }
            if e.ctrl_key() || e.meta_key() {
                match e.key().as_str() {
                    "+" | "=" => app.zoom_middle(app.view.get().step(true)),
                    "-" => app.zoom_middle(app.view.get().step(false)),
                    "0" => app.fit(),
                    _ => return,
                }
                e.prevent_default();
            }
        });
    }

    fn connect_canvas(self: &Rc<Self>) {
        let app = self.clone();
        on::<KeyboardEvent>(&self.doc, "keyup", move |e| {
            if e.key() == " " {
                app.space.set(false);
                let _ = app.stage.class_list().remove_1("hand");
            }
        });
        // Chrome asks before closing only while the last change is still being saved.
        let app = self.clone();
        on::<Event>(&window().unwrap(), "beforeunload", move |e| {
            if app.unsaved.get() != 0 || app.typing.borrow().is_some() || app.note.borrow().is_some() {
                e.prevent_default();
            }
        });
        let app = self.clone();
        on::<WheelEvent>(&self.stage, "wheel", move |e| {
            e.prevent_default();
            let (px, py) = app.point(&e);
            app.wheel(&e, px, py);
        });
        let app = self.clone();
        on::<PointerEvent>(&self.stage, "pointerdown", move |e| {
            let target = e.target().and_then(|t| t.dyn_into::<Element>().ok());
            let near = |s: &str| target.as_ref().and_then(|t| t.closest(s).ok().flatten());
            if e.button() > 1 || near("#tools, #note").is_some() || app.frames.borrow().is_empty() {
                return;
            }
            if let Some(note) = near(".pin").and_then(|p| app.note_with(p.get_attribute("data-note")?.parse().ok()?)) {
                e.prevent_default();
                return app.open_note(note);
            }
            app.close_note(true);
            e.prevent_default();
            let _ = app.stage.focus();
            let _ = app.stage.set_pointer_capture(e.pointer_id());
            app.press(&e);
        });
        let app = self.clone();
        on::<PointerEvent>(&self.stage, "pointermove", move |e| {
            app.drag_to(&e);
            let _ = app.stage.class_list().toggle_with_force("dragging", matches!(*app.act.borrow(), Act::Pan { .. }));
        });
        let app = self.clone();
        on::<PointerEvent>(&self.stage, "pointerup", move |e| {
            app.release(&e);
            let _ = app.stage.class_list().remove_1("dragging");
        });
        let app = self.clone();
        on::<PointerEvent>(&self.stage, "pointercancel", move |_| {
            app.cancel_drag();
        });
        let app = self.clone();
        on::<PointerEvent>(&self.stage, "pointerleave", move |_| {
            app.hover.set(None);
            app.show("spot", false);
            app.draw();
        });
        // Notes can also be opened from the keyboard.
        let app = self.clone();
        on::<MouseEvent>(&self.el("pins"), "click", move |e| {
            let id = e.target().and_then(|t| t.dyn_into::<Element>().ok()).and_then(|t| t.get_attribute("data-note")?.parse().ok());
            if let Some(note) = id.and_then(|i| app.note_with(i)).filter(|_| e.detail() == 0) {
                app.open_note(note);
            }
        });
        let app = self.clone();
        on::<MouseEvent>(&self.stage, "dblclick", move |e| {
            let on_tools = e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t| t.closest("#tools, #note, .pin").ok().flatten().is_some());
            if !on_tools {
                let (px, py) = app.point(&e);
                app.double_click_at(px, py);
            }
        });
        // Typing makes Chrome scroll to the cursor. The canvas has its own way to move, so undo that.
        let app = self.clone();
        on::<Event>(&self.stage, "scroll", move |_| {
            app.stage.set_scroll_left(0);
            app.stage.set_scroll_top(0);
        });
        let app = self.clone();
        on::<Event>(&window().unwrap(), "resize", move |_| {
            if app.fitted.get() {
                app.fit();
            } else {
                app.draw();
            }
        });
    }

    /// While a folder is dragged over the window, the (invisible) folder picker covers it, so Chrome
    /// itself reads the folder. Reading it from code is refused when Nudge is a plain file.
    fn connect_drop(self: &Rc<Self>) {
        // A folder is one item without a file type.
        let one_folder = |e: &DragEvent| {
            let items = e.data_transfer().map(|d| d.items());
            items.is_some_and(|i| i.length() == 1 && i.get(0).is_some_and(|x| x.kind() == "file" && x.type_().is_empty()))
        };
        for name in ["dragenter", "dragover"] {
            let app = self.clone();
            on::<DragEvent>(&self.doc, name, move |e| {
                app.drags.set(app.drags.get().wrapping_add(1));
                app.set_dropping(true);
                let on_picker = e.target() == Some(app.el("folder").into());
                // Saying "I'll handle it" here would keep the folder from reaching the picker.
                if !(on_picker && one_folder(&e)) {
                    e.prevent_default();
                }
            });
        }
        let app = self.clone();
        // Chrome also sends this just before a drop, so the picker must stay a moment longer.
        on::<DragEvent>(&self.doc, "dragleave", move |_| app.hide_picker_soon());
        let app = self.clone();
        on::<DragEvent>(&self.doc, "drop", move |e| {
            let items = e.data_transfer().map(|d| d.items());
            let folders = items.map_or(0, |items| {
                (0..items.length()).filter_map(|i| items.get(i)?.webkit_get_as_entry().ok()?).filter(|x| x.is_directory()).count()
            });
            if folders == 1 && one_folder(&e) && e.target() == Some(app.el("folder").into()) {
                app.hide_picker_soon(); // Chrome now gives the folder to the picker.
                return;
            }
            e.prevent_default();
            app.set_dropping(false);
            let Some(data) = e.data_transfer() else { return };
            let list = data.files().map_or(vec![], |l| (0..l.length()).filter_map(|i| l.item(i)).collect::<Vec<File>>());
            if folders > 0 || list.is_empty() {
                app.say("Put the page and its files in one folder, then drop that folder here.");
            } else {
                app.take_files(list.into_iter().map(|f| (f.name(), Source::File(f))).collect());
            }
        });
    }

    fn hide_picker_soon(self: &Rc<Self>) {
        let (app, seen) = (self.clone(), self.drags.get());
        let later = Closure::once_into_js(move || {
            if app.drags.get() == seen {
                app.set_dropping(false);
            }
        });
        let _ = window().unwrap().set_timeout_with_callback_and_timeout_and_arguments_0(later.unchecked_ref(), 300);
    }

    fn set_dropping(&self, on: bool) {
        let _ = self.doc.body().unwrap().class_list().toggle_with_force("dropping", on);
    }

    pub fn page_doc(&self, screen: usize) -> Option<Document> {
        self.frames.borrow().get(screen)?.iframe.content_document()
    }

    pub fn wheel(&self, e: &WheelEvent, px: f64, py: f64) {
        let unit = match e.delta_mode() {
            1 => 16.0,
            2 => 400.0,
            _ => 1.0,
        };
        let (dx, dy) = (e.delta_x() * unit, e.delta_y() * unit);
        let mut v = self.view.get();
        if e.ctrl_key() || e.meta_key() {
            // Mouse wheels send big jumps and touchpads tiny ones; this keeps both smooth.
            v = v.zoom_at(px, py, v.zoom * (-dy.clamp(-60.0, 60.0) * 0.005).exp());
        } else if e.shift_key() && dx == 0.0 {
            v.x -= dy;
        } else {
            v.x -= dx;
            v.y -= dy;
        }
        self.move_to(v);
    }

    pub fn point(&self, e: &MouseEvent) -> (f64, f64) {
        let r = self.stage.get_bounding_client_rect();
        (e.client_x() as f64 - r.left(), e.client_y() as f64 - r.top())
    }

    pub fn stage_size(&self) -> (f64, f64) {
        (self.stage.client_width() as f64, self.stage.client_height() as f64)
    }

    fn content_size(&self) -> (f64, f64) {
        let size = |(w, h), f: &Frame| (f64::max(w, f.x.get() + f.vp.w), f64::max(h, f.height.get()));
        let mine = self.frames.borrow().iter().fold((1.0, 1.0), size);
        if self.comparing.get() { self.originals.borrow().iter().fold(mine, size) } else { mine }
    }

    fn zoom_middle(&self, zoom: f64) {
        let (w, h) = self.stage_size();
        self.move_to(self.view.get().zoom_at(w / 2.0, h / 2.0, zoom));
    }

    pub fn fit(&self) {
        self.view.set(View::fit(self.stage_size().0, self.content_size().0));
        self.fitted.set(true);
        self.draw();
    }

    pub fn move_to(&self, v: View) {
        self.fitted.set(false);
        self.view.set(v.keep_visible(self.stage_size(), self.content_size()));
        self.draw();
    }

    pub fn draw(&self) {
        let v = self.view.get();
        let style = self.world.style();
        let _ = style.set_property("transform", &format!("translate({}px,{}px) scale({})", v.x, v.y, v.zoom));
        let _ = style.set_property("--line", &format!("{}px", 1.0 / v.zoom));
        self.el("zoom-real").set_text_content(Some(&format!("{}%", (v.zoom * 100.0).round())));
        let (mine, others) = (self.frames.borrow(), self.originals.borrow());
        for f in mine.iter().chain(others.iter()) {
            // Labels stay the same size on screen at every zoom.
            let s = f.label.style();
            let _ = s.set_property("transform", &format!("translate({}px,{}px)", v.x + f.x.get() * v.zoom, v.y - 28.0));
            let _ = s.set_property("max-width", &format!("{}px", (f.vp.w * v.zoom).max(56.0)));
        }
        drop((mine, others));
        self.draw_marks();
        self.move_pins();
    }

    pub fn busy(&self, text: &str) {
        self.el("message").set_text_content(Some(text));
        self.show("message", true);
        let _ = self.el("message").class_list().remove_1("problem");
    }

    pub fn say(&self, text: &str) {
        self.busy(text);
        let _ = self.el("message").class_list().add_1("problem");
        self.show("start", true);
    }

    fn take_files(self: &Rc<Self>, list: Vec<(String, Source)>) {
        if let Some(site) = Site::from(&list) {
            return self.take_site(site);
        }
        let set = Rc::new(FileSet::new(list));
        let pages = set.pages();
        *self.files.borrow_mut() = Some(set.clone());
        let box_ = self.el("pages");
        box_.set_text_content(None);
        self.show("choose-page", pages.len() > 1);
        self.show("page-options", false);
        self.show("site-again", false);
        self.el("site-when").set_text_content(None);
        self.el("pages-title").set_text_content(Some("This folder has several pages. Which one?"));
        match pages[..] {
            [] => self.say("There is no web page (.html file) in there. Choose the folder where you saved the page."),
            [one] => self.open(one),
            _ => {
                self.show("message", false);
                self.show("start", true);
                for &i in &pages {
                    let b: HtmlElement = self.doc.create_element("button").unwrap().unchecked_into();
                    b.set_text_content(Some(&set.paths[i]));
                    let _ = b.set_attribute("dir", "auto");
                    let app = self.clone();
                    on::<Event>(&b, "click", move |_| app.open(i));
                    let _ = box_.append_child(&b);
                }
                if let Some(Ok(first)) = box_.first_element_child().map(|e| e.dyn_into::<HtmlElement>()) {
                    let _ = first.focus();
                }
            }
        }
    }

    fn open(self: &Rc<Self>, which: usize) {
        let Some(set) = self.files.borrow().clone() else { return };
        self.busy("Opening the page…");
        let app = self.clone();
        spawn_local(async move {
            let work = async {
                let (set, which) = if is_single(&set.paths[which]) { (Rc::new(set.unpack(which).await?), 0) } else { (set, which) };
                let lone = if set.is_template(which).await? { Some(Lone { name: set.paths[which].clone(), text: set.text(which).await? }) } else { None };
                Ok::<_, JsValue>((set, which, lone))
            };
            match work.await {
                Ok((_, _, Some(lone))) => app.open_lone(lone),
                Ok((set, which, None)) => app.open_set(set, which).await,
                Err(e) => {
                    console::error_1(&e);
                    app.say("Nudge couldn't open this page. Save it again in Chrome as “Webpage, Single File” and retry.");
                }
            }
        });
    }

    pub async fn open_set(&self, set: Rc<FileSet>, which: usize) {
        let work = async {
            // The old page must be saved with its own files first.
            self.save_now().await;
            *self.files.borrow_mut() = Some(set.clone());
            let page = Page::open(set, which).await?;
            let no_style = page.missing.iter().any(|m| matches!(m, Missing::Style(_)));
            self.show_with_earlier(page, true).await?;
            // A page without its CSS looks broken, so say why right away.
            self.show("missing", no_style);
            Ok(())
        };
        if let Err::<(), JsValue>(e) = work.await {
            console::error_1(&e);
            self.say("Nudge couldn't open this page. Save it again in Chrome as “Webpage, Single File” and retry.");
        }
    }

    /// Show a page together with earlier work on it. "chosen" means the person just picked its files.
    pub async fn show_with_earlier(&self, page: Page, chosen: bool) -> Result<(), JsValue> {
        self.stop_typing();
        self.save_now().await;
        // The sample page always starts fresh.
        let sample = page.file.starts_with("sample/");
        let earlier = if sample && chosen { None } else { self.earlier(&page).await.unwrap_or(None) };
        if earlier.is_none() {
            self.pics.borrow_mut().clear();
        }
        let back = earlier.as_ref().and_then(Changes::from_json).is_some_and(|c| c != Changes::default());
        self.show_page(page, earlier)?;
        if chosen {
            self.keep_page();
            if sample {
                self.save_soon();
            }
            if back {
                self.toast("Your earlier changes to this page are back.", true);
            }
        }
        Ok(())
    }

    fn make_frame(&self, (name, vp): (&str, Viewport), html: &str) -> Result<Frame, JsValue> {
        let holder: HtmlElement = self.doc.create_element("div")?.unchecked_into();
        holder.set_class_name("frame");
        holder.style().set_property("width", &format!("{}px", vp.w))?;
        holder.style().set_property("height", &format!("{}px", vp.h))?;
        let iframe: HtmlIFrameElement = self.doc.create_element("iframe")?.unchecked_into();
        // No "allow-scripts": the browser itself refuses to run anything in the page.
        iframe.set_attribute("sandbox", "allow-same-origin")?;
        iframe.set_attribute("scrolling", "no")?;
        iframe.set_attribute("tabindex", "-1")?;
        iframe.set_attribute("inert", "")?;
        iframe.set_attribute("title", &format!("{name}, {} pixels wide", vp.w))?;
        iframe.set_attribute("srcdoc", html)?;
        let label: HtmlElement = self.doc.create_element("div")?.unchecked_into();
        label.set_class_name("label");
        holder.append_child(&iframe)?;
        Ok(Frame { vp, x: Cell::new(0.0), height: Cell::new(vp.h), holder, label, iframe, shelf: RefCell::default(), gaps: RefCell::default() })
    }

    fn add_frame(&self, f: &Frame) -> Result<(), JsValue> {
        self.world.append_child(&f.holder)?;
        self.el("labels").append_child(&f.label)?;
        Ok(())
    }

    /// Put the screens next to each other, each with its original beside it when comparing.
    fn lay_out(&self) {
        let (mine, others) = (self.frames.borrow(), self.originals.borrow());
        let on = self.comparing.get();
        let mut x = 0.0;
        for (i, (name, vp)) in SCREENS.into_iter().enumerate() {
            let put = |f: &Frame, x: f64, what: &str| {
                f.x.set(x);
                let _ = f.holder.style().set_property("left", &format!("{x}px"));
                f.label.set_text_content(Some(&format!("{name} · {}{what}", vp.w)));
            };
            if let Some(o) = others.get(i) {
                o.holder.set_hidden(!on);
                o.label.set_hidden(!on);
                if on {
                    put(o, x, " · before");
                    x += vp.w + GAP / 2.0;
                }
            }
            if let Some(f) = mine.get(i) {
                put(f, x, if on { " · after" } else { "" });
                x += vp.w + GAP;
            }
        }
    }

    /// Show the original page next to the changed one, or stop showing it.
    fn compare(&self, on: bool) {
        if self.page.borrow().is_none() {
            return;
        }
        self.stop_typing();
        if on && self.originals.borrow().is_empty() {
            for (i, s) in SCREENS.into_iter().enumerate() {
                let html = self.page.borrow().as_ref().unwrap().html(s.1);
                let Ok(f) = html.and_then(|h| self.make_frame(s, &h)) else { return };
                let app = self.rc();
                on_event(&f.iframe, "load", move || {
                    app.originals.borrow().get(i).iter().for_each(|f| fit_frame(f));
                    app.draw();
                });
                let _ = self.add_frame(&f);
                self.originals.borrow_mut().push(f);
            }
        }
        self.comparing.set(on);
        let _ = self.el("compare").set_attribute("aria-pressed", if on { "true" } else { "false" });
        self.lay_out();
        self.fit();
    }

    fn show_page(&self, page: Page, earlier: Option<Json>) -> Result<(), JsValue> {
        // Prepare both screens first, so a problem leaves the old page in place.
        let frames = SCREENS.iter().map(|s| self.make_frame(*s, &page.html(s.1)?)).collect::<Result<Vec<_>, _>>()?;
        *self.typing.borrow_mut() = None;
        *self.note.borrow_mut() = None;
        self.show("note", false);
        self.set_tool(None);
        *self.changes.borrow_mut() = Changes::default();
        *self.history.borrow_mut() = History::default();
        self.pick.set(None);
        self.hover.set(None);
        self.active.set(0);
        self.opened.borrow_mut().clear();
        self.ready.set(0);
        self.comparing.set(false);
        let _ = self.el("compare").set_attribute("aria-pressed", "false");
        for f in self.frames.borrow_mut().drain(..).chain(self.originals.borrow_mut().drain(..)) {
            f.holder.remove();
            f.label.remove();
        }
        self.next.set(page.last_id());
        let name = if page.title.trim().is_empty() { page.file.clone() } else { page.title.clone() };
        self.el("page-name").set_text_content(Some(name.trim()));
        self.list_missing(&page.missing)?;
        *self.page.borrow_mut() = Some(page);
        *self.pending.borrow_mut() = earlier;
        for (i, f) in frames.into_iter().enumerate() {
            let app = self.rc();
            on_event(&f.iframe, "load", move || {
                app.connect_page(i);
                app.measure(i);
                app.ready.set(app.ready.get() + 1);
                if app.ready.get() == SCREENS.len() {
                    app.start_work();
                }
                app.draw();
            });
            self.add_frame(&f)?;
            self.frames.borrow_mut().push(f);
        }
        self.lay_out();
        for (id, on) in [("message", false), ("start", false), ("choose-page", false), ("export", false), ("toast", false), ("close-start", true), ("work", true)] {
            self.show(id, on);
        }
        let _ = self.doc.body().unwrap().class_list().add_1("working");
        self.fit();
        Ok(())
    }

    /// Both screens are loaded: bring back earlier work and start.
    fn start_work(&self) {
        let earlier = self.pending.borrow_mut().take().and_then(|j| self.revive(&j));
        if let Some(c) = earlier {
            self.next.set(self.next.get().max(c.last_id()));
            self.apply(c.clone());
            *self.history.borrow_mut() = History::starting_with(c);
            self.el("saved").set_text_content(Some("Saved on this computer"));
        }
        self.refit();
        self.refresh();
        self.draw();
    }

    pub fn measure(&self, i: usize) {
        self.frames.borrow().get(i).iter().for_each(|f| fit_frame(f));
    }

    /// While typing, only ever make the frame taller, so nothing jumps.
    pub fn grow(&self, i: usize) {
        let frames = self.frames.borrow();
        let Some(f) = frames.get(i) else { return };
        let Some(root) = f.iframe.content_document().and_then(|d| d.document_element()) else { return };
        let height = f.height.get().max(root.scroll_height() as f64);
        let _ = f.holder.style().set_property("height", &format!("{height}px"));
        f.height.set(height);
        root.set_scroll_top(0);
    }

    fn list_missing(&self, missing: &[Missing]) -> Result<(), JsValue> {
        let list = self.el("missing-list");
        list.set_text_content(None);
        let mut words = vec![];
        for kind in [2, 0, 1, 3] {
            let names: Vec<&String> = missing
                .iter()
                .filter_map(|m| match (kind, m) {
                    (0, Missing::Picture(n)) | (1, Missing::Font(n)) | (2, Missing::Style(n)) | (3, Missing::Embed(n)) => Some(n),
                    _ => None,
                })
                .collect();
            if names.is_empty() {
                continue;
            }
            let (one, many, why) = [
                ("picture", "pictures", "Their places stay empty."),
                ("font", "fonts", "The text shows in a similar font unless this one is installed on your computer."),
                ("style file", "style files", "The page looks wrong without its CSS. Save it again in Chrome as “Webpage, Single File”, so everything stays together."),
                ("embedded item", "embedded items", "Videos, maps and similar items come from the internet, so they stay empty."),
            ][kind];
            let title = format!("{} {}", names.len(), if names.len() == 1 { one } else { many });
            let h = self.doc.create_element("h3")?;
            h.set_text_content(Some(&title));
            let p = self.doc.create_element("p")?;
            p.set_text_content(Some(why));
            let ul = self.doc.create_element("ul")?;
            for n in names {
                let li = self.doc.create_element("li")?;
                li.set_attribute("dir", "auto")?;
                li.set_text_content(Some(n));
                ul.append_child(&li)?;
            }
            for e in [&h, &p, &ul] {
                list.append_child(e)?;
            }
            words.push(title);
        }
        self.show("missing", false);
        self.show("missing-button", !words.is_empty());
        self.el("missing-button").set_text_content(Some(&format!("Not found: {}", words.join(", "))));
        Ok(())
    }
}

/// Make the frame exactly as tall as its page.
fn fit_frame(f: &Frame) {
    let Some(root) = f.iframe.content_document().and_then(|d| d.document_element()) else { return };
    let set = |h: f64| {
        let _ = f.holder.style().set_property("height", &format!("{h}px"));
    };
    let own = f.iframe.content_document().and_then(|d| d.query_selector("[data-nudge-own]").ok()?);
    if let Some(own) = &own {
        own.set_text_content(Some(OWN));
    }
    set(f.vp.h);
    let before = root.get_bounding_client_rect().height();
    let height = (root.scroll_height() as f64).max(before.ceil()).max(f.vp.h);
    set(height);
    // Pages set to "one full screen tall" would stretch with the frame. Hold them at one screen.
    if (root.get_bounding_client_rect().height() - before).abs() > 1.0 {
        if let Some(own) = &own {
            own.set_text_content(Some(&format!("{OWN}html{{height:{before}px!important;min-height:0!important}}")));
        }
    }
    f.height.set(height);
}

fn on_event(target: &EventTarget, name: &str, mut f: impl FnMut() + 'static) {
    on::<Event>(target, name, move |_| f());
}
