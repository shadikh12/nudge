//! Saves a screen as a picture. The browser draws the real page inside an SVG picture.

use crate::item;
use crate::ui::App;
use js_sys::{encode_uri_component, futures::JsFuture, Promise, Uint8Array};
use std::collections::BTreeSet;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use web_sys::*;

fn good_name(n: &str) -> bool {
    let start = |c: char| c.is_ascii_alphabetic() || c == '_';
    n.starts_with(start) && n.chars().all(|c| start(c) || c.is_ascii_digit() || matches!(c, '-' | '.' | ':')) && n.matches(':').count() < 2 && !n.ends_with(':')
}

impl App {
    pub async fn png(&self, screen: usize) -> Result<Vec<u8>, JsValue> {
        let (doc, w, h) = {
            let f = self.frames.borrow();
            let f = f.get(screen).ok_or("no screen")?;
            (f.iframe.content_document().ok_or("no page")?, f.vp.w, f.height.get())
        };
        let root = doc.document_element().ok_or("empty page")?;
        let copy: Element = root.clone_node_with_deep(true)?.unchecked_into();

        // Use the picture each item shows now, and drop what an SVG picture can't hold.
        let list = root.query_selector_all("img[data-nudge]")?;
        for img in (0..list.length()).filter_map(|i| list.item(i)) {
            let img: HtmlImageElement = img.unchecked_into();
            if let (Some(id), src) = (item::id(&img), img.current_src()) {
                if let Some(c) = copy.query_selector(&format!("[data-nudge=\"{id}\"]"))?.filter(|_| !src.is_empty()) {
                    c.set_attribute("src", &src)?;
                }
            }
        }
        let list = copy.query_selector_all("*")?;
        let all: Vec<Element> = (0..list.length()).filter_map(|i| Some(list.item(i)?.unchecked_into())).collect();
        for el in all.iter().chain([&copy]) {
            for n in el.get_attribute_names().iter().filter_map(|n| JsValue::from(n).as_string()) {
                let odd = !good_name(&n) || (n.contains(':') && !n.starts_with("xlink:") && !n.starts_with("xml:") && !n.starts_with("xmlns:"));
                if odd || n == "srcset" || n == "contenteditable" {
                    el.remove_attribute(&n)?;
                }
            }
            if matches!(el.local_name().as_str(), "script" | "noscript" | "template" | "meta" | "iframe") && el.local_name() != "iframe" {
                el.set_text_content(None);
            }
        }
        // In a browser the page's background fills the whole window; here it must be asked for.
        let clear = |e: &Element| item::css(e, "background-color") == "rgba(0, 0, 0, 0)" && item::css(e, "background-image") == "none";
        let html = item::html(&copy).style();
        let min = format!("{h}px");
        if let Some(body) = doc.body().filter(|_| clear(&root)) {
            for n in ["background-color", "background-image", "background-size", "background-repeat", "background-position", "background-attachment"] {
                html.set_property_with_priority(n, &item::css(&body, n), "important")?;
            }
        }
        html.set_property_with_priority("min-height", &min, "important")?;

        let mut text = XmlSerializer::new()?.serialize_to_string(&copy)?;
        text.retain(|c| !matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}'));
        let mut urls = BTreeSet::new();
        for (i, _) in text.match_indices("blob:") {
            let end = text[i..].find(['"', '\'', ')', ' ', '<', '&', ',']).map_or(text.len(), |e| i + e);
            urls.insert(text[i..end].to_string());
        }
        for url in urls {
            let known = self.pics.borrow().iter().find(|p| p.url == url).map(|p| (p.mime.clone(), p.data.clone()));
            let found = match known {
                Some(k) => Some(k),
                None => {
                    let which = self.page.borrow().as_ref().and_then(|p| p.asset(&url));
                    match which {
                        Some((set, i)) => {
                            let data = set.bytes(i).await?;
                            Some((crate::files::mime(&set.paths[i], &data).to_string(), data))
                        }
                        None => None,
                    }
                }
            };
            if let Some((mime, data)) = found {
                text = text.replace(&url, &format!("data:{mime};base64,{}", crate::files::base64(&data)));
            }
        }
        // Sizes in "rem" follow the outermost element, which is now the SVG itself.
        let rem = item::css(&root, "font-size");
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" style=\"font-size:{rem} !important\"><foreignObject x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\">{text}</foreignObject></svg>"
        );
        let img = HtmlImageElement::new()?;
        img.set_src(&format!("data:image/svg+xml;charset=utf-8,{}", String::from(encode_uri_component(&svg))));
        JsFuture::from(img.decode()).await?;

        let scale = if h * 2.0 <= 16000.0 { 2.0 } else if h <= 16000.0 { 1.0 } else { 16000.0 / h };
        let canvas: HtmlCanvasElement = self.doc.create_element("canvas")?.unchecked_into();
        canvas.set_width((w * scale).round() as u32);
        canvas.set_height((h * scale).round() as u32);
        let g: CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("no canvas")?.unchecked_into();
        g.set_fill_style_str("#ffffff");
        g.fill_rect(0.0, 0.0, canvas.width() as f64, canvas.height() as f64);
        g.scale(scale, scale)?;
        g.draw_image_with_html_image_element(&img, 0.0, 0.0)?;
        let done = Promise::new(&mut |ok, no| {
            let send = Closure::once_into_js(move |b: Option<Blob>| {
                let _ = match b {
                    Some(b) => ok.call1(&JsValue::NULL, &b),
                    None => no.call0(&JsValue::NULL),
                };
            });
            let _ = canvas.to_blob(send.unchecked_ref());
        });
        let blob: JsValue = JsFuture::from(done).await?.into();
        let buffer: JsValue = JsFuture::from(blob.unchecked_into::<Blob>().array_buffer()).await?.into();
        Ok(Uint8Array::new(&buffer).to_vec())
    }
}
