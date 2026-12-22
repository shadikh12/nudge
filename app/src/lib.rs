pub mod changes;
pub mod css;
mod edit;
pub mod files;
pub mod import;
mod item;
mod sample;
pub mod snap;
mod ui;
pub mod view;

use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(start)]
pub fn start() {
    ui::start();
}
