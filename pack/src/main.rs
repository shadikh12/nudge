//! Builds the Rust app for the browser and packs everything into one file: nudge.html.
//! Run with: cargo run -p pack

use std::{fs, path::Path, process::Command};
use wasm_bindgen_cli_support::Bindgen;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    // Temporary build files. Set CARGO_TARGET_DIR to a short path if Windows says a path is too long.
    let temp = std::env::var_os("CARGO_TARGET_DIR").map_or(root.join("target"), Into::into);
    let hidden: Vec<String> = ["CARGO_HOME", "USERPROFILE", "HOME"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .map(|dir| format!("--remap-path-prefix={dir}=~"))
        .collect();
    let ok = Command::new(env!("CARGO"))
        .current_dir(root)
        // Keep this computer's folder names out of the finished file.
        .env("CARGO_ENCODED_RUSTFLAGS", hidden.join("\u{1f}"))
        .args(["build", "-p", "nudge", "--release", "--target", "wasm32-unknown-unknown"])
        .status()
        .expect("could not start cargo")
        .success();
    assert!(ok, "the app did not compile");

    let out = temp.join("packed");
    Bindgen::new()
        .input_path(temp.join("wasm32-unknown-unknown/release/nudge.wasm"))
        .no_modules(true)
        .expect("page mode")
        .typescript(false)
        .remove_name_section(true)
        .remove_producers_section(true)
        .generate(&out)
        .expect("could not connect Rust to the browser");

    let ui = root.join("app/ui");
    let read = |p: &Path| fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    // A closing script tag inside the code would end the block early.
    let js = read(&out.join("nudge.js")).replace("</script", "<\\/script");
    let wasm = fs::read(out.join("nudge_bg.wasm")).expect("wasm");
    let page = read(&ui.join("page.html"))
        .replace("/*STYLE*/", &read(&ui.join("style.css")))
        .replace("/*GLUE*/", &js)
        .replace("WASM_BASE64", &base64(&wasm));
    let target = root.join("nudge.html");
    fs::write(&target, &page).expect("could not write nudge.html");
    println!("nudge.html: {} KB (Rust part {} KB)", page.len() / 1024, wasm.len() / 1024);
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { T[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}
