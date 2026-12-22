pub mod css;
pub mod files;
pub mod import;
mod sample;
mod ui;
pub mod view;

use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(start)]
pub fn start() {
    ui::start();
}
