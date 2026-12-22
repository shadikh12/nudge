//! A small made-up shop page, so Nudge can be tried without a saved page.

use crate::import::Source;

macro_rules! built {
    ($($path:literal),* $(,)?) => {
        vec![$((concat!("sample/", $path).to_string(), Source::Built(include_bytes!(concat!("../sample/", $path))))),*]
    };
}

pub fn files() -> Vec<(String, Source)> {
    built!["index.html", "css/shop.css", "css/colors.css", "images/mug.svg", "images/bowl.svg", "images/vase.svg", "images/shelf.svg"]
}
