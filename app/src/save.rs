//! Saving by itself, inside this browser on this computer (IndexedDB). Nothing leaves the computer.

use crate::add::{blob_url, Pic};
use crate::changes::Changes;
use crate::import::{FileSet, Page, Source};
use crate::pages::{Batch, Job};
use crate::json::Json;
use crate::ui::{on, App};
use js_sys::{futures::{spawn_local, JsFuture}, Array, Object, Promise, Reflect, Uint8Array};
use std::rc::Rc;
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use web_sys::*;

const NOT_SAVED: &str = "Nudge couldn't save your changes on this computer. Copy them for Claude before you close this window.";

const STORES: [&str; 5] = ["recent", "pages", "changes", "pictures", "site"];

pub fn get(o: &JsValue, k: &str) -> JsValue {
    Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
}
pub fn text(o: &JsValue, k: &str) -> String {
    get(o, k).as_string().unwrap_or_default()
}
pub fn object(items: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in items {
        let _ = Reflect::set(&o, &(*k).into(), v);
    }
    o.into()
}

async fn wait(r: &IdbRequest) -> Result<JsValue, JsValue> {
    let p = Promise::new(&mut |ok, no| {
        let (a, b) = (r.clone(), r.clone());
        let good = Closure::once_into_js(move || drop(ok.call1(&JsValue::NULL, &a.result().unwrap_or(JsValue::UNDEFINED))));
        let bad = Closure::once_into_js(move || drop(no.call1(&JsValue::NULL, &b.error().ok().flatten().map_or(JsValue::NULL, Into::into))));
        r.set_onsuccess(Some(good.unchecked_ref()));
        r.set_onerror(Some(bad.unchecked_ref()));
    });
    Ok(JsFuture::from(p).await?.into())
}

async fn finish(t: &IdbTransaction) -> Result<(), JsValue> {
    let p = Promise::new(&mut |ok, no| {
        let good = Closure::once_into_js(move || drop(ok.call0(&JsValue::NULL)));
        let bad = Closure::once_into_js(move || drop(no.call0(&JsValue::NULL)));
        t.set_oncomplete(Some(good.unchecked_ref()));
        t.set_onerror(Some(bad.unchecked_ref()));
        t.set_onabort(Some(bad.unchecked_ref()));
    });
    JsFuture::from(p).await.map(drop)
}

async fn open() -> Result<IdbDatabase, JsValue> {
    let factory = window().unwrap().indexed_db()?.ok_or("no storage")?;
    let r = factory.open_with_u32("nudge", 2)?;
    let r2 = r.clone();
    let make = Closure::once_into_js(move || {
        if let Ok(db) = r2.result() {
            let db: IdbDatabase = db.unchecked_into();
            for s in STORES {
                let _ = db.create_object_store(s);
            }
        }
    });
    r.set_onupgradeneeded(Some(make.unchecked_ref()));
    Ok(wait(&r).await?.unchecked_into())
}

pub async fn write(items: Vec<(&str, String, JsValue)>) -> Result<(), JsValue> {
    let db = open().await?;
    let names = Array::new();
    items.iter().for_each(|i| { names.push(&i.0.into()); });
    let t = db.transaction_with_str_sequence_and_mode(&names, IdbTransactionMode::Readwrite)?;
    for (store, key, value) in items {
        t.object_store(store)?.put_with_key(&value, &key.into())?;
    }
    let done = finish(&t).await;
    db.close();
    done
}

pub async fn read(store: &str, key: &str) -> Result<JsValue, JsValue> {
    let db = open().await?;
    let v = wait(&db.transaction_with_str(store)?.object_store(store)?.get(&key.into())?).await;
    db.close();
    v
}

async fn recent() -> Result<Vec<JsValue>, JsValue> {
    let db = open().await?;
    let all = wait(&db.transaction_with_str("recent")?.object_store("recent")?.get_all()?).await;
    db.close();
    let mut v: Vec<JsValue> = all?.unchecked_into::<Array>().iter().map(JsValue::from).collect();
    v.sort_by(|a, b| get(b, "at").as_f64().unwrap_or(0.0).total_cmp(&get(a, "at").as_f64().unwrap_or(0.0)));
    Ok(v)
}

async fn remove(key: &str) -> Result<(), JsValue> {
    let db = open().await?;
    let names = Array::new();
    STORES[..4].iter().for_each(|s| { names.push(&(*s).into()); });
    let t = db.transaction_with_str_sequence_and_mode(&names, IdbTransactionMode::Readwrite)?;
    for s in &STORES[..3] {
        t.object_store(s)?.delete(&key.into())?;
    }
    let all = IdbKeyRange::bound(&format!("{key}#").into(), &format!("{key}#\u{ffff}").into())?;
    t.object_store("pictures")?.delete(&all)?;
    let done = finish(&t).await;
    db.close();
    done
}

impl App {
    fn page_key(&self) -> Option<String> {
        self.page.borrow().as_ref().map(|p| p.key.clone())
    }

    /// Addresses of pictures in memory change each time, so saved work uses fixed names for them.
    fn fixed(&self, mut s: String, save: bool) -> String {
        let mut swap = |a: &str, b: &str| {
            let (from, to) = if save { (a, b) } else { (b, a) };
            if s.contains(from) {
                s = s.replace(from, to);
            }
        };
        for (i, p) in self.pics.borrow().iter().enumerate() {
            swap(&p.url, &format!("nudge-picture:{i}:"));
        }
        if let Some(p) = self.page.borrow().as_ref() {
            for (i, url) in p.pictures() {
                swap(url, &format!("nudge-file:{i}:"));
            }
        }
        s
    }

    pub fn save_soon(&self) {
        self.unsaved.set(self.unsaved.get().wrapping_add(1).max(1));
        let seen = self.unsaved.get();
        self.el("saved").set_text_content(Some("Saving…"));
        let app = self.rc();
        let later = Closure::once_into_js(move || {
            if app.unsaved.get() == seen {
                spawn_local(async move { app.save(seen).await });
            }
        });
        let _ = window().unwrap().set_timeout_with_callback_and_timeout_and_arguments_0(later.unchecked_ref(), 150);
    }

    /// Don't wait: used just before another page takes over.
    pub async fn save_now(&self) {
        let seen = self.unsaved.get();
        if seen != 0 {
            self.rc().save(seen).await;
        }
    }

    fn to_save(&self) -> Option<(String, Vec<(&'static str, String, JsValue)>)> {
        let key = self.page_key()?;
        let text = self.fixed(self.history_now().to_json().write(false), true);
        let names: Array = self.pics.borrow().iter().map(|p| JsValue::from(&p.name)).collect();
        let value = object(&[("json", text.into()), ("pictures", names.into())]);
        Some((key.clone(), vec![("changes", key.clone(), value), ("recent", key.clone(), self.summary(&key))]))
    }

    /// Another page takes over now: write this one's last changes in the background.
    pub fn flush(&self) {
        if self.unsaved.replace(0) == 0 {
            return;
        }
        let Some((_, items)) = self.to_save() else { return };
        self.writing.set(self.writing.get() + 1);
        let app = self.rc();
        spawn_local(async move {
            let done = write(items).await;
            app.writing.set(app.writing.get() - 1);
            if let Err(e) = done {
                console::error_1(&e);
                app.toast(NOT_SAVED, false);
            }
        });
    }

    async fn save(self: Rc<Self>, seen: u32) {
        let Some((key, items)) = self.to_save() else { return };
        let ok = write(items).await;
        if self.page_key().as_ref() != Some(&key) || self.unsaved.get() != seen {
            return; // Something newer is on its way.
        }
        match ok {
            Ok(()) => {
                self.unsaved.set(0);
                self.el("saved").set_text_content(Some("Saved on this computer"));
            }
            Err(e) => {
                console::error_1(&e);
                self.el("saved").set_text_content(Some("Not saved"));
                self.toast(NOT_SAVED, false);
            }
        }
    }

    fn summary(&self, key: &str) -> JsValue {
        let count = self.count.get() as f64;
        object(&[("key", key.into()), ("title", self.el("page-name").text_content().unwrap_or_default().into()), ("at", js_sys::Date::now().into()), ("count", count.into())])
    }

    /// Keep a copy of the page itself, so the work can go on another day without choosing the folder again.
    pub async fn keep_page(&self) {
        let Some((key, which, files, set)) = self.page.borrow().as_ref().map(|p| (p.key.clone(), p.which(), p.used(), p.files())) else { return };
        let recent = self.summary(&key);
        let work = async {
            let (paths, datas) = (Array::new(), Array::new());
            for i in files {
                paths.push(&(&set.paths[i]).into());
                datas.push(&Uint8Array::from(&set.bytes(i).await?[..]).into());
            }
            let value = object(&[("paths", paths.into()), ("files", datas.into()), ("which", (which as f64).into())]);
            write(vec![("pages", key.clone(), value), ("recent", key.clone(), recent)]).await
        };
        if let Err(e) = work.await {
            console::error_1(&e);
            self.toast("Nudge couldn't keep a copy of this page. Your changes will be lost when you close this window, so copy them for Claude first.", false);
        }
    }

    pub fn keep_picture(&self, name: &str, mime: &str, data: &[u8]) {
        let Some(key) = self.page_key() else { return };
        let n = self.pics.borrow().len();
        let value = object(&[("name", name.into()), ("mime", mime.into()), ("data", Uint8Array::from(data).into())]);
        let app = self.rc();
        spawn_local(async move {
            if let Err(e) = write(vec![("pictures", format!("{key}#{n}"), value)]).await {
                console::error_1(&e);
                app.toast("Nudge couldn't save this picture on this computer.", false);
            }
        });
    }

    /// Earlier work on this page, if there is any. Its pictures go back into memory.
    pub async fn earlier(&self, page: &Page) -> Result<Option<(Json, Vec<Pic>)>, JsValue> {
        let saved = read("changes", &page.key).await?;
        let Some(json) = Json::parse(&text(&saved, "json")) else { return Ok(None) };
        let count = get(&saved, "pictures").dyn_into::<Array>().map_or(0, |a| a.length());
        let mut pics = vec![];
        for n in 0..count {
            let p = read("pictures", &format!("{}#{n}", page.key)).await?;
            let data = get(&p, "data").dyn_into::<Uint8Array>().map_or(vec![], |d| d.to_vec());
            let mime = text(&p, "mime");
            pics.push(Pic { url: blob_url(&data, &mime)?, name: text(&p, "name"), mime, data });
        }
        Ok(Some((json, pics)))
    }

    /// Saved work, ready to show. Call after the page itself is in place.
    pub fn revive(&self, json: &Json) -> Option<Changes> {
        Changes::from_json(&Json::parse(&self.fixed(json.write(false), false))?)
    }

    pub async fn open_kept(&self, key: &str) -> Result<(), JsValue> {
        let p = read("pages", key).await?;
        let list = |k: &str| get(&p, k).dyn_into::<Array>().map(|a| a.iter().map(JsValue::from).collect::<Vec<JsValue>>());
        let (paths, files) = (list("paths")?, list("files")?);
        let all = paths.iter().zip(files).map(|(p, f)| (p.as_string().unwrap_or_default(), Source::Kept(f.unchecked_into()))).collect();
        let page = Page::open(Rc::new(FileSet::new(all)), get(&p, "which").as_f64().unwrap_or(0.0) as usize).await?;
        self.show_with_earlier(page, false).await
    }

    /// When Nudge starts: go on with the pages that were open.
    pub fn open_last(&self) {
        let app = self.rc();
        spawn_local(async move {
            let last = match app.last_open().await {
                Some(b) => b,
                None => {
                    let all = recent().await.unwrap_or_default();
                    Batch { jobs: all.first().map(|f| Job::Saved(text(f, "key"))).into_iter().collect(), front: None }
                }
            };
            app.load_site().await;
            if last.jobs.is_empty() {
                app.show_site();
                app.show_recent();
            } else {
                app.open_jobs(last);
            }
        });
    }

    pub fn show_recent(&self) {
        let app = self.rc();
        spawn_local(async move {
            let all = recent().await.unwrap_or_default();
            let box_ = app.el("recent-list");
            box_.set_text_content(None);
            app.show("recent", !all.is_empty());
            // The newest ones, and every page with changes.
            for (_, r) in all.iter().enumerate().filter(|(i, r)| *i < 8 || get(r, "count").as_f64().unwrap_or(0.0) > 0.0) {
                let (key, title) = (text(r, "key"), text(r, "title"));
                let n = get(r, "count").as_f64().unwrap_or(0.0);
                let when = js_sys::Date::new(&get(r, "at")).to_locale_date_string("en-GB", &JsValue::UNDEFINED).as_string().unwrap_or_default();
                let row = app.doc.create_element("div").unwrap();
                let open = app.doc.create_element("button").unwrap();
                open.set_inner_html("<b dir=\"auto\"></b><span></span>");
                open.first_element_child().unwrap().set_text_content(Some(&title));
                let count = if n == 0.0 { "no changes".to_string() } else if n == 1.0 { "1 change".into() } else { format!("{n} changes") };
                open.last_element_child().unwrap().set_text_content(Some(&format!("{count}, {when}")));
                let (a, k) = (app.clone(), key.clone());
                on::<Event>(&open, "click", move |_| a.open_jobs(Batch { jobs: vec![Job::Saved(k.clone())], front: None }));
                let drop_ = app.doc.create_element("button").unwrap();
                drop_.set_text_content(Some("Remove"));
                let _ = drop_.set_attribute("aria-label", &format!("Remove {title} from this list"));
                let (a, k) = (app.clone(), key.clone());
                let b = drop_.clone();
                on::<Event>(&drop_, "click", move |_| {
                    // Removing deletes the saved changes, so it takes a second press.
                    if b.class_name() != "sure" {
                        b.set_class_name("sure");
                        b.set_text_content(Some("Delete my changes?"));
                        return;
                    }
                    let (a, k) = (a.clone(), k.clone());
                    spawn_local(async move {
                        let _ = remove(&k).await;
                        a.show_recent();
                    });
                });
                let _ = row.append_with_node_2(&open, &drop_);
                let _ = box_.append_child(&row);
            }
        });
    }
}
