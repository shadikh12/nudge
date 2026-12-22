//! The side panel: how the selected item looks.

use crate::color::{Color, Gradient, Shadow, CLEAR};
use crate::changes::px;
use crate::edit::Pick;
use crate::item;
use crate::ui::{on, App};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::*;

const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];
const CORNERS: [&str; 4] = ["border-top-left-radius", "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius"];

fn num(s: &str) -> f64 {
    s.trim().trim_end_matches("px").parse().unwrap_or(0.0)
}

fn round(v: f64) -> String {
    ((v * 10.0).round() / 10.0).to_string()
}

impl App {
    pub fn connect_panel(&self) {
        let form = self.el("panel");
        let app = self.rc();
        on::<Event>(&form, "input", move |e| {
            let Some(id) = e.target().and_then(|t| t.dyn_into::<Element>().ok()).map(|t| t.id()) else { return };
            app.stop_typing();
            app.panel_input(&id);
            app.refit();
            app.draw();
        });
        let app = self.rc();
        on::<Event>(&form, "change", move |_| app.done(""));
        self.click("this-screen", |a| a.set_both(false));
        self.click("both-screens", |a| a.set_both(true));
        self.click("replace-picture", |a| a.choose_picture(true));
        self.click("unlock", |a| {
            if let Some(p) = a.pick.get() {
                a.lock(p.id);
            }
        });
        self.click("unhide", |a| {
            if let Some(p) = a.pick.get() {
                a.hide(p.id);
            }
        });
        self.click("reset-item", |a| a.reset_item());
    }

    fn field(&self, id: &str) -> HtmlInputElement {
        self.el(id).unchecked_into()
    }

    /// Any colour the browser knows, also newer kinds: let the browser paint it and look.
    pub fn color(&self, css: &str) -> Color {
        Color::parse(css).unwrap_or_else(|| {
            let look = || -> Option<Color> {
                let c: HtmlCanvasElement = self.doc.create_element("canvas").ok()?.unchecked_into();
                (c.set_width(1), c.set_height(1));
                let g: CanvasRenderingContext2d = c.get_context("2d").ok()??.unchecked_into();
                g.set_fill_style_str(css);
                g.fill_rect(0.0, 0.0, 1.0, 1.0);
                let d = g.get_image_data(0.0, 0.0, 1.0, 1.0).ok()?.data();
                Some(Color { r: d[0], g: d[1], b: d[2], a: d[3] as f64 / 255.0 })
            };
            look().unwrap_or(CLEAR)
        })
    }

    fn style_all(&self, name: &str, value: &str) {
        for p in self.scope() {
            self.set_style(p, name, value);
        }
    }

    /// One control was moved: change the page right away.
    fn panel_input(&self, id: &str) {
        let Some(el) = self.picked() else { return };
        let raw = self.el(id).unchecked_into::<HtmlInputElement>().value();
        let n: Option<f64> = raw.trim().parse().ok().filter(|v: &f64| v.is_finite());
        let plus = n.map(|v| v.max(0.0));
        let color = |id: &str| Color::parse(&self.field(id).value()).unwrap_or(CLEAR);
        let number = |id: &str| self.field(id).value().parse::<f64>().unwrap_or(0.0);
        let checked = |id: &str| self.field(id).checked();
        let clear = |id: &str| 1.0 - number(id) / 100.0;
        match id {
            "text-size" => {
                if let Some(v) = plus.filter(|v| *v >= 1.0) {
                    self.style_all("font-size", &px(v));
                }
            }
            "text-weight" => self.style_all("font-weight", &self.el(id).unchecked_into::<HtmlSelectElement>().value()),
            "text-color" => {
                let a = self.color(&item::css(&el, "color")).a;
                self.style_all("color", &Color { a, ..color(id) }.css());
            }
            "fill-color" | "fill-clear" | "gradient" | "gradient-to" | "gradient-angle" => {
                // Choosing a colour for something with no background should show that colour.
                if id == "fill-color" && number("fill-clear") >= 100.0 {
                    self.field("fill-clear").set_value("0");
                }
                let a = clear("fill-clear");
                let from = Color { a, ..color("fill-color") };
                if checked("gradient") {
                    if id == "gradient" && a == 0.0 {
                        self.field("fill-clear").set_value("0");
                        return self.panel_input("fill-clear");
                    }
                    let angle = self.el("gradient-angle").unchecked_into::<HtmlSelectElement>().value().parse().unwrap_or(180.0);
                    self.style_all("background-image", &Gradient { angle, from, to: Color { a, ..color("gradient-to") } }.css());
                } else {
                    if id == "gradient" {
                        for p in self.scope() {
                            // Back to the page's own background, unless that is itself a gradient.
                            self.unset(p, "background-image");
                            if self.element(p).is_some_and(|e| Gradient::parse(&item::css(&e, "background-image")).is_some()) {
                                self.set_style(p, "background-image", "none");
                            }
                        }
                    }
                    self.style_all("background-color", &from.css());
                }
                self.show("gradient-more", checked("gradient"));
            }
            "blur" => {
                let v = plus.unwrap_or(0.0);
                // Keep other glass effects the page already has, such as extra colour.
                for p in self.scope() {
                    let Some(e) = self.element(p) else { continue };
                    let now = item::css(&e, "backdrop-filter");
                    let rest: Vec<&str> = now.split_inclusive(')').map(str::trim).filter(|f| !f.is_empty() && *f != "none" && !f.starts_with("blur(")).collect();
                    let blur = if v > 0.0 { format!("blur({})", px(v)) } else { String::new() };
                    let all = [blur.as_str()].into_iter().chain(rest).filter(|f| !f.is_empty()).collect::<Vec<_>>().join(" ");
                    self.set_style(p, "backdrop-filter", if all.is_empty() { "none" } else { &all });
                }
            }
            "see-through" => self.style_all("opacity", &((clear(id) * 100.0).round() / 100.0).to_string()),
            "border-width" | "border-style" | "border-color" => {
                let w = number("border-width").max(0.0);
                let style = self.el("border-style").unchecked_into::<HtmlSelectElement>().value();
                for p in self.scope() {
                    for s in SIDES {
                        let Some(e) = self.element(p) else { continue };
                        let (sn, wn, cn) = (format!("border-{s}-style"), format!("border-{s}-width"), format!("border-{s}-color"));
                        if w == 0.0 {
                            self.unset(p, &sn);
                            self.unset(p, &cn);
                            self.unset(p, &wn);
                            if num(&item::css(&e, &wn)) > 0.0 {
                                self.set_style(p, &wn, "0px");
                            }
                            continue;
                        }
                        // The style comes first: without one, the browser counts the thickness as zero.
                        if id == "border-style" || matches!(item::css(&e, &sn).as_str(), "none" | "hidden") {
                            self.set_style(p, &sn, &style);
                        }
                        if id != "border-color" || num(&item::css(&e, &wn)) == 0.0 {
                            self.set_style(p, &wn, &px(w));
                        }
                        if id == "border-color" {
                            self.set_style(p, &cn, &color(id).css());
                        }
                    }
                }
            }
            "radius" => {
                if let Some(v) = plus {
                    CORNERS.iter().for_each(|c| self.style_all(c, &px(v)));
                }
            }
            "shadow" | "shadow-x" | "shadow-y" | "shadow-blur" | "shadow-color" | "shadow-clear" => {
                for p in self.scope() {
                    let Some(e) = self.element(p) else { continue };
                    let (now, rest) = Shadow::parse(&item::css(&e, "box-shadow"));
                    let one = Shadow {
                        color: Color { a: clear("shadow-clear"), ..color("shadow-color") },
                        x: number("shadow-x"),
                        y: number("shadow-y"),
                        blur: number("shadow-blur").max(0.0),
                        spread: now.map_or(0.0, |s| s.spread),
                    };
                    let mut all = rest;
                    if checked("shadow") {
                        all.insert(0, one.css());
                    }
                    self.set_style(p, "box-shadow", &if all.is_empty() { "none".into() } else { all.join(", ") });
                }
                self.show("shadow-more", checked("shadow"));
            }
            "width" | "height" => {
                if let Some(v) = plus.filter(|v| *v >= 1.0) {
                    for p in self.scope() {
                        self.set_size(p, (id == "width").then_some(v), (id == "height").then_some(v));
                    }
                }
            }
            _ => {
                let Some((kind, side)) = id.split_once('-') else { return };
                let (name, value) = if kind == "padding" { ("padding", plus) } else { ("margin", n) };
                let Some(v) = value else { return };
                for s in SIDES.iter().filter(|s| side == "all" || **s == side) {
                    self.style_all(&format!("{name}-{s}"), &px(v));
                    if side == "all" {
                        self.field(&format!("{kind}-{s}")).set_value(&round(v));
                    }
                }
            }
        }
        self.show_values();
    }

    /// The numbers next to the sliders.
    fn show_values(&self) {
        for (id, unit) in [("fill-clear", "%"), ("blur", " px"), ("see-through", "%"), ("shadow-clear", "%")] {
            self.el(&format!("{id}-value")).set_text_content(Some(&format!("{}{unit}", self.field(id).value())));
        }
        let solid = self.field("fill-clear").value().parse::<f64>().unwrap_or(0.0) < 5.0;
        self.show("blur-hint", solid && self.field("blur").value() != "0");
    }

    pub fn show_panel(&self) {
        let el = self.picked();
        self.show("panel-empty", el.is_none());
        self.show("panel-item", el.is_some());
        let (Some(p), Some(el)) = (self.pick.get(), el) else { return };
        let page = item::is_body(&el);
        let (locked, hidden) = {
            let c = self.changes.borrow();
            (c.locked.contains(&p.id), c.hidden(p.screen, p.id))
        };
        self.put_name(&self.el("panel-name"), p.id, &el);
        self.show("locked-note", locked);
        self.show("hidden-note", hidden);
        self.show("panel-fields", !locked && !hidden);
        self.show("reset-item", !locked && self.is_changed(p.id));
        let css = |n: &str| item::css(&el, n);
        let put = |id: &str, v: &str| self.field(id).set_value(v);
        let check = |id: &str, v: bool| self.field(id).set_checked(v);
        let clear = |a: f64| round(((1.0 - a) * 100.0).round());

        for id in ["part-border", "part-shadow", "part-space", "part-size", "part-glass"] {
            self.show(id, !page);
        }
        self.show("part-text", !page && item::is_text(&el));
        put("text-size", &round(num(&css("font-size"))));
        let weight = ((num(&css("font-weight")) / 100.0).round() * 100.0).clamp(100.0, 900.0);
        self.el("text-weight").unchecked_into::<HtmlSelectElement>().set_value(&weight.to_string());
        put("text-color", &self.color(&css("color")).hex());

        let picture = self.picture_of(&el);
        self.show("part-picture", picture.is_some() || el.local_name() == "svg");
        self.show("replace-picture", picture.is_some());
        self.show("drawing-note", picture.is_none());
        if let Some((_, name)) = picture {
            self.el("picture-name").set_text_content(Some(&name));
        }

        let gradient = Gradient::parse(&css("background-image"));
        let fill = gradient.map_or_else(|| self.color(&css("background-color")), |g| g.from);
        put("fill-color", &if fill.a == 0.0 { "#ffffff".into() } else { fill.hex() });
        put("fill-clear", &clear(fill.a));
        check("gradient", gradient.is_some());
        self.show("gradient-more", gradient.is_some());
        put("gradient-to", &gradient.map_or("#185fa5".into(), |g| g.to.hex()));
        let angle = gradient.map_or(180.0, |g| (g.angle.rem_euclid(360.0) / 45.0).round() * 45.0 % 360.0);
        self.el("gradient-angle").unchecked_into::<HtmlSelectElement>().set_value(&angle.to_string());
        self.show("part-fill", !matches!(el.local_name().as_str(), "img" | "svg" | "picture" | "video"));

        let glass = css("backdrop-filter");
        let blur = glass.split_once("blur(").and_then(|(_, r)| r.split_once(')')).map_or(0.0, |(v, _)| num(v));
        put("blur", &round(blur.min(40.0)));
        put("see-through", &clear(css("opacity").parse().unwrap_or(1.0)));

        put("border-width", &round(num(&css("border-top-width"))));
        let style = css("border-top-style");
        self.el("border-style").unchecked_into::<HtmlSelectElement>().set_value(if ["dashed", "dotted"].contains(&style.as_str()) { &style } else { "solid" });
        put("border-color", &self.color(&css("border-top-color")).hex());
        put("radius", &round(num(css("border-top-left-radius").split(' ').next().unwrap_or("0"))));

        let shadow = Shadow::parse(&css("box-shadow")).0;
        check("shadow", shadow.is_some());
        self.show("shadow-more", shadow.is_some());
        let s = shadow.unwrap_or(Shadow { color: Color { a: 0.25, r: 0, g: 0, b: 0 }, x: 0.0, y: 6.0, blur: 18.0, spread: 0.0 });
        put("shadow-x", &round(s.x));
        put("shadow-y", &round(s.y));
        put("shadow-blur", &round(s.blur));
        put("shadow-color", &s.color.hex());
        put("shadow-clear", &clear(s.color.a));

        for kind in ["padding", "margin"] {
            let v = SIDES.map(|s| round(num(&css(&format!("{kind}-{s}")))));
            for (s, v) in SIDES.iter().zip(&v) {
                put(&format!("{kind}-{s}"), v);
            }
            let same = v.iter().all(|x| *x == v[0]);
            put(&format!("{kind}-all"), if same { &v[0] } else { "" });
        }
        let r = item::rect(&el);
        put("width", &round(r.w));
        put("height", &round(r.h));
        self.show_values();
    }

    fn is_changed(&self, id: u32) -> bool {
        let c = self.changes.borrow();
        c.texts.contains_key(&id) || c.pictures.contains_key(&id) || c.styles.keys().any(|k| k.1 == id)
    }

    fn reset_item(&self) {
        self.stop_typing();
        let Some(p) = self.pick.get() else { return };
        self.edit(|c| {
            c.texts.remove(&p.id);
            c.pictures.remove(&p.id);
            c.styles.retain(|k, _| k.1 != p.id);
        });
        self.done("");
    }

    /// The picture an item shows: an <img> inside it, or a background. With the name of its file.
    pub fn picture_of(&self, el: &Element) -> Option<(Option<Element>, String)> {
        let img = match el.local_name().as_str() {
            "img" => Some(el.clone()),
            "picture" => el.query_selector("img").ok()?,
            _ => None,
        };
        if let Some(img) = img {
            let src = img.get_attribute("src").unwrap_or_default();
            return Some((Some(img), self.picture_name(&src)));
        }
        let bg = item::css(el, "background-image");
        let url = bg.split_once("url(\"")?.1.split('"').next()?.to_string();
        Some((None, self.picture_name(&url)))
    }

    /// Replace the picture of an item everywhere with one already brought in.
    pub fn put_picture(&self, p: Pick, url: &str, name: &str) -> Result<(), JsValue> {
        let Some(el) = self.element(p) else { return Ok(()) };
        let Some((img, old_name)) = self.picture_of(&el) else { return Ok(()) };
        let Some(img) = img else {
            for screen in 0..self.frames.borrow().len() {
                self.set_style(Pick { screen, id: p.id }, "background-image", &format!("url(\"{url}\")"));
            }
            return Ok(());
        };
        let mut all = vec![(img.clone(), "src", Some(url.to_string())), (img.clone(), "srcset", None), (img.clone(), "sizes", None)];
        if let Some(up) = img.parent_element().filter(|u| u.local_name() == "picture") {
            all.extend(item::children(&up).into_iter().filter(|c| c.local_name() == "source").map(|c| (c, "srcset", None)));
        }
        let id = item::id(&img).unwrap_or(p.id);
        let attrs = all
            .into_iter()
            .filter_map(|(e, name, new)| Some(crate::changes::AttrChange { id: item::id(&e)?, name: name.into(), old: e.get_attribute(name), new }))
            .filter(|a| a.old != a.new)
            .collect::<Vec<_>>();
        self.edit(|c| {
            let e = c.pictures.entry(id).or_insert_with(|| crate::changes::PictureChange { old_name, new_name: String::new(), attrs });
            e.new_name = name.into();
            e.attrs.iter_mut().filter(|a| a.name == "src").for_each(|a| a.new = Some(url.into()));
        });
        Ok(())
    }
}
