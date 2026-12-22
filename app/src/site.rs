//! A whole website project (templates + static files): finds its pages and puts each one together with its CSS.

use crate::files;
use crate::import::{FileSet, Page, Source};
use crate::jinja::{words, Maker, Words};
use crate::save::{read, text, write, get, object};
use crate::ui::{on, App};
use js_sys::{futures::spawn_local, Array, Uint8Array};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::*;

const PIECE: &str = "nudge-piece.html";
/// Folders of tools, not of the website itself.
const SKIP: [&str; 9] = ["node_modules", "venv", "env", "__pycache__", "site-packages", "bower_components", "dist-info", "tests", "test"];
const KEEP: [&str; 21] = [
    "html", "htm", "css", "png", "jpg", "jpeg", "webp", "gif", "svg", "avif", "ico", "bmp", "woff", "woff2", "ttf", "otf", "eot", "mp4", "webm", "py", "jinja",
];

/// Hidden folders and files (like .git and .env) are never opened.
pub fn skipped(path: &str) -> bool {
    path.split('/').any(|p| p.starts_with('.') || SKIP.contains(&p))
}

fn ending(path: &str) -> String {
    files::name(path).rsplit_once('.').map_or(String::new(), |x| x.1.to_ascii_lowercase())
}

/// Where the website starts: the folder that holds "templates".
fn root_of<'a>(paths: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for p in paths.filter(|p| ending(p) == "html" && !skipped(p)) {
        if let Some(i) = format!("/{p}").find("/templates/") {
            *count.entry(&p[..i.min(p.len())]).or_default() += 1;
        }
    }
    count.into_iter().max_by_key(|x| x.1).map(|x| x.0.trim_end_matches('/').to_string())
}

fn is_lang(s: &str) -> bool {
    (s.len() == 2 && s.bytes().all(|b| b.is_ascii_lowercase())) || (s.len() == 5 && matches!(s.as_bytes()[2], b'-' | b'_'))
}

pub fn lang_name(l: &str) -> &str {
    match l {
        "en" => "English",
        "he" | "iw" => "עברית",
        "ar" => "العربية",
        "ru" => "Русский",
        "fr" => "Français",
        "es" => "Español",
        "de" => "Deutsch",
        l => l,
    }
}

/// "pages/about-us.html" → "About us".
fn title(path: &str) -> String {
    let stem = files::name(path).rsplit_once('.').map_or(path, |x| x.0).replace(['-', '_'], " ");
    let mut c = stem.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

pub struct Site {
    pub name: String,
    pub at: f64,
    files: Vec<(String, Source)>,
}

/// What Nudge read from the website's files.
pub struct Known {
    sources: HashMap<String, String>,
    words: Words,
    /// The CSS has separate light and dark colours.
    themes: bool,
    pub langs: Vec<String>,
}

impl Site {
    pub fn from(list: &[(String, Source)]) -> Option<Site> {
        let root = root_of(list.iter().map(|x| x.0.as_str()))?;
        let start = if root.is_empty() { String::new() } else { format!("{root}/") };
        let files = list
            .iter()
            .filter_map(|(p, s)| {
                let p = p.strip_prefix(&start)?;
                let small = if let Source::File(f) = s { f.size() < 12e6 } else { true };
                (small && !skipped(p) && KEEP.contains(&ending(p).as_str()) && (ending(p) != "py" || p.matches('/').count() < 3)).then(|| (p.to_string(), s.clone()))
            })
            .collect();
        let name = if root.is_empty() { "your website" } else { files::name(&root) };
        Some(Site { name: name.into(), at: js_sys::Date::now(), files })
    }

    fn templates(&self) -> impl Iterator<Item = &str> {
        self.files.iter().filter_map(|f| f.0.strip_prefix("templates/"))
    }

    /// The language folder of a template, and its name without it.
    fn split(name: &str) -> (Option<&str>, &str) {
        match name.split_once('/') {
            Some((l, rest)) if is_lang(l) => (Some(l), rest),
            _ => (None, name),
        }
    }

    /// The pages a visitor can see. Building blocks of other pages are left out.
    pub fn pages(&self) -> Vec<String> {
        let part = |n: &str| {
            let stem = files::name(n).rsplit_once('.').map_or("", |x| x.0).to_ascii_lowercase();
            stem.starts_with('_') || stem.ends_with("base") || stem.ends_with("layout") || stem.contains("email")
                || n.split('/').rev().skip(1).any(|d| ["partials", "includes", "components", "macros", "emails", "email", "snippets"].contains(&d))
        };
        let mut all: Vec<String> = self.templates().map(|n| Self::split(n).1.to_string()).filter(|n| !part(n)).collect();
        let home = |n: &str| ["landing", "home", "index"].iter().any(|h| files::name(n).to_ascii_lowercase().starts_with(h)) && !n.starts_with("admin");
        let place = |n: &str| match n.split('/').next().unwrap_or("") {
            "pages" => 0,
            "shop" => 1,
            d if d.starts_with("admin") => 4,
            "errors" => 5,
            _ => 2,
        };
        all.sort_by_key(|n| (!home(n), place(n), n.to_lowercase()));
        all.dedup();
        all
    }

    pub async fn learn(&self) -> Result<Known, JsValue> {
        let set = FileSet::new(self.files.clone());
        let mut k = Known { sources: HashMap::new(), words: Words::new(), themes: false, langs: vec![] };
        for (i, p) in set.paths.iter().enumerate() {
            match ending(p).as_str() {
                "html" | "htm" | "jinja" => {
                    if let Some(n) = p.strip_prefix("templates/") {
                        k.sources.insert(n.into(), set.text(i).await?);
                    }
                }
                "py" => words(&set.text(i).await?, &mut k.words),
                "css" => k.themes |= set.text(i).await?.contains("[data-theme="),
                _ => {}
            }
        }
        let mut langs: Vec<String> = k.words.keys().cloned().chain(self.templates().filter_map(|n| Self::split(n).0.map(String::from))).collect();
        if !langs.is_empty() {
            langs.push("en".into());
        }
        langs.sort_by_key(|l| (l != "en", l != "he", l.clone()));
        langs.dedup();
        k.langs = langs;
        Ok(k)
    }

    /// Put a page together. The result is a set of files with the finished page in it.
    fn make(&self, k: &Known, name: &str, lang: &str, light: bool) -> Result<(FileSet, usize), String> {
        let mut maker = Maker::default();
        maker.sources = k.sources.clone();
        maker.words = k.words.clone();
        maker.lang = lang.into();
        let mut seen = std::collections::BTreeSet::new();
        for (p, _) in &self.files {
            if ["png", "jpg", "jpeg", "webp", "avif"].contains(&ending(p).as_str()) {
                maker.all_files.insert(p.clone());
            }
        }
        // One picture for each product: their names start with the product's number.
        for p in maker.all_files.iter().filter(|p| p.contains("product") && p.contains('/')) {
            if seen.insert(files::name(p).split(['_', '-']).next().unwrap_or("").to_string()) {
                maker.pictures.push(p.clone());
            }
        }
        let mut show = name.to_string();
        let source = k.sources.get(name).ok_or("the page is not in the templates folder")?;
        let whole = source.contains("{% extends") || source.contains("{%- extends") || source.to_ascii_lowercase().contains("<html");
        if !whole && k.sources.contains_key("base.html") {
            // A piece of a page: show it inside the website's usual frame.
            maker.sources.insert(PIECE.into(), format!("{{% extends 'base.html' %}}{{% block content %}}{{% include '{name}' %}}{{% endblock %}}"));
            show = PIECE.into();
        }
        let mut html = maker.page(&show)?;
        if k.themes {
            if let Some(i) = html.find("<html").filter(|i| !html[*i..].split('>').next().unwrap_or("").contains("data-theme")) {
                html.insert_str(i + 5, if light { " data-theme=\"light\"" } else { " data-theme=\"dark\"" });
            }
        }
        let used: Vec<String> = maker.used.borrow().iter().filter(|u| *u != name && *u != PIECE).map(|u| format!("templates/{u}")).collect();
        let about = format!(
            "<!-- nudge built: language {lang}{}; also {}{} -->\n",
            if !k.themes { "" } else if light { ", light colours" } else { ", dark colours" },
            if used.is_empty() { "nothing else".into() } else { used.join(", ") },
            if maker.examples.get() { "; examples" } else { "" }
        );
        let file = format!("templates/{name}");
        let mut list: Vec<(String, Source)> = self.files.iter().filter(|f| !f.0.starts_with("templates/") && ending(&f.0) != "py").cloned().collect();
        list.push((file, Source::Kept(Uint8Array::from((about + &html).as_bytes()))));
        let at = list.len() - 1;
        Ok((FileSet::new(list), at))
    }
}

/// A template the person picked by itself, with the text it has now.
pub struct Lone {
    pub name: String,
    pub text: String,
}

/// Which of the website's templates this file is.
fn which(k: &Known, lone: &Lone) -> Option<String> {
    let lines: std::collections::HashSet<&str> = lone.text.lines().map(str::trim).filter(|l| l.len() > 8).collect();
    k.sources
        .iter()
        .filter(|s| files::name(s.0).eq_ignore_ascii_case(files::name(&lone.name)))
        .map(|(n, t)| (t.lines().filter(|l| lines.contains(l.trim())).count(), std::cmp::Reverse(n)))
        .max()
        .map(|x| x.1 .0.clone())
}

impl App {
    /// The person chose the website's folder.
    pub fn take_site(&self, site: Site) {
        self.busy("Reading your website…");
        let app = self.rc();
        spawn_local(async move {
            let known = match site.learn().await {
                Ok(k) => k,
                Err(e) => {
                    console::error_1(&e);
                    return app.say("Nudge couldn't read this folder. Try choosing it again.");
                }
            };
            let site = Rc::new(site);
            app.use_site(site.clone(), known);
            // Keep a copy, so next time the folder isn't needed.
            let (paths, datas) = (Array::new(), Array::new());
            for (p, s) in &site.files {
                paths.push(&p.into());
                datas.push(&match s {
                    Source::File(f) => f.clone().into(),
                    Source::Kept(b) => b.clone().into(),
                    Source::Built(b) => Uint8Array::from(*b).into(),
                });
            }
            let value = object(&[("name", (&site.name).into()), ("at", site.at.into()), ("paths", paths.into()), ("files", datas.into())]);
            if let Err(e) = write(vec![("site", "site".into(), value)]).await {
                console::warn_1(&e);
                app.toast("Nudge couldn't keep a copy of your website, so it will ask for the folder again next time.", false);
            }
        });
    }

    /// When Nudge starts: the website that was chosen before.
    pub async fn load_site(self: &Rc<Self>) {
        if self.site.borrow().is_some() {
            return;
        }
        let work = async {
            let v = read("site", "site").await?;
            let list = |k: &str| get(&v, k).dyn_into::<Array>().map(|a| a.iter().map(JsValue::from).collect::<Vec<JsValue>>());
            let files = list("paths")?.iter().zip(list("files")?).map(|(p, f)| {
                (p.as_string().unwrap_or_default(), if f.is_instance_of::<Uint8Array>() { Source::Kept(f.unchecked_into()) } else { Source::File(f.unchecked_into()) })
            }).collect();
            let site = Site { name: text(&v, "name"), at: get(&v, "at").as_f64().unwrap_or(0.0), files };
            let known = site.learn().await?;
            let choice = read("site", "choice").await?;
            if let Some(l) = get(&choice, "lang").as_string() {
                *self.lang.borrow_mut() = l;
            }
            self.light.set(get(&choice, "light").is_truthy());
            Ok::<_, JsValue>((site, known))
        };
        if let Ok((site, known)) = work.await {
            if self.site.borrow().is_none() {
                *self.site.borrow_mut() = Some((Rc::new(site), Rc::new(known)));
            }
        }
    }

    fn use_site(self: &Rc<Self>, site: Rc<Site>, known: Known) {
        *self.site.borrow_mut() = Some((site, Rc::new(known)));
        self.show("message", false);
        if let Some(lone) = self.waiting.take() {
            return self.open_lone(lone);
        }
        self.show("start", true);
        self.show_site();
        let _ = self.el("page-search").focus();
        self.el("choose-page").scroll_into_view();
    }

    /// The list of the website's pages, with language and colours.
    pub fn show_site(self: &Rc<Self>) {
        let Some((site, known)) = self.site.borrow().clone() else { return };
        self.show("choose-page", true);
        self.show("page-options", true);
        self.show("site-again", true);
        self.el("pages-title").set_text_content(Some(&format!("Pages of {}", site.name)));
        let day = js_sys::Date::new(&site.at.into());
        let when = format!("{} at {:02}:{:02}", String::from(day.to_locale_date_string("en-GB", &JsValue::UNDEFINED)), day.get_hours(), day.get_minutes());
        self.el("site-when").set_text_content(Some(&format!("Nudge read this folder on {when}. After Claude changes your website, press the button to get the new version.")));

        if !known.langs.is_empty() && !known.langs.contains(&*self.lang.borrow()) {
            *self.lang.borrow_mut() = known.langs[0].clone();
        }
        let choices = |id: &str, all: Vec<(String, String, bool)>, pick: fn(&App, &str)| {
            let box_ = self.el(id);
            box_.set_text_content(None);
            self.show(id, all.len() > 1);
            for (value, label, on_) in all {
                let b = self.doc.create_element("button").unwrap();
                b.set_text_content(Some(&label));
                let _ = b.set_attribute("aria-pressed", if on_ { "true" } else { "false" });
                let (app, id) = (self.clone(), id.to_string());
                on::<Event>(&b, "click", move |_| {
                    pick(&app, &value);
                    app.show_site();
                    // The buttons were made anew; keep the keyboard where it was.
                    if let Ok(Some(b)) = app.el(&id).query_selector("[aria-pressed=true]") {
                        let _ = b.unchecked_into::<HtmlElement>().focus();
                    }
                    let value = object(&[("lang", (&*app.lang.borrow()).into()), ("light", app.light.get().into())]);
                    spawn_local(async move { let _ = write(vec![("site", "choice".into(), value)]).await; });
                });
                let _ = box_.append_child(&b);
            }
        };
        let now = self.lang.borrow().clone();
        choices("page-lang", known.langs.iter().map(|l| (l.clone(), lang_name(l).to_string(), *l == now)).collect(), |a, l| *a.lang.borrow_mut() = l.into());
        let light = self.light.get();
        let themes = if known.themes { vec![("dark".into(), "Dark page".into(), !light), ("light".into(), "Light page".into(), light)] } else { vec![] };
        choices("page-theme", themes, |a, t| a.light.set(t == "light"));

        let box_ = self.el("pages");
        box_.set_text_content(None);
        for name in site.pages() {
            let b = self.doc.create_element("button").unwrap();
            b.set_inner_html("<b></b><span></span>");
            b.first_element_child().unwrap().set_text_content(Some(&title(&name)));
            b.last_element_child().unwrap().set_text_content(Some(&name));
            let app = self.clone();
            on::<Event>(&b, "click", move |_| {
                let lang = app.lang.borrow().clone();
                let own = format!("{lang}/{name}");
                let has = app.site.borrow().as_ref().is_some_and(|s| s.1.sources.contains_key(&own));
                app.open_template(if has { own } else { name.clone() });
            });
            let _ = box_.append_child(&b);
        }
        self.search_pages();
    }

    pub fn search_pages(&self) {
        let q = self.el("page-search").unchecked_into::<HtmlInputElement>().value().trim().to_lowercase();
        let all = self.el("pages").children();
        let mut n = 0;
        for i in 0..all.length() {
            let b: HtmlElement = all.item(i).unwrap().unchecked_into();
            let yes = b.text_content().unwrap_or_default().to_lowercase().contains(&q);
            b.set_hidden(!yes);
            n += yes as usize;
        }
        self.show("no-pages", n == 0);
    }

    fn open_template(self: &Rc<Self>, name: String) {
        let Some((site, known)) = self.site.borrow().clone() else { return };
        self.busy("Putting the page together…");
        let app = self.clone();
        spawn_local(async move {
            let lang = app.lang.borrow().clone();
            let lang = if lang.is_empty() { "en".to_string() } else { lang };
            let (set, at) = match site.make(&known, &name, &lang, app.light.get()) {
                Ok(x) => x,
                Err(e) => {
                    console::error_1(&e.as_str().into());
                    app.say(&format!("Nudge couldn't put this page together ({e}). Open it in Chrome as a visitor and save it with Ctrl + S as “Webpage, Single File” instead."));
                    return;
                }
            };
            app.open_set(Rc::new(set), at).await;
        });
    }

    /// A template file without the rest of its website.
    pub fn open_lone(self: &Rc<Self>, lone: Lone) {
        let app = self.clone();
        spawn_local(async move {
            app.load_site().await;
            let Some((site, known)) = app.site.borrow().clone() else {
                app.say(&format!("“{}” is one part of your website; its CSS and Tailwind are in other folders. Press “Choose your website's folder” once, and this page opens by itself with everything. After that you can open any page directly.", files::name(&lone.name)));
                *app.waiting.borrow_mut() = Some(lone);
                let _ = app.el("choose-folder").focus();
                return;
            };
            let Some(name) = which(&known, &lone) else {
                app.say(&format!("“{}” is not in {}, the website folder Nudge knows. Choose the folder of the website it belongs to.", files::name(&lone.name), site.name));
                *app.waiting.borrow_mut() = Some(lone);
                return;
            };
            // The picked file may be newer than the copy of the website.
            let mut fresh = Known { sources: known.sources.clone(), words: known.words.clone(), themes: known.themes, langs: known.langs.clone() };
            fresh.sources.insert(name.clone(), lone.text);
            let (own, plain) = Site::split(&name);
            if let Some(l) = own {
                *app.lang.borrow_mut() = l.into();
            } else if known.sources.contains_key(&format!("{}/{plain}", app.lang.borrow())) {
                *app.lang.borrow_mut() = "en".into();
            } else if app.lang.borrow().is_empty() {
                *app.lang.borrow_mut() = known.langs.first().cloned().unwrap_or("en".into());
            }
            *app.site.borrow_mut() = Some((site, Rc::new(fresh)));
            app.open_template(name);
        });
    }
}

/// What Nudge wrote at the top of a page it put together.
pub fn built(html: &str) -> Option<String> {
    Some(html.strip_prefix("<!-- nudge built: ")?.split_once(" -->")?.0.to_string())
}

impl Page {
    /// For Claude: where this page comes from.
    pub fn origin(&self) -> Option<String> {
        let b = self.built.as_ref()?;
        let mut parts = b.split("; ");
        let how = parts.next().unwrap_or("");
        let also = parts.next().unwrap_or("").trim_start_matches("also ");
        let mut t = format!("This page is the template {} ({how}). It is made together with: {also}. An item that is not in the page's own template is in one of those; a change there affects every page that uses it.\n", self.file);
        if parts.next().is_some() {
            t += "Product names, prices and pictures in it can be examples that Nudge made up, so match those items by their tag and classes, and change the template or CSS, not the data.\n";
        }
        Some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_website() {
        let p = ["shop/node_modules/a/templates/x.html", "shop/templates/base.html", "shop/templates/he/a.html", "shop/static/css/o.css", "shop/old/templates/z.html"];
        assert_eq!(root_of(p.into_iter()).as_deref(), Some("shop"));
        assert_eq!(root_of(["templates/a.html"].into_iter()).as_deref(), Some(""));
        assert_eq!(root_of(["saved/shop.html", "saved/shop_files/a.css"].into_iter()), None);
        assert!(skipped("shop/.env") && skipped("shop/.git/x.html") && !skipped("shop/static/a.css"));
        assert_eq!(title("pages/about-us.html"), "About us");
        assert_eq!(Site::split("he/pages/a.html"), (Some("he"), "pages/a.html"));
        assert_eq!(built("<!-- nudge built: language he; also templates/base.html -->\n<html>").unwrap(), "language he; also templates/base.html");
    }
}
