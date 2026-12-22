//! How an item looks, so it looks the same where it is pasted, even when that page has other CSS.

use crate::edit::Pick;
use crate::item;
use crate::ui::{App, SCREENS};
use js_sys::{Function, Object, Reflect};
use std::collections::BTreeMap;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::*;

const PROPS: &str = "display position top right bottom left z-index float clear visibility opacity overflow-x overflow-y box-sizing \
width height min-width min-height max-width max-height aspect-ratio object-fit object-position vertical-align \
margin-top margin-right margin-bottom margin-left padding-top padding-right padding-bottom padding-left \
border-top-width border-right-width border-bottom-width border-left-width border-top-style border-right-style border-bottom-style border-left-style \
border-top-color border-right-color border-bottom-color border-left-color \
border-top-left-radius border-top-right-radius border-bottom-right-radius border-bottom-left-radius border-collapse border-spacing \
background-color background-image background-size background-position-x background-position-y background-repeat background-clip background-origin \
box-shadow filter backdrop-filter mix-blend-mode isolation clip-path mask-image mask-size mask-position mask-repeat \
transform transform-origin translate rotate scale \
flex-direction flex-wrap flex-grow flex-shrink flex-basis order align-items align-content align-self justify-content justify-items justify-self row-gap column-gap \
grid-template-columns grid-template-rows grid-auto-flow grid-auto-columns grid-auto-rows grid-column-start grid-column-end grid-row-start grid-row-end \
color direction font-family font-size font-weight font-style font-stretch font-variant-numeric line-height letter-spacing word-spacing \
text-align text-indent text-transform text-shadow text-overflow text-wrap-mode text-wrap-style white-space-collapse overflow-wrap word-break \
text-decoration-line text-decoration-color text-decoration-style text-decoration-thickness text-underline-offset \
list-style-type list-style-position list-style-image -webkit-line-clamp -webkit-box-orient -webkit-text-fill-color \
fill stroke stroke-width";

/// An item, and what its CSS draws before and after it.
type Look = [Option<Vec<String>>; 3];

/// One screen: the look of every part, and the size of the whole.
#[derive(Clone, Default)]
pub struct Seen {
    pub parts: Vec<(u32, Look)>,
    size: (f64, f64),
    padding: Vec<String>,
}

const PADDING: [&str; 4] = ["padding-top", "padding-right", "padding-bottom", "padding-left"];

fn tidy(v: String) -> String {
    if v == "matrix(1, 0, 0, 1, 0, 0)" { "none".into() } else { v }
}

/// The values from the CSS itself ("auto", "50%"), not the pixels they gave on that page.
fn read(el: &Element) -> Option<Vec<String>> {
    // These belong to the page's own frame, so "is it a function?" can't be asked in the usual way.
    let part = |of: &JsValue, name: &str| Reflect::get(of, &name.into()).ok().filter(|v| !v.is_undefined());
    let map = part(el, "computedStyleMap")?.unchecked_into::<Function>().call0(el).ok()?;
    let get: Function = part(&map, "get")?.unchecked_into();
    let one = |p: &str| match get.call1(&map, &JsValue::from(p)) {
        Ok(v) if v.is_object() => tidy(String::from(v.unchecked_ref::<Object>().to_string())),
        _ => String::new(),
    };
    Some(PROPS.split_whitespace().map(one).collect())
}

fn read_drawn(el: &Element, which: &str) -> Option<Vec<String>> {
    let win = el.owner_document()?.default_view()?;
    let s = win.get_computed_style_with_pseudo_elt(el, which).ok()??;
    let content = s.get_property_value("content").ok().filter(|c| !matches!(c.as_str(), "none" | "normal" | ""))?;
    let all = PROPS.split_whitespace().map(|p| tidy(s.get_property_value(p).unwrap_or_default()));
    Some(all.chain([content]).collect())
}

fn look(el: &Element) -> Look {
    [read(el), read_drawn(el, "::before"), read_drawn(el, "::after")]
}

pub fn see(el: &Element) -> Seen {
    let list = el.query_selector_all("[data-nudge]").unwrap();
    let all = std::iter::once(el.clone()).chain((0..list.length()).filter_map(|i| Some(list.item(i)?.unchecked_into::<Element>())));
    let r = item::rect(el);
    Seen { parts: all.filter_map(|e| Some((item::id(&e)?, look(&e)))).collect(), size: (r.w, r.h), padding: PADDING.map(|n| item::css(el, n)).to_vec() }
}

impl Seen {
    pub fn text(&self) -> String {
        self.parts.iter().flat_map(|p| p.1.iter().flatten().flatten()).filter(|v| v.contains("blob:")).cloned().collect::<Vec<_>>().join(" ")
    }

    pub fn replace(&mut self, old: &str, new: &str) {
        for v in self.parts.iter_mut().flat_map(|p| p.1.iter_mut().flatten().flatten()).filter(|v| v.contains(old)) {
            *v = v.replace(old, new);
        }
    }
}

/// What has to be set for each part: (number, before or after) -> property -> value.
type Rules = BTreeMap<(u32, usize), BTreeMap<String, String>>;

fn write(rules: &Rules) -> String {
    // Parts with the same look share one rule.
    let mut same: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for ((id, part), set) in rules {
        let body: String = set.iter().map(|(k, v)| format!("{k}:{v}!important;")).collect();
        same.entry(body).or_default().push(format!("[data-nudge=\"{id}\"]{}", ["", "::before", "::after"][*part]));
    }
    same.into_iter().map(|(body, who)| format!("{}{{{body}}}", who.join(","))).collect()
}

fn compare(rules: &mut Rules, id: u32, want: &Look, now: &Look) {
    let names = || PROPS.split_whitespace().chain(["content"]);
    for part in 0..3 {
        let set: Vec<(String, String)> = match (&want[part], &now[part]) {
            (None, Some(_)) if part > 0 => vec![("content".into(), "none".into())],
            (Some(w), None) => names().zip(w).filter(|x| !x.1.is_empty()).map(|(n, v)| (n.into(), v.clone())).collect(),
            (Some(w), Some(n)) => names().zip(w.iter().zip(n)).filter(|(_, (w, n))| w != n && !w.is_empty()).map(|(k, (w, _))| (k.into(), w.clone())).collect(),
            _ => vec![],
        };
        if !set.is_empty() {
            rules.entry((id, part)).or_default().extend(set);
        }
    }
}

impl App {
    /// Compare a pasted item with how it looked where it was copied, and add the CSS that is missing here.
    pub fn keep_look(&self, id: u32, new: &BTreeMap<u32, u32>, seen: &[Seen], moved: bool) {
        let mut all: Vec<Rules> = vec![Rules::new(); SCREENS.len()];
        let show = |all: &[Rules]| {
            let text: Vec<String> = all.iter().map(write).collect();
            if text.iter().any(|t| !t.is_empty()) {
                self.edit(|c| {
                    if let Some(a) = c.added.get_mut(&id) {
                        a.look = text.into();
                    }
                });
            }
        };
        // First the item itself: much of what is inside follows it. Then everything, until nothing differs.
        for round in 0..5 {
            let before = all.clone();
            for (screen, seen) in seen.iter().enumerate() {
                for (old, want) in seen.parts.iter().take(if round == 0 { 1 } else { usize::MAX }) {
                    let n = new[old];
                    if let Some(el) = self.element(Pick { screen, id: n }) {
                        compare(&mut all[screen], n, want, &look(&el));
                    }
                }
            }
            if all != before {
                show(&all);
            } else if round > 0 {
                break;
            }
        }
        if !moved {
            return;
        }
        // A card in a row of cards has its size from that row. Here it has to keep it by itself.
        for tall in [false, true] {
            for (screen, seen) in seen.iter().enumerate() {
                let Some(el) = self.element(Pick { screen, id }) else { continue };
                let (r, (w, h)) = (item::rect(&el), seen.size);
                // Something as wide as the screen should follow the page.
                if w <= 0.0 || h <= 0.0 || w > SCREENS[screen].1.w * 0.85 {
                    continue;
                }
                let set = all[screen].entry((id, 0)).or_default();
                // A percentage would be of another width here.
                for (n, v) in PADDING.iter().zip(&seen.padding) {
                    if item::css(&el, n) != *v {
                        set.insert(n.to_string(), v.clone());
                    }
                }
                if !tall && (r.w - w).abs() > 1.0 {
                    if item::css(&el, "display") == "inline" {
                        set.insert("display".into(), "inline-block".into());
                    }
                    for (k, v) in [("width", format!("{w}px")), ("min-width", "0px".into()), ("max-width", "100%".into()), ("box-sizing", "border-box".into())] {
                        set.insert(k.into(), v);
                    }
                } else if tall && (r.w - w).abs() <= 1.0 && (r.h - h).abs() > 1.0 {
                    for (k, v) in [("height", format!("{h}px")), ("box-sizing", "border-box".into())] {
                        set.insert(k.into(), v);
                    }
                }
            }
            all.iter_mut().for_each(|r| r.retain(|_, set| !set.is_empty()));
            show(&all);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_css() {
        let n = PROPS.split_whitespace().count();
        let plain = vec!["a".to_string(); n];
        let mut gold = plain.clone();
        gold[0] = "flex".into();
        let mut rules = Rules::new();
        compare(&mut rules, 7, &[Some(gold.clone()), None, None], &[Some(plain.clone()), Some(plain.clone()), None]);
        compare(&mut rules, 8, &[Some(gold), None, None], &[Some(plain), None, None]);
        assert_eq!(write(&rules), "[data-nudge=\"7\"]::before{content:none!important;}[data-nudge=\"7\"],[data-nudge=\"8\"]{display:flex!important;}");
    }
}
