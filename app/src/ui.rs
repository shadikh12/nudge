//! The screen: buttons, canvas, opening files.

use crate::css::Viewport;
use crate::changes::Changes;
use crate::edit::{Act, Pick, Typing};
use crate::import::{FileSet, Missing, Page, Source, OWN};
use crate::snap::Guide;
use crate::{sample, view::View};
use js_sys::{futures::spawn_local, Reflect};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use web_sys::*;

const GAP: f64 = 120.0;
const SCREENS: [(&str, Viewport); 2] =
    [("Computer", Viewport { w: 1280.0, h: 800.0 }), ("Phone", Viewport { w: 390.0, h: 844.0 })];

pub struct Frame {
    pub vp: Viewport,
    pub x: f64,
    pub height: Cell<f64>,
    holder: HtmlElement,
    label: HtmlElement,
    pub iframe: HtmlIFrameElement,
}

pub struct App {
    pub doc: Document,
    pub stage: HtmlElement,
    world: HtmlElement,
    pub view: Cell<View>,
    /// True until the person moves the canvas, so resizing the window can fit it again.
    fitted: Cell<bool>,
    pub frames: RefCell<Vec<Frame>>,
    page: RefCell<Option<Page>>,
    files: RefCell<Option<Rc<FileSet>>>,
    pub pick: Cell<Option<Pick>>,
    pub hover: Cell<Option<Pick>>,
    pub act: RefCell<Act>,
    pub guides: RefCell<Vec<Guide>>,
    pub typing: RefCell<Option<Typing>>,
    pub changes: RefCell<Changes>,
    /// The space bar is held: dragging moves the canvas, whatever is under the mouse.
    pub space: Cell<bool>,
    /// Counts "something is over the window" events, to know when dragging has really stopped.
    drags: Cell<u32>,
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
    let app = Rc::new(App {
        stage: get("stage"),
        world: get("world"),
        doc: doc.clone(),
        view: Cell::new(View { x: 0.0, y: 0.0, zoom: 1.0 }),
        fitted: Cell::new(true),
        frames: RefCell::default(),
        page: RefCell::default(),
        files: RefCell::default(),
        pick: Cell::new(None),
        hover: Cell::new(None),
        act: RefCell::default(),
        guides: RefCell::default(),
        typing: RefCell::default(),
        changes: RefCell::default(),
        space: Cell::new(false),
        drags: Cell::new(0),
    });
    app.connect_buttons();
    app.connect_canvas();
    app.connect_drop();
}

impl App {
    pub fn el(&self, id: &str) -> HtmlElement {
        self.doc.get_element_by_id(id).unwrap().unchecked_into()
    }

    pub fn show(&self, id: &str, on: bool) {
        self.el(id).set_hidden(!on);
    }

    fn click(self: &Rc<Self>, id: &str, f: impl Fn(&Rc<App>) + 'static) {
        let app = self.clone();
        on::<Event>(&self.el(id), "click", move |_| f(&app));
    }

    fn connect_buttons(self: &Rc<Self>) {
        self.click("open", |a| {
            a.stop_typing();
            a.show("replace-note", !a.changes.borrow().is_empty());
            a.show("start", true);
        });
        self.click("close-start", |a| a.show("start", false));
        self.click("choose-folder", |a| a.el("folder").click());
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
            let start_open = !app.el("start").has_attribute("hidden");
            if e.key() == "Escape" && (start_open || !app.el("missing").has_attribute("hidden")) {
                app.show("missing", false);
                if app.page.borrow().is_some() {
                    app.show("start", false);
                }
                return;
            }
            // Keys for the canvas, unless a button is in use.
            let on_button = e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t| t.local_name() == "button");
            if !start_open && !e.ctrl_key() && !e.meta_key() && !e.alt_key() && !on_button {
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
        // Changes are not saved yet, so Chrome asks before closing or reloading.
        let app = self.clone();
        on::<Event>(&window().unwrap(), "beforeunload", move |e| {
            if !app.changes.borrow().is_empty() || app.typing.borrow().is_some() {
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
            let on_tools = e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t| t.closest("#tools").ok().flatten().is_some());
            if e.button() > 1 || on_tools || app.frames.borrow().is_empty() {
                return;
            }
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
            app.draw();
        });
        let app = self.clone();
        on::<MouseEvent>(&self.stage, "dblclick", move |e| {
            let on_tools = e.target().and_then(|t| t.dyn_into::<Element>().ok()).is_some_and(|t| t.closest("#tools").ok().flatten().is_some());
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
        self.frames.borrow().iter().fold((1.0, 1.0), |(w, h), f| (f64::max(w, f.x + f.vp.w), f64::max(h, f.height.get())))
    }

    fn zoom_middle(&self, zoom: f64) {
        let (w, h) = self.stage_size();
        self.move_to(self.view.get().zoom_at(w / 2.0, h / 2.0, zoom));
    }

    fn fit(&self) {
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
        for f in self.frames.borrow().iter() {
            // Labels stay the same size on screen at every zoom.
            let s = f.label.style();
            let _ = s.set_property("transform", &format!("translate({}px,{}px)", v.x + f.x * v.zoom, v.y - 28.0));
            let _ = s.set_property("max-width", &format!("{}px", (f.vp.w * v.zoom).max(56.0)));
        }
        self.draw_marks();
    }

    fn busy(&self, text: &str) {
        self.el("message").set_text_content(Some(text));
        self.show("message", true);
        let _ = self.el("message").class_list().remove_1("problem");
    }

    fn say(&self, text: &str) {
        self.busy(text);
        let _ = self.el("message").class_list().add_1("problem");
        self.show("start", true);
    }

    fn take_files(self: &Rc<Self>, list: Vec<(String, Source)>) {
        let set = Rc::new(FileSet::new(list));
        let pages = set.pages();
        *self.files.borrow_mut() = Some(set.clone());
        let box_ = self.el("pages");
        box_.set_text_content(None);
        self.show("choose-page", pages.len() > 1);
        match pages[..] {
            [] if set.paths.iter().any(|p| p.to_lowercase().ends_with(".mhtml")) => {
                self.say("This page was saved as a “single file”. Save it again and choose “Webpage, Complete”.")
            }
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
            let done = match Page::open(set, which).await {
                Ok(page) => app.show_page(page),
                Err(e) => Err(e),
            };
            if let Err(e) = done {
                console::error_1(&e);
                app.say("Nudge couldn't open this page. Save it again as “Webpage, Complete” and retry.");
            }
        });
    }

    fn show_page(self: &Rc<Self>, page: Page) -> Result<(), JsValue> {
        // Prepare both screens first, so a problem leaves the old page in place.
        let html = SCREENS.iter().map(|s| page.html(s.1)).collect::<Result<Vec<_>, _>>()?;
        *self.typing.borrow_mut() = None;
        *self.changes.borrow_mut() = Changes::default();
        self.pick.set(None);
        self.hover.set(None);
        for f in self.frames.borrow_mut().drain(..) {
            f.holder.remove();
            f.label.remove();
        }
        let mut x = 0.0;
        for (i, (name, vp)) in SCREENS.into_iter().enumerate() {
            let holder: HtmlElement = self.doc.create_element("div")?.unchecked_into();
            holder.set_class_name("frame");
            holder.style().set_property("left", &format!("{x}px"))?;
            holder.style().set_property("width", &format!("{}px", vp.w))?;
            holder.style().set_property("height", &format!("{}px", vp.h))?;
            let iframe: HtmlIFrameElement = self.doc.create_element("iframe")?.unchecked_into();
            // No "allow-scripts": the browser itself refuses to run anything in the page.
            iframe.set_attribute("sandbox", "allow-same-origin")?;
            iframe.set_attribute("scrolling", "no")?;
            iframe.set_attribute("tabindex", "-1")?;
            iframe.set_attribute("inert", "")?;
            iframe.set_attribute("title", &format!("{name}, {} pixels wide", vp.w))?;
            iframe.set_attribute("srcdoc", &html[i])?;
            let label: HtmlElement = self.doc.create_element("div")?.unchecked_into();
            label.set_class_name("label");
            label.set_text_content(Some(&format!("{name} · {}", vp.w)));
            let app = self.clone();
            on::<Event>(&iframe, "load", move |_| {
                app.connect_page(i);
                app.measure(i);
                app.draw();
            });
            self.frames.borrow_mut().push(Frame { vp, x, height: Cell::new(vp.h), holder: holder.clone(), label: label.clone(), iframe: iframe.clone() });
            holder.append_child(&iframe)?;
            self.world.append_child(&holder)?;
            self.el("labels").append_child(&label)?;
            x += vp.w + GAP;
        }
        let name = if page.title.trim().is_empty() { page.file.clone() } else { page.title.clone() };
        self.el("page-name").set_text_content(Some(name.trim()));
        self.list_missing(&page.missing)?;
        *self.page.borrow_mut() = Some(page);
        for (id, on) in [("message", false), ("start", false), ("choose-page", false), ("close-start", true), ("zoom", true), ("hint", true)] {
            self.show(id, on);
        }
        self.fit();
        Ok(())
    }

    /// Make the frame exactly as tall as its page.
    pub fn measure(&self, i: usize) {
        let frames = self.frames.borrow();
        let Some(f) = frames.get(i) else { return };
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
        for kind in 0..4 {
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
                ("style file", "style files", "Parts of the page may look wrong. Try saving the page again as “Webpage, Complete”."),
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
