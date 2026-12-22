//! Finds which file in the chosen folder a link in the page means.

use std::collections::HashMap;

#[derive(Default)]
pub struct Index {
    paths: Vec<String>,
    exact: HashMap<String, usize>,
    lower: HashMap<String, usize>,
    by_name: HashMap<String, Vec<usize>>,
}

pub fn dir(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

pub fn name(path: &str) -> &str {
    &path[path.rfind('/').map_or(0, |i| i + 1)..]
}

fn join(base: &str, rel: &str) -> String {
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for p in rel.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(a), Some(c)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((a * 16 + c) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// True for links that never point to a file (inline data, page anchors and so on).
pub fn is_inline(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u.is_empty() || ["data:", "blob:", "#", "about:", "javascript:", "mailto:", "tel:"].iter().any(|p| u.starts_with(p))
}

impl Index {
    pub fn new(paths: Vec<String>) -> Self {
        let mut ix = Index::default();
        for (i, p) in paths.iter().enumerate() {
            ix.exact.insert(p.clone(), i);
            ix.lower.entry(p.to_lowercase()).or_insert(i);
            ix.by_name.entry(name(p).to_lowercase()).or_default().push(i);
        }
        ix.paths = paths;
        ix
    }

    /// `base` is the folder of the file that contains the link.
    pub fn find(&self, base: &str, url: &str) -> Option<usize> {
        let url = url.trim();
        if is_inline(url) {
            return None;
        }
        // Pages saved as a single file name their parts by full address.
        if let Some(&i) = self.exact.get(url).or_else(|| self.exact.get(url.split('#').next()?)) {
            return Some(i);
        }
        let bare = &url[..url.find(['?', '#']).unwrap_or(url.len())];
        let web = bare.contains("://") || bare.starts_with("//");
        // Some saved files keep "?" or "%20" in their real name, so try the raw text too.
        for text in [url.to_string(), percent_decode(url), bare.to_string(), percent_decode(bare)] {
            if web {
                break;
            }
            for full in [join(base, &text), join("", &text)] {
                if let Some(&i) = self.exact.get(&full).or_else(|| self.lower.get(&full.to_lowercase())) {
                    return Some(i);
                }
            }
        }
        // Links to the live site: use the file with the same name whose folders match best.
        let path = percent_decode(bare).replace('\\', "/").to_lowercase();
        let same = self.by_name.get(name(&path)).filter(|_| !name(&path).is_empty())?;
        let score = |i: usize| {
            let p = self.paths[i].to_lowercase();
            p.rsplit('/').zip(path.rsplit('/')).take_while(|(a, b)| a == b).count()
        };
        let best = same.iter().map(|&i| score(i)).max()?;
        let mut top = same.iter().filter(|&&i| score(i) == best);
        match (top.next(), top.next()) {
            (Some(&i), None) => Some(i),
            _ => None,
        }
    }
}

/// The type of a file, from its name and first bytes.
pub fn mime(path: &str, data: &[u8]) -> &'static str {
    let head = &data[..data.len().min(300)];
    let sniffed = match head {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'w', b'O', b'F', b'2', ..] => "font/woff2",
        [b'w', b'O', b'F', b'F', ..] => "font/woff",
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', ..] => "image/avif",
        _ if String::from_utf8_lossy(head).contains("<svg") => "image/svg+xml",
        _ => "",
    };
    if !sniffed.is_empty() {
        return sniffed;
    }
    match name(path).rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

/// The text encoding a page or stylesheet declares. Old Hebrew and Arabic pages often are not UTF-8.
pub fn encoding(data: &[u8]) -> String {
    match data {
        [0xEF, 0xBB, 0xBF, ..] => return "utf-8".into(),
        [0xFF, 0xFE, ..] => return "utf-16le".into(),
        [0xFE, 0xFF, ..] => return "utf-16be".into(),
        _ => {}
    }
    let head: String = data[..data.len().min(4096)].iter().map(|&b| b as char).collect::<String>().to_ascii_lowercase();
    if let Some(i) = head.find("charset") {
        let label: String = head[i + 7..]
            .trim_start_matches([' ', '=', '"', '\''])
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .collect();
        if !label.is_empty() && !label.starts_with("utf-16") {
            return label;
        }
    }
    if std::str::from_utf8(data).is_ok() { "utf-8".into() } else { "windows-1252".into() }
}

pub fn base64(data: &[u8]) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn ix() -> Index {
        Index::new(
            ["shop/index.html", "shop/index_files/theme.css", "shop/index_files/my photo.jpg", "shop/index_files/חורף.png", "shop/a/one.png", "shop/b/one.png"]
                .map(String::from)
                .to_vec(),
        )
    }

    #[test]
    fn finds_saved_files() {
        let x = ix();
        assert_eq!(x.find("shop", "./index_files/theme.css"), Some(1));
        assert_eq!(x.find("shop", "index_files/my%20photo.jpg?v=3"), Some(2));
        assert_eq!(x.find("shop", "index_files/%D7%97%D7%95%D7%A8%D7%A3.png"), Some(3));
        assert_eq!(x.find("shop/index_files", "../a/one.png"), Some(4));
        assert_eq!(x.find("shop", "INDEX_FILES/Theme.CSS"), Some(1));
    }

    #[test]
    fn matches_live_links_by_name_only_when_sure() {
        let x = ix();
        assert_eq!(x.find("shop", "https://cdn.example.com/x/theme.css?v=1"), Some(1));
        assert_eq!(x.find("shop", "//cdn.example.com/b/one.png"), Some(5));
        assert_eq!(x.find("shop", "https://cdn.example.com/one.png"), None);
        assert_eq!(x.find("shop", "https://cdn.example.com/"), None);
        assert_eq!(x.find("shop", "data:image/png;base64,AA"), None);
    }

    #[test]
    fn small_helpers() {
        assert_eq!(base64(b"a"), "YQ==");
        assert_eq!(base64(b"abcd"), "YWJjZA==");
        assert_eq!(encoding(b"<meta charset=\"windows-1255\">\xF9"), "windows-1255");
        assert_eq!(encoding("שלום".as_bytes()), "utf-8");
        assert_eq!(mime("x", b"<?xml version='1.0'?><svg>"), "image/svg+xml");
    }
}
