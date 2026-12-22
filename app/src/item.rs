//! Reading items on the page: what is under the mouse, what an item is called, whether it is text.

use crate::snap::Rect;
use wasm_bindgen::JsCast;
use web_sys::{window, CssStyleDeclaration, Document, Element, HtmlElement, Node};

pub fn id(el: &Element) -> Option<u32> {
    el.get_attribute("data-nudge")?.parse().ok()
}

pub fn find(doc: &Document, id: u32) -> Option<Element> {
    doc.query_selector(&format!("[data-nudge=\"{id}\"]")).ok()?
}

pub fn style(el: &Element) -> CssStyleDeclaration {
    // The page's own window gives the right answer for its screen size.
    let view = el.owner_document().and_then(|d| d.default_view()).or_else(window).unwrap();
    view.get_computed_style(el).unwrap().unwrap()
}

pub fn css(el: &Element, name: &str) -> String {
    style(el).get_property_value(name).unwrap_or_default()
}

pub fn rect(el: &Element) -> Rect {
    let r = el.get_bounding_client_rect();
    Rect { x: r.x(), y: r.y(), w: r.width(), h: r.height() }
}

pub fn is_body(el: &Element) -> bool {
    matches!(el.local_name().as_str(), "body" | "html")
}

pub fn children(el: &Element) -> Vec<Element> {
    let list = el.children();
    (0..list.length()).filter_map(|i| list.item(i)).collect()
}

/// Can be seen and picked. Drawings (svg) count as one item, not as their many parts.
pub fn is_item(el: &Element) -> bool {
    let r = rect(el);
    id(el).is_some() && r.w >= 1.0 && r.h >= 1.0 && css(el, "visibility") != "hidden"
}

/// The items under a point, from the largest group to the smallest part. A group that is exactly
/// as big as the one thing inside it is skipped, so a click never seems to do nothing.
pub fn path(doc: &Document, x: f64, y: f64) -> Vec<Element> {
    let mut chain = vec![];
    let mut next = doc.element_from_point(x as f32, y as f32);
    while let Some(el) = next {
        if is_body(&el) {
            break;
        }
        next = el.parent_element();
        if el.local_name() == "svg" {
            chain.clear();
        }
        chain.push(el);
    }
    chain.reverse();
    if let Some(i) = chain.iter().position(|e| e.local_name() == "svg") {
        chain.truncate(i + 1);
    }
    chain.retain(is_item);
    let same = |a: &Element, b: &Element| {
        let (a, b) = (rect(a), rect(b));
        (a.x - b.x).abs() < 1.0 && (a.y - b.y).abs() < 1.0 && (a.w - b.w).abs() < 1.0 && (a.h - b.h).abs() < 1.0
    };
    let mut out: Vec<Element> = vec![];
    for el in chain {
        if out.last().is_some_and(|last| same(last, &el)) {
            out.pop();
        }
        out.push(el);
    }
    out
}

fn inside(outer: &Element, el: &Element) -> bool {
    outer.contains(Some(el))
}

/// What a click selects: an item next to the current one if possible, otherwise the largest group.
pub fn click(path: &[Element], current: Option<&Element>) -> Option<Element> {
    let Some(current) = current else { return path.first().cloned() };
    if path.contains(current) {
        return Some(current.clone());
    }
    path.iter().find(|p| !inside(p, current)).or(path.last()).cloned()
}

/// One level deeper than the current item, at this point.
pub fn deeper(path: &[Element], current: &Element) -> Option<Element> {
    path.iter().find(|p| *p != current && inside(current, p)).cloned()
}

/// The first part inside an item, for the "Go inside" button.
pub fn first_inside(el: &Element) -> Option<Element> {
    if el.local_name() == "svg" {
        return None;
    }
    children(el).into_iter().find_map(|c| if is_item(&c) { Some(c) } else { first_inside(&c) })
}

pub fn parent(el: &Element) -> Option<Element> {
    let mut up = el.parent_element();
    while let Some(p) = up {
        if is_body(&p) {
            return None;
        }
        if is_item(&p) {
            return Some(p);
        }
        up = p.parent_element();
    }
    None
}

/// Text that can be edited in place: words, possibly with links or bold parts inside.
pub fn is_text(el: &Element) -> bool {
    const NO: [&str; 10] = ["svg", "input", "textarea", "select", "img", "picture", "video", "audio", "iframe", "canvas"];
    fn plain(el: &Element) -> bool {
        children(el).iter().all(|c| {
            let tag = c.local_name();
            tag == "br" || (css(c, "display").starts_with("inline") && (NO.contains(&tag.as_str()) || plain(c)))
        })
    }
    !NO.contains(&el.local_name().as_str()) && el.text_content().is_some_and(|t| !t.trim().is_empty()) && plain(el)
}

/// A plain-language name.
pub fn name(el: &Element) -> &'static str {
    match el.local_name().as_str() {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "Heading",
        "button" => "Button",
        "a" => {
            let clear = matches!(css(el, "background-color").as_str(), "rgba(0, 0, 0, 0)" | "transparent");
            if is_text(el) && (!clear || css(el, "border-top-style") != "none") { "Button" } else if is_text(el) { "Link" } else { "Box" }
        }
        "img" | "svg" | "picture" | "canvas" => "Picture",
        "video" => "Video",
        "iframe" | "embed" | "object" => "Embedded item",
        "ul" | "ol" | "dl" => "List",
        "li" => "List item",
        "nav" => "Menu",
        "header" => "Top bar",
        "footer" => "Footer",
        "section" | "article" | "main" | "aside" => "Section",
        "form" => "Form",
        "input" | "textarea" | "select" => "Field",
        "table" => "Table",
        _ if is_text(el) => "Text",
        _ => "Box",
    }
}

/// Replace what is inside an item, but keep the look each part already has on this screen.
pub fn put_html(el: &Element, html: &str) {
    let list = el.query_selector_all("[data-nudge]").unwrap();
    let looks: Vec<(u32, Option<String>)> = (0..list.length())
        .filter_map(|i| Some(list.item(i)?.unchecked_into::<Element>()))
        .filter_map(|e| Some((id(&e)?, e.get_attribute("style"))))
        .collect();
    el.set_inner_html(html);
    for (id, look) in looks {
        if let Ok(Some(part)) = el.query_selector(&format!("[data-nudge=\"{id}\"]")) {
            let _ = match look {
                Some(s) => part.set_attribute("style", &s),
                None => part.remove_attribute("style"),
            };
        }
    }
}

fn walk(node: &Node, f: &mut dyn FnMut(&Node)) {
    let list = node.child_nodes();
    for i in 0..list.length() {
        let c = list.item(i).unwrap();
        f(&c);
        walk(&c, f);
    }
}

/// Remove the spaces and line ends a browser would not show, so editing shows only real ones.
pub fn tidy(el: &Element) {
    let mut last: Option<Node> = None;
    let mut start = true;
    let trim_end = |n: &Option<Node>| {
        if let Some(n) = n {
            let t = n.node_value().unwrap_or_default();
            n.set_node_value(Some(t.trim_end_matches(' ')));
        }
    };
    walk(el, &mut |n| {
        if n.node_type() == Node::TEXT_NODE {
            let mut out = String::new();
            for c in n.node_value().unwrap_or_default().chars() {
                if !matches!(c, ' ' | '\n' | '\t' | '\r') {
                    out.push(c);
                    start = false;
                } else if !start {
                    out.push(' ');
                    start = true;
                }
            }
            n.set_node_value(Some(&out));
            if !out.is_empty() {
                last = Some(n.clone());
            }
        } else if n.node_name() == "BR" {
            trim_end(&last);
            start = true;
        }
    });
    trim_end(&last);
}

/// Turn typed line ends into real line breaks.
pub fn line_breaks(el: &Element) {
    let doc = el.owner_document().unwrap();
    let mut nodes = vec![];
    walk(el, &mut |n| {
        if n.node_type() == Node::TEXT_NODE && n.node_value().is_some_and(|t| t.contains('\n')) {
            nodes.push(n.clone());
        }
    });
    let end = el.text_content().unwrap_or_default().ends_with('\n');
    let count = nodes.len();
    for (i, n) in nodes.into_iter().enumerate() {
        let mut text = n.node_value().unwrap_or_default();
        if i + 1 == count && end {
            text.pop(); // Chrome keeps one extra line end so the cursor has a place to stand.
        }
        let Some(parent) = n.parent_node() else { continue };
        for (k, line) in text.split('\n').enumerate() {
            if k > 0 {
                let _ = parent.insert_before(&doc.create_element("br").unwrap(), Some(&n));
            }
            if !line.is_empty() {
                let _ = parent.insert_before(&doc.create_text_node(line), Some(&n));
            }
        }
        let _ = parent.remove_child(&n);
    }
}

pub fn html(el: &Element) -> HtmlElement {
    el.clone().unchecked_into()
}

/// The numbers of the items directly inside.
pub fn ids(el: &Element) -> Vec<u32> {
    children(el).iter().filter_map(id).collect()
}

/// The numbers of an item and everything in it, in page order.
pub fn all_ids(el: &Element) -> Vec<u32> {
    let list = el.query_selector_all("[data-nudge]").unwrap();
    id(el).into_iter().chain((0..list.length()).filter_map(|i| id(list.item(i)?.unchecked_ref()))).collect()
}

/// The first words of an item, on one line.
pub fn words(el: &Element, most: usize) -> String {
    fn collect(n: &Node, out: &mut String, most: usize) {
        const JOINED: [&str; 12] = ["b", "i", "em", "strong", "span", "u", "s", "small", "sub", "sup", "mark", "bdi"];
        let list = n.child_nodes();
        for c in (0..list.length()).filter_map(|i| list.item(i)) {
            if out.len() > most * 8 {
                return;
            }
            if c.node_type() == Node::TEXT_NODE {
                out.push_str(&c.node_value().unwrap_or_default());
            } else if c.node_type() == Node::ELEMENT_NODE {
                let name = c.unchecked_ref::<Element>().local_name();
                if matches!(name.as_str(), "script" | "style" | "template" | "noscript") {
                    continue;
                }
                // "Shop" and "Contact" next to each other in a menu are two words.
                let apart = !JOINED.contains(&name.as_str());
                if apart {
                    out.push(' ');
                }
                collect(&c, out, most);
                if apart {
                    out.push(' ');
                }
            }
        }
    }
    let mut text = String::new();
    collect(el, &mut text, most);
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > most { one.chars().take(most).collect::<String>().trim_end().to_string() + "…" } else { one }
}
