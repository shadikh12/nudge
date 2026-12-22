//! Turns raw style edits into the short list for Claude: one action by hand is one line.

use crate::color::nice;
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub property: String,
    pub old: String,
    pub new: String,
    /// Other rules that had to change for this one to work.
    pub also: Vec<(String, String)>,
    pub words: String,
}

const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];
const CORNERS: [&str; 4] = ["top-left", "top-right", "bottom-right", "bottom-left"];

fn short(v: &[String; 4]) -> String {
    if v[1] != v[3] {
        v.join(" ")
    } else if v[0] != v[2] {
        v[..3].join(" ")
    } else if v[0] != v[1] {
        v[..2].join(" ")
    } else {
        v[0].clone()
    }
}

fn line(property: &str, old: &str, new: &str) -> Line {
    Line { property: property.into(), old: nice(old), new: nice(new), also: vec![], words: String::new() }
}

/// "24px -10px" -> (24, -10)
fn pair(s: &str) -> Option<(f64, f64)> {
    if s == "none" {
        return Some((0.0, 0.0));
    }
    let mut n = s.split_whitespace().map(|w| w.strip_suffix("px")?.parse::<f64>().ok());
    let x = n.next()??;
    Some((x, n.next().map_or(Some(0.0), |y| y)?))
}

fn moved(x: f64, y: f64) -> String {
    let one = |v: f64, plus: &str, minus: &str| (v != 0.0).then(|| format!("{} px {}", v.abs(), if v > 0.0 { plus } else { minus }));
    let words: Vec<String> = [one(x, "right", "left"), one(y, "down", "up")].into_iter().flatten().collect();
    if words.is_empty() { String::new() } else { format!("moved {} from where it was", words.join(" and ")) }
}

/// `list` holds (property, old, new). `now` gives the current value of properties that did not change.
pub fn group(list: &[(String, String, String)], now: &dyn Fn(&str) -> String) -> Vec<Line> {
    let mut map: BTreeMap<String, (String, String)> = list.iter().map(|(p, o, n)| (p.clone(), (o.clone(), n.clone()))).collect();
    let mut out = vec![];

    let four = |map: &mut BTreeMap<String, (String, String)>, names: [String; 4], property: &str, out: &mut Vec<Line>| {
        let changed: Vec<&String> = names.iter().filter(|n| map.contains_key(*n)).collect();
        if changed.len() == 1 {
            let name = changed[0].clone();
            let (o, n) = map.remove(&name).unwrap();
            out.push(line(&name, &o, &n));
        } else if changed.len() > 1 {
            let both = names.map(|n| map.remove(&n).unwrap_or_else(|| (now(&n), now(&n))));
            let (o, n) = (short(&both.clone().map(|b| b.0)), short(&both.map(|b| b.1)));
            if o != n {
                out.push(line(property, &o, &n));
            }
        }
    };

    // Border: thickness, style and colour of four sides is one thing to a person.
    let name = |s: &str, part: &str| format!("border-{s}-{part}");
    let parts = ["width", "style", "color"];
    if SIDES.iter().any(|s| parts.iter().any(|p| map.contains_key(&name(s, p)))) {
        let side = |s: &str, new: bool| {
            let v = parts.map(|p| map.get(&name(s, p)).map_or_else(|| now(&name(s, p)), |c| if new { c.1.clone() } else { c.0.clone() }));
            if v[0] == "0px" || v[1] == "none" { "none".to_string() } else { v.join(" ") }
        };
        let (old, new) = (SIDES.map(|s| side(s, false)), SIDES.map(|s| side(s, true)));
        let same = |v: &[String; 4]| v.iter().all(|x| *x == v[0]);
        if same(&old) && same(&new) {
            for s in SIDES {
                for p in parts {
                    map.remove(&name(s, p));
                }
            }
            if old[0] != new[0] {
                out.push(line("border", &old[0], &new[0]));
            }
        } else {
            for p in parts {
                four(&mut map, SIDES.map(|s| name(s, p)), &format!("border-{p}"), &mut out);
            }
        }
    }
    for p in ["padding", "margin"] {
        four(&mut map, SIDES.map(|s| format!("{p}-{s}")), p, &mut out);
    }
    four(&mut map, CORNERS.map(|c| format!("border-{c}-radius")), "border-radius", &mut out);

    // Size, with the limits that had to be loosened for it.
    if map.contains_key("width") || map.contains_key("height") {
        let helpers = ["max-width", "min-width", "max-height", "min-height", "flex-grow", "flex-shrink", "flex-basis", "display"];
        let mut also: Vec<(String, String)> =
            helpers.iter().filter(|h| map.get(**h).is_some_and(|c| c.1 != "none" || !h.starts_with('d'))).map(|h| (h.to_string(), map[*h].1.clone())).collect();
        for (h, _) in &also {
            map.remove(h);
        }
        for p in ["width", "height"] {
            if let Some((o, n)) = map.remove(p) {
                out.push(Line { also: std::mem::take(&mut also), ..line(p, &o, &n) });
            }
        }
    }

    // Moves.
    if let Some((o, n)) = map.remove("translate") {
        let words = pair(&o).zip(pair(&n)).map_or(String::new(), |(a, b)| moved(b.0 - a.0, b.1 - a.1));
        out.push(Line { words, ..line("translate", &o, &n) });
    }
    if map.contains_key("left") || map.contains_key("top") {
        let get = |m: &mut BTreeMap<String, (String, String)>, p: &str| m.remove(p).unwrap_or_else(|| (now(p), now(p)));
        let (l, t) = (get(&mut map, "left"), get(&mut map, "top"));
        let n = |s: &str| s.strip_suffix("px").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        let also = map.remove("position").map(|p| ("position".to_string(), p.1)).into_iter().collect();
        out.push(Line {
            also,
            words: moved(n(&l.1) - n(&l.0), n(&t.1) - n(&t.0)),
            ..line("left, top", &format!("{}, {}", l.0, t.0), &format!("{}, {}", l.1, t.1))
        });
    }
    for (p, (o, n)) in map {
        let words = if p == "display" && n == "none" { "hide this item".into() } else { String::new() };
        out.push(Line { words, ..line(&p, &o, &n) });
    }
    out
}

/// Which items changed place among the ones that were there before: as few as possible.
pub fn reordered(old: &[u32], new: &[u32]) -> Vec<u32> {
    let kept: Vec<u32> = new.iter().copied().filter(|i| old.contains(i)).collect();
    let rank: Vec<usize> = kept.iter().map(|i| old.iter().position(|o| o == i).unwrap()).collect();
    // The longest run that is still in the old order stays; the rest has moved.
    let mut best: Vec<(usize, Option<usize>)> = vec![];
    for i in 0..rank.len() {
        let before = (0..i).filter(|&j| rank[j] < rank[i]).max_by_key(|&j| best[j].0);
        best.push((before.map_or(1, |j| best[j].0 + 1), before));
    }
    let mut stay = vec![false; kept.len()];
    let mut at = (0..kept.len()).max_by_key(|&i| best[i].0);
    while let Some(i) = at {
        stay[i] = true;
        at = best[i].1;
    }
    kept.into_iter().zip(stay).filter(|(_, s)| !s).map(|(i, _)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(list: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
        let list: Vec<_> = list.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect();
        let now = |p: &str| if p.ends_with("style") { "solid".into() } else if p.ends_with("color") { "rgb(0, 0, 0)".into() } else { "5px".to_string() };
        group(&list, &now).into_iter().map(|l| (l.property, l.old, l.new)).collect()
    }
    fn s(a: &str, b: &str, c: &str) -> (String, String, String) {
        (a.into(), b.into(), c.into())
    }

    #[test]
    fn four_sides_are_one_change() {
        let all = [("padding-top", "14px", "20px"), ("padding-right", "36px", "20px"), ("padding-bottom", "14px", "20px"), ("padding-left", "36px", "20px")];
        assert_eq!(run(&all), [s("padding", "14px 36px", "20px")]);
        assert_eq!(run(&all[..1]), [s("padding-top", "14px", "20px")]);
        assert_eq!(run(&[("margin-top", "0px", "9px"), ("margin-left", "0px", "9px")]), [s("margin", "0px 5px 5px 0px", "9px 5px 5px 9px")]);
    }

    #[test]
    fn border_is_one_change() {
        let mut l = vec![];
        for side in ["top", "right", "bottom", "left"] {
            l.push((format!("border-{side}-width"), "0px".to_string(), "2px".to_string()));
            l.push((format!("border-{side}-style"), "none".to_string(), "solid".to_string()));
        }
        let l: Vec<_> = l.iter().map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str())).collect();
        assert_eq!(run(&l), [s("border", "none", "2px solid #000000")]);
        assert_eq!(run(&[("border-top-width", "1px", "3px")]), [s("border-top-width", "1px", "3px")]);
    }

    #[test]
    fn size_keeps_its_helpers() {
        let list: Vec<_> = [("width", "520px", "600px"), ("max-width", "520px", "none"), ("color", "rgb(1, 1, 1)", "rgb(255, 0, 0)")]
            .map(|(a, b, c)| s(a, b, c))
            .to_vec();
        let out = group(&list, &|_| String::new());
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].also, [("max-width".to_string(), "none".to_string())]);
        assert_eq!(out[1].new, "#ff0000");
    }

    #[test]
    fn moves_in_words() {
        let out = group(&[s("translate", "none", "24px -10px")], &|_| String::new());
        assert_eq!(out[0].words, "moved 24 px right and 10 px up from where it was");
        let out = group(&[s("left", "auto", "-20px"), s("top", "auto", "12px"), s("position", "static", "relative")], &|_| String::new());
        assert_eq!((out.len(), out[0].words.as_str()), (1, "moved 20 px left and 12 px down from where it was"));
    }

    #[test]
    fn hiding_is_not_a_size_helper() {
        let out = group(&[s("width", "1px", "2px"), s("display", "block", "none")], &|_| String::new());
        assert_eq!((out.len(), out[1].words.as_str()), (2, "hide this item"));
    }

    #[test]
    fn few_items_moved() {
        assert_eq!(reordered(&[1, 2, 3, 4], &[4, 1, 2, 3]), [4]);
        assert_eq!(reordered(&[1, 2, 3], &[1, 9, 3]), [] as [u32; 0]);
        assert_eq!(reordered(&[1, 2, 3], &[2, 1, 3]).len(), 1);
    }
}
