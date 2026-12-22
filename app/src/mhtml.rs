//! Reads Chrome's "Webpage, Single File" (.mhtml): the page, its CSS and its pictures in one file.

pub struct Part {
    /// The address the page uses for this part.
    pub place: String,
    pub kind: String,
    pub data: Vec<u8>,
}

fn find(data: &[u8], what: &[u8], from: usize) -> Option<usize> {
    let first = *what.first()?;
    let mut at = from;
    while at + what.len() <= data.len() {
        at += data[at..].iter().position(|b| *b == first)?;
        if data[at..].starts_with(what) {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// The header lines at the start, and where the rest begins. A long header continues on the next line.
fn headers(data: &[u8]) -> (Vec<(String, String)>, usize) {
    let mut out: Vec<(String, String)> = vec![];
    let mut at = 0;
    while at < data.len() {
        let end = find(data, b"\n", at).unwrap_or(data.len());
        let line = String::from_utf8_lossy(&data[at..end]).trim_end().to_string();
        at = (end + 1).min(data.len());
        if line.is_empty() {
            break;
        }
        match line.split_once(':') {
            Some((name, value)) if !line.starts_with([' ', '\t']) => out.push((name.to_ascii_lowercase(), value.trim().into())),
            _ => {
                if let Some(last) = out.last_mut() {
                    last.1 += line.trim_start();
                }
            }
        }
    }
    (out, at)
}

fn quoted(data: &[u8]) -> Vec<u8> {
    let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16));
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < data.len() {
        if data[i] == b'=' {
            if let (Some(a), Some(b)) = (hex(data.get(i + 1)), hex(data.get(i + 2))) {
                out.push((a * 16 + b) as u8);
                i += 3;
                continue;
            }
            // "=" at the end of a line: the line goes on.
            let mut end = i + 1;
            while matches!(data.get(end), Some(b' ' | b'\t' | b'\r')) {
                end += 1;
            }
            if data.get(end) == Some(&b'\n') {
                i = end + 1;
                continue;
            }
        }
        out.push(data[i]);
        i += 1;
    }
    out
}

fn base64(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 4 * 3);
    let (mut bits, mut n) = (0u32, 0);
    for b in data {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        bits = bits << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    out
}

/// All parts of the file. The page itself comes first.
pub fn parse(data: &[u8]) -> Option<Vec<Part>> {
    let (head, start) = headers(data);
    let get = |h: &[(String, String)], n: &str| h.iter().find(|x| x.0 == n).map(|x| x.1.clone());
    let kind = get(&head, "content-type")?;
    let at = kind.to_ascii_lowercase().find("boundary=")? + 9;
    let rest = &kind[at..];
    let mark = if let Some(q) = rest.strip_prefix('"') { q.split('"').next()? } else { rest.split(';').next()?.trim() };
    if mark.is_empty() {
        return None;
    }
    let mark = format!("--{mark}").into_bytes();
    let mut parts = vec![];
    let mut at = find(data, &mark, start)?;
    while let Some(begin) = find(data, b"\n", at).map(|i| i + 1) {
        let Some(next) = find(data, &mark, begin) else { break };
        let part = &data[begin..next];
        let (h, body) = headers(part);
        let body = &part[body..];
        let body = body.strip_suffix(b"\r\n").or(body.strip_suffix(b"\n")).unwrap_or(body);
        let data = match get(&h, "content-transfer-encoding").unwrap_or_default().to_ascii_lowercase().as_str() {
            "quoted-printable" => quoted(body),
            "base64" => base64(body),
            _ => body.to_vec(),
        };
        let kind = get(&h, "content-type").unwrap_or_default().split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        parts.push(Part { place: get(&h, "content-location").unwrap_or_default(), kind, data });
        at = next;
    }
    let page = parts.iter().position(|p| p.kind == "text/html")?;
    parts.swap(0, page);
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_page_css_and_picture() {
        let file = "From: <Saved by Blink>\r\nSnapshot-Content-Location: https://a.b/\r\nMIME-Version: 1.0\r\nContent-Type: multipart/related;\r\n\ttype=\"text/html\";\r\n\tboundary=\"----Mark--x----\"\r\n\r\n\r\n------Mark--x----\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: quoted-printable\r\nContent-Location: https://a.b/\r\n\r\n<p class=3D\"a\">=D7=A9=\r\n=D7=9C</p>\r\n------Mark--x----\r\nContent-Type: text/css\r\nContent-Transfer-Encoding: quoted-printable\r\nContent-Location: cid:css-1@mhtml.blink\r\n\r\np { color: red; }\r\n------Mark--x----\r\nContent-Type: image/png\r\nContent-Transfer-Encoding: base64\r\nContent-Location: https://a.b/x.png\r\n\r\nYWJj\r\nZA==\r\n------Mark--x------\r\n";
        let p = parse(file.as_bytes()).unwrap();
        assert_eq!(p.len(), 3);
        assert_eq!(String::from_utf8_lossy(&p[0].data), "<p class=\"a\">של</p>");
        assert_eq!((p[1].place.as_str(), p[1].data.as_slice()), ("cid:css-1@mhtml.blink", &b"p { color: red; }"[..]));
        assert_eq!(p[2].data, b"abcd");
        assert!(parse(b"hello").is_none());
    }
}
