//! Opens a saved page as a safe copy: real HTML and CSS, no scripts, no internet.

use crate::css::{self, Kind, Viewport};
use crate::files::{self, Index};
use js_sys::{futures::JsFuture, Array, Uint8Array};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Blob, BlobPropertyBag, Document, DomParser, Element, SupportedType, TextDecoder, Url};

/// The frame may only use what is already inside it. This blocks the internet and all scripts.
const SAFETY: &str = "default-src 'none'; img-src blob: data:; media-src blob: data:; font-src data:; style-src 'unsafe-inline'";

/// Rules Nudge adds to its copy. Slow colour or size transitions are off, so edits show at once.
pub const OWN: &str = "noscript{display:none!important}*,*::before,*::after{transition:none!important}\
[contenteditable]{outline:0!important;user-select:text!important;cursor:text!important}";

#[derive(Clone)]
pub enum Source {
    File(web_sys::File),
    /// From work that was saved in the browser.
    Kept(Uint8Array),
    Built(&'static [u8]),
}

pub struct FileSet {
    pub paths: Vec<String>,
    index: Index,
    sources: Vec<Source>,
    /// The files this page really needs, so only those are saved.
    used: RefCell<BTreeSet<usize>>,
}

/// Chrome's "Webpage, Single File".
pub fn is_single(path: &str) -> bool {
    let p = path.to_lowercase();
    p.ends_with(".mhtml") || p.ends_with(".mht")
}

impl FileSet {
    /// Take a single-file page apart: the page first, then its CSS and pictures under their own addresses.
    pub async fn unpack(&self, i: usize) -> Result<FileSet, JsValue> {
        let parts = crate::mhtml::parse(&self.bytes(i).await?).ok_or("not a saved page")?;
        let name = files::name(&self.paths[i]);
        let stem = name.rsplit_once('.').map_or(name, |n| n.0);
        let mut list = vec![];
        for (n, p) in parts.into_iter().enumerate() {
            if n == 0 {
                let mut page = format!("<!-- saved from url=(0){} -->\n", p.place.replace("--", "%2D%2D")).into_bytes();
                page.extend(p.data);
                list.push((format!("{stem}.html"), Source::Kept(Uint8Array::from(&page[..]))));
            } else if p.kind != "text/html" && !p.place.is_empty() {
                list.push((p.place, Source::Kept(Uint8Array::from(&p.data[..]))));
            }
        }
        Ok(FileSet::new(list))
    }

    /// Files from inside a website's project ("{% extends ... %}") only become a page when the site runs.
    pub async fn is_template(&self, i: usize) -> Result<bool, JsValue> {
        let text = self.text(i).await?;
        let mut parts = text.split("{%").skip(1);
        Ok(parts.any(|p| {
            let p = p.trim_start_matches(['-', '+']).trim_start();
            ["extends ", "block ", "include ", "load ", "import ", "from ", "url ", "static ", "csrf_token", "render "].iter().any(|w| p.starts_with(w))
        }))
    }

    pub fn new(list: Vec<(String, Source)>) -> Self {
        let (paths, sources): (Vec<_>, Vec<_>) = list.into_iter().unzip();
        FileSet { index: Index::new(paths.clone()), paths, sources, used: RefCell::default() }
    }

    /// The same files, for another page.
    pub fn fork(&self) -> FileSet {
        FileSet::new(self.paths.iter().cloned().zip(self.sources.iter().cloned()).collect())
    }

    pub async fn bytes(&self, i: usize) -> Result<Vec<u8>, JsValue> {
        self.used.borrow_mut().insert(i);
        match &self.sources[i] {
            Source::Built(b) => Ok(b.to_vec()),
            Source::Kept(b) => Ok(b.to_vec()),
            Source::File(f) => {
                let buffer: JsValue = JsFuture::from(f.array_buffer()).await?.into();
                Ok(Uint8Array::new(&buffer).to_vec())
            }
        }
    }

    pub async fn text(&self, i: usize) -> Result<String, JsValue> {
        let data = self.bytes(i).await?;
        let decoder = TextDecoder::new_with_label(&files::encoding(&data)).or_else(|_| TextDecoder::new())?;
        decoder.decode_with_u8_array(&data)
    }

    /// Pages the person can open. Pages inside "..._files" folders are only parts of another page.
    pub fn pages(&self) -> Vec<usize> {
        let is_page = |p: &str| {
            let p = p.to_lowercase();
            !crate::site::skipped(&p) &&
            (p.ends_with(".html") || p.ends_with(".htm") || is_single(&p))
        };
        let all: Vec<usize> = (0..self.paths.len()).filter(|&i| is_page(&self.paths[i])).collect();
        let main: Vec<usize> =
            all.iter().copied().filter(|&i| !self.paths[i].split('/').rev().skip(1).any(|d| d.ends_with("_files"))).collect();
        let mut out = if main.is_empty() { all } else { main };
        out.sort_by_key(|&i| (self.paths[i].matches('/').count(), self.paths[i].to_lowercase()));
        out
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Missing {
    Picture(String),
    Font(String),
    Style(String),
    Embed(String),
}

/// A stylesheet in the page: where it goes, its text and the folder its links start from.
struct Sheet {
    el: Element,
    text: String,
    base: String,
}

pub struct Page {
    pub title: String,
    pub file: String,
    pub missing: Vec<Missing>,
    /// The same page gives the same key, so earlier work on it can be found.
    pub key: String,
    /// The internet address Chrome wrote into the saved file.
    pub address: Option<String>,
    /// How Nudge put this page together from a website's templates.
    pub built: Option<String>,
    which: usize,
    doc: Document,
    set: Rc<FileSet>,
    sheets: Vec<Sheet>,
    inline: Vec<(Element, String)>,
    medias: Vec<(Element, String)>,
    texts: HashMap<usize, String>,
    assets: HashMap<(usize, Kind), String>,
}

impl Drop for Page {
    fn drop(&mut self) {
        for url in self.assets.values().filter(|u| u.starts_with("blob:")) {
            let _ = Url::revoke_object_url(url);
        }
    }
}

fn all(doc: &Document, selector: &str) -> Vec<Element> {
    let list = doc.query_selector_all(selector).expect("selector");
    (0..list.length()).filter_map(|i| list.item(i)?.dyn_into().ok()).collect()
}

fn attr(el: &Element, name: &str) -> Option<String> {
    el.get_attribute(name).filter(|v| !v.trim().is_empty())
}

fn short(url: &str) -> String {
    let bare = &url[..url.find(['?', '#']).unwrap_or(url.len())];
    let name = files::percent_decode(files::name(bare.trim_end_matches('/')));
    if name.is_empty() { url.chars().take(60).collect() } else { name }
}

/// "https://fonts.googleapis.com/css2?family=Heebo:wght@400&family=Open+Sans" -> Heebo, Open Sans
fn web_fonts(url: &str) -> Vec<String> {
    let Some((_, query)) = url.split_once('?') else { return vec![] };
    query
        .split('&')
        .filter_map(|p| p.strip_prefix("family="))
        .flat_map(|v| v.split('|').map(str::to_string).collect::<Vec<_>>())
        .map(|v| files::percent_decode(v.split(':').next().unwrap_or("")).replace('+', " "))
        .filter(|v| !v.is_empty())
        .collect()
}

fn fingerprint(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// "<!-- saved from url=(0024)https://example.com/shop -->"
fn saved_from(html: &str) -> Option<String> {
    let start = html.get(..html.char_indices().nth(2000).map_or(html.len(), |c| c.0))?;
    let rest = start.split_once("saved from url=(")?.1.split_once(')')?.1;
    let url = rest.split_whitespace().next()?.trim_end_matches("-->");
    url.starts_with("http").then(|| url.to_string())
}

impl Page {
    pub fn files(&self) -> Rc<FileSet> {
        self.set.clone()
    }

    /// The files to keep when saving, always in the same order.
    pub fn used(&self) -> Vec<usize> {
        self.set.used.borrow().iter().copied().collect()
    }

    /// This page's place in that list.
    pub fn which(&self) -> usize {
        self.used().iter().position(|i| *i == self.which).unwrap_or(0)
    }

    /// Pictures in memory: their place in the list of kept files, and their address.
    pub fn pictures(&self) -> Vec<(usize, &str)> {
        let used = self.used();
        let one = |(k, u): (&(usize, Kind), &'_ String)| (k.1 == Kind::Picture).then(|| used.iter().position(|i| *i == k.0)).flatten().zip(Some(u.len())).map(|p| (p.0, k.0));
        self.assets.iter().filter_map(one).map(|(at, i)| (at, self.assets[&(i, Kind::Picture)].as_str())).collect()
    }

    pub fn asset(&self, url: &str) -> Option<(Rc<FileSet>, usize)> {
        self.assets.iter().find(|(_, u)| *u == url).map(|(k, _)| (self.set.clone(), k.0))
    }

    /// The file name of a picture in memory, as seen from the page: "images/mug.svg".
    pub fn asset_name(&self, url: &str) -> Option<String> {
        let (set, i) = self.asset(url)?;
        let path = set.paths[i].as_str();
        let base = files::dir(&self.file);
        Some(path.strip_prefix(base).unwrap_or(path).trim_start_matches('/').to_string())
    }

    /// The number of the last item in the original page.
    pub fn last_id(&self) -> u32 {
        self.doc.query_selector_all("*").map_or(0, |l| l.length())
    }

    /// An item as it was in the original page, and a CSS selector that finds only it.
    pub fn source(&self, id: u32) -> Option<(Element, String)> {
        let el = self.doc.query_selector(&format!("[data-nudge=\"{id}\"]")).ok()??;
        let only = |s: &str| self.doc.query_selector_all(s).is_ok_and(|l| l.length() == 1);
        let mut path = String::new();
        let mut at = el.clone();
        loop {
            let tag = at.local_name();
            let own = at.get_attribute("id").filter(|i| !i.is_empty()).map(|i| format!("#{}", web_sys::css::escape(&i)));
            let class = at.get_attribute("class").unwrap_or_default();
            let names: String = class.split_whitespace().map(|c| format!(".{}", web_sys::css::escape(c))).collect();
            let named = format!("{tag}{names}");
            for start in own.into_iter().chain([named]) {
                let try_ = format!("{start}{path}");
                if only(&try_) {
                    return Some((el, try_));
                }
            }
            let mut n = 1;
            let mut before = at.previous_element_sibling();
            while let Some(b) = before {
                n += (b.local_name() == tag) as u32;
                before = b.previous_element_sibling();
            }
            path = format!(" > {tag}:nth-of-type({n}){path}");
            match at.parent_element() {
                Some(p) => at = p,
                None => return Some((el, path.trim_start_matches(" > ").to_string())),
            }
        }
    }

    pub async fn open(set: Rc<FileSet>, which: usize) -> Result<Page, JsValue> {
        let file = set.paths[which].clone();
        let base = files::dir(&file).to_string();
        let html = set.text(which).await?;
        let doc = DomParser::new()?.parse_from_string(&html, SupportedType::TextHtml)?;
        let mut page = Page {
            title: doc.title(),
            key: format!("{file}|{:016x}", fingerprint(&html)),
            address: saved_from(&html),
            built: crate::site::built(&html),
            which,
            file,
            missing: vec![],
            doc,
            set,
            sheets: vec![],
            inline: vec![],
            medias: vec![],
            texts: HashMap::new(),
            assets: HashMap::new(),
        };
        page.number_items()?;
        page.make_safe()?;
        page.find_styles(&base)?;
        page.load_styles().await?;
        page.load_assets(&base).await?;
        page.connect_media(&base)?;
        let mut seen = HashSet::new();
        page.missing.retain(|m| seen.insert(m.clone()));
        Ok(page)
    }

    /// Give every item a number, so a change can always be traced back to the original file.
    fn number_items(&self) -> Result<(), JsValue> {
        for (i, el) in all(&self.doc, "*").iter().enumerate() {
            el.set_attribute("data-nudge", &i.to_string())?;
        }
        Ok(())
    }

    /// Switch off everything active. Elements stay in place (emptied), because removing them
    /// could change how rules like "last child" apply.
    fn make_safe(&mut self) -> Result<(), JsValue> {
        for el in all(&self.doc, "*") {
            let names: Vec<String> = el.get_attribute_names().iter().filter_map(|n| JsValue::from(n).as_string()).collect();
            for n in names {
                let low = n.to_ascii_lowercase();
                let value = el.get_attribute(&n).unwrap_or_default();
                let runs = value.trim_start().to_ascii_lowercase().starts_with("javascript:");
                if low == "href" && runs {
                    el.set_attribute(&n, "#")?;
                } else if (low.starts_with("on") && el.local_name() != "link") || runs || matches!(low.as_str(), "autofocus" | "autoplay" | "ping" | "nonce") {
                    el.remove_attribute(&n)?;
                }
            }
            match el.local_name().as_str() {
                "script" => {
                    el.set_text_content(None);
                    el.remove_attribute("src")?;
                    el.set_attribute("type", "text/plain")?;
                }
                "noscript" => el.set_text_content(None),
                "meta" => {
                    if let Some(kind) = attr(&el, "http-equiv") {
                        if !kind.eq_ignore_ascii_case("x-ua-compatible") {
                            el.remove_attribute("http-equiv")?;
                            el.remove_attribute("content")?;
                        }
                    }
                }
                "base" => el.remove_attribute("href")?,
                "iframe" | "frame" | "embed" | "object" => {
                    let link = attr(&el, "src").or_else(|| attr(&el, "data"));
                    for n in ["src", "srcdoc", "data"] {
                        el.remove_attribute(n)?;
                    }
                    if let Some(link) = link.filter(|l| !files::is_inline(l)) {
                        self.missing.push(Missing::Embed(link.chars().take(80).collect()));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn find_styles(&mut self, base: &str) -> Result<(), JsValue> {
        for el in all(&self.doc, "style, link") {
            if el.local_name() == "style" {
                let text = el.text_content().unwrap_or_default();
                self.sheets.push(Sheet { el: el.clone(), text, base: base.into() });
                continue;
            }
            let rel = el.get_attribute("rel").unwrap_or_default().to_ascii_lowercase();
            let words: Vec<&str> = rel.split_whitespace().collect();
            // Some sites load a stylesheet as "preload" and switch it on with a script.
            let late = words.contains(&"preload")
                && attr(&el, "as").is_some_and(|a| a.eq_ignore_ascii_case("style"))
                && attr(&el, "onload").is_some();
            let on = (words.contains(&"stylesheet") || late) && !words.contains(&"alternate") && !el.has_attribute("disabled");
            let href = attr(&el, "href");
            if let (true, Some(href)) = (on, href) {
                let style = self.doc.create_element("style")?;
                for n in ["media", "id", "class", "data-nudge"] {
                    if let Some(v) = el.get_attribute(n) {
                        style.set_attribute(n, &v)?;
                    }
                }
                // The "print until loaded" trick: the script would have switched it to all screens.
                if attr(&el, "onload").is_some_and(|o| o.contains("media")) {
                    style.remove_attribute("media")?;
                }
                if let Some(parent) = el.parent_node() {
                    parent.replace_child(&style, &el)?;
                }
                let quoted = href.replace('\\', "\\\\").replace('"', "\\\"");
                self.sheets.push(Sheet { el: style, text: format!("@import url(\"{quoted}\");"), base: base.into() });
            } else {
                for n in ["href", "rel", "onload", "onerror"] {
                    el.remove_attribute(n)?;
                }
            }
        }
        for el in all(&self.doc, "[style]") {
            let text = el.get_attribute("style").unwrap_or_default();
            self.inline.push((el, text));
        }
        for el in all(&self.doc, "style[media], source[media]") {
            let text = el.get_attribute("media").unwrap_or_default();
            self.medias.push((el, text));
        }
        Ok(())
    }

    /// Read every linked stylesheet, and the stylesheets those link to.
    async fn load_styles(&mut self) -> Result<(), JsValue> {
        let mut queue: Vec<(String, String)> = self.sheets.iter().map(|s| (s.text.clone(), s.base.clone())).collect();
        while let Some((text, base)) = queue.pop() {
            for (kind, url) in css::links(&text) {
                if kind != Kind::Style {
                    continue;
                }
                match self.set.index.find(&base, &url) {
                    Some(i) if !self.texts.contains_key(&i) => {
                        let text = self.set.text(i).await?;
                        self.texts.insert(i, text.clone());
                        queue.push((text, files::dir(&self.set.paths[i]).to_string()));
                    }
                    Some(_) => {}
                    None if files::is_inline(&url) => {}
                    None => {
                        let families = web_fonts(&url);
                        if families.is_empty() {
                            self.missing.push(Missing::Style(short(&url)));
                        }
                        self.missing.extend(families.into_iter().map(Missing::Font));
                    }
                }
            }
        }
        Ok(())
    }

    /// Copy every picture and font the stylesheets use into memory.
    async fn load_assets(&mut self, base: &str) -> Result<(), JsValue> {
        let mut texts: Vec<(String, String)> = self.sheets.iter().map(|s| (s.text.clone(), s.base.clone())).collect();
        texts.extend(self.inline.iter().map(|(_, t)| (t.clone(), base.to_string())));
        texts.extend(self.texts.iter().map(|(&i, t)| (t.clone(), files::dir(&self.set.paths[i]).to_string())));
        for (text, base) in texts {
            for (kind, url) in css::links(&text) {
                match (kind, self.set.index.find(&base, &url)) {
                    (Kind::Style, _) => {}
                    (kind, Some(i)) => self.load(i, kind).await?,
                    (Kind::Picture, None) if !files::is_inline(&url) => self.missing.push(Missing::Picture(short(&url))),
                    _ => {}
                }
            }
            for (family, urls) in css::fonts(&text) {
                let found = |u: &String| u.starts_with("data:") || self.set.index.find(&base, u).is_some();
                if !family.is_empty() && !urls.is_empty() && !urls.iter().any(found) {
                    self.missing.push(Missing::Font(family));
                }
            }
        }
        for el in all(&self.doc, "[src],[srcset],[poster],[data-src],[data-srcset],[data-original],[background],image") {
            for url in media_links(&el) {
                if let Some(i) = self.set.index.find(base, &url) {
                    self.load(i, Kind::Picture).await?;
                }
            }
        }
        Ok(())
    }

    async fn load(&mut self, i: usize, kind: Kind) -> Result<(), JsValue> {
        if self.assets.contains_key(&(i, kind)) {
            return Ok(());
        }
        let data = self.set.bytes(i).await?;
        let mime = files::mime(&self.set.paths[i], &data);
        let url = if kind == Kind::Font {
            format!("data:{mime};base64,{}", files::base64(&data))
        } else {
            let options = BlobPropertyBag::new();
            options.set_type(mime);
            let parts = Array::of1(&Uint8Array::from(&data[..]).into());
            Url::create_object_url_with_blob(&Blob::new_with_u8_array_sequence_and_options(&parts, &options)?)?
        };
        self.assets.insert((i, kind), url);
        Ok(())
    }

    fn asset_for(&self, base: &str, kind: Kind, url: &str) -> Option<String> {
        self.assets.get(&(self.set.index.find(base, url)?, kind)).cloned()
    }

    /// Point pictures and videos at the copies in memory.
    fn connect_media(&mut self, base: &str) -> Result<(), JsValue> {
        const XLINK: &str = "http://www.w3.org/1999/xlink";
        for el in all(&self.doc, "img, source, video, audio, track, input[src], image, [background], [poster]") {
            let tag = el.local_name();
            let get = |url: &str| if files::is_inline(url) { Some(url.to_string()) } else { self.asset_for(base, Kind::Picture, url) };
            let mut lost = vec![];
            for n in ["src", "poster", "background"] {
                let Some(url) = attr(&el, n) else { continue };
                match get(&url) {
                    Some(new) => el.set_attribute(n, &new)?,
                    None => {
                        el.remove_attribute(n)?;
                        if tag != "track" {
                            lost.push(url);
                        }
                    }
                }
            }
            if tag == "image" {
                if let Some(url) = attr(&el, "href").or_else(|| el.get_attribute_ns(Some(XLINK), "href")) {
                    el.remove_attribute_ns(Some(XLINK), "href")?;
                    match get(&url) {
                        Some(new) => el.set_attribute("href", &new)?,
                        None => {
                            el.remove_attribute("href")?;
                            lost.push(url);
                        }
                    }
                }
            }
            let set = attr(&el, "srcset").or_else(|| attr(&el, "data-srcset"));
            let kept: Vec<String> = candidates(set.as_deref().unwrap_or(""))
                .into_iter()
                .filter_map(|(url, size)| Some(format!("{} {size}", get(&url)?).trim().to_string()))
                .collect();
            if kept.is_empty() {
                el.remove_attribute("srcset")?;
            } else {
                el.set_attribute("srcset", &kept.join(", "))?;
            }
            if tag == "img" {
                // Pictures that wait for a script before they load: show them now.
                let waiting = attr(&el, "src").is_none_or(|s| s.starts_with("data:"));
                if waiting {
                    if let Some(new) = ["data-src", "data-original"].iter().find_map(|n| get(&attr(&el, n)?)) {
                        el.set_attribute("src", &new)?;
                        lost.clear();
                    }
                }
                el.remove_attribute("loading")?;
                el.remove_attribute("crossorigin")?;
            }
            if kept.is_empty() && tag != "source" {
                self.missing.extend(lost.iter().map(|u| Missing::Picture(short(u))));
            }
        }
        Ok(())
    }

    fn finish_css(&self, text: &str, base: &str, vp: Viewport, open: &mut Vec<usize>) -> String {
        let open = std::cell::RefCell::new(open);
        css::rewrite(text, vp, &|kind, url| self.asset_for(base, kind, url), &|url| {
            let i = self.set.index.find(base, url)?;
            // Two stylesheets that import each other must not loop forever.
            if open.borrow().contains(&i) {
                return None;
            }
            open.borrow_mut().push(i);
            let done = self.finish_css(self.texts.get(&i)?, files::dir(&self.set.paths[i]), vp, &mut open.borrow_mut());
            open.borrow_mut().pop();
            Some(done)
        })
    }

    /// The finished page for one screen size.
    pub fn html(&self, vp: Viewport) -> Result<String, JsValue> {
        for s in &self.sheets {
            let text = self.finish_css(&s.text, &s.base, vp, &mut vec![]);
            s.el.set_text_content(Some(&text.replace("</", "<\\/")));
        }
        for (el, text) in &self.inline {
            el.set_attribute("style", &self.finish_css(text, files::dir(&self.file), vp, &mut vec![]))?;
        }
        for (el, text) in &self.medias {
            el.set_attribute("media", &css::media(text, vp))?;
        }
        let root = self.doc.document_element().ok_or("empty page")?.outer_html();
        let split = root.find("<head").and_then(|h| Some(h + root[h..].find('>')? + 1)).unwrap_or(0);
        let doctype = self.doc.doctype().map_or(String::new(), |d| {
            let (p, s) = (d.public_id(), d.system_id());
            match (p.is_empty(), s.is_empty()) {
                (true, true) => format!("<!DOCTYPE {}>", d.name()),
                (true, false) => format!("<!DOCTYPE {} SYSTEM \"{s}\">", d.name()),
                (false, true) => format!("<!DOCTYPE {} PUBLIC \"{p}\">", d.name()),
                _ => format!("<!DOCTYPE {} PUBLIC \"{p}\" \"{s}\">", d.name()),
            }
        });
        Ok(format!(
            "{doctype}{}<meta http-equiv=\"Content-Security-Policy\" content=\"{SAFETY}\"><style data-nudge-own>{OWN}</style>{}",
            &root[..split],
            &root[split..]
        ))
    }
}

/// "a.jpg 300w, b.jpg 600w" -> [(a.jpg, 300w), (b.jpg, 600w)]
fn candidates(set: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut rest = set.trim_start_matches([',', ' ', '\n', '\t', '\r']);
    while !rest.is_empty() {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let word = &rest[..end];
        let url = word.trim_end_matches(',');
        rest = &rest[end..];
        let mut size = "";
        if url.len() == word.len() {
            let stop = rest.find(',').unwrap_or(rest.len());
            size = rest[..stop].trim();
            rest = &rest[stop..];
        }
        out.push((url.to_string(), size.to_string()));
        rest = rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
    }
    out
}

fn media_links(el: &Element) -> Vec<String> {
    let mut out: Vec<String> = ["src", "poster", "data-src", "data-original", "background"].iter().filter_map(|n| attr(el, n)).collect();
    for n in ["srcset", "data-srcset"] {
        out.extend(candidates(&el.get_attribute(n).unwrap_or_default()).into_iter().map(|c| c.0));
    }
    if el.local_name() == "image" {
        out.extend(attr(el, "href").or_else(|| el.get_attribute_ns(Some("http://www.w3.org/1999/xlink"), "href")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_picture_lists() {
        let c = |s: &str| candidates(s).into_iter().map(|(a, b)| format!("{a}|{b}")).collect::<Vec<_>>();
        assert_eq!(c("a.jpg 300w,\n b.jpg?x=1,2 600w"), ["a.jpg|300w", "b.jpg?x=1,2|600w"]);
        assert_eq!(c("a.jpg, b.jpg 2x"), ["a.jpg|", "b.jpg|2x"]);
        assert!(c(" ").is_empty());
    }

    #[test]
    fn reads_web_font_names() {
        assert_eq!(web_fonts("https://fonts.googleapis.com/css2?family=Heebo:wght@400&family=Open+Sans&display=swap"), ["Heebo", "Open Sans"]);
        assert!(web_fonts("https://x.com/theme.css?v=2").is_empty());
    }
}
