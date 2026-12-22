mod add;
pub mod changes;
mod clip;
pub mod color;
pub mod css;
pub mod describe;
mod edit;
mod export;
pub mod files;
pub mod import;
mod item;
pub mod jinja;
pub mod json;
pub mod mhtml;
mod layers;
mod panel;
mod look;
mod pages;
mod png;
mod sample;
mod save;
pub mod snap;
mod site;
mod state;
mod ui;
pub mod view;

use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(start)]
pub fn start() {
    ui::start();
}
