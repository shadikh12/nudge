//! Guide lines: finds when an item lines up with other items.

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Guide {
    /// True for a line from top to bottom.
    pub upright: bool,
    pub at: f64,
    pub from: f64,
    pub to: f64,
}

impl Rect {
    fn span(&self, upright: bool) -> (f64, f64) {
        if upright { (self.x, self.w) } else { (self.y, self.h) }
    }
    fn lines(&self, upright: bool) -> [f64; 3] {
        let (a, size) = self.span(upright);
        [a, a + size / 2.0, a + size]
    }
}

/// The smallest shift (within `reach`) that puts one of `mine` on a line of another item.
fn best(mine: &[f64], others: &[Rect], upright: bool, reach: f64) -> Option<f64> {
    let mut found: Option<f64> = None;
    for o in others {
        for line in o.lines(upright) {
            for m in mine {
                let d = line - m;
                if d.abs() <= reach && found.is_none_or(|f| d.abs() < f.abs()) {
                    found = Some(d);
                }
            }
        }
    }
    found
}

fn guides(r: &Rect, mine: &[f64], others: &[Rect], upright: bool, out: &mut Vec<Guide>) {
    let (a, size) = r.span(!upright);
    for &m in mine {
        let mut g = Guide { upright, at: m, from: a, to: a + size };
        let mut hit = false;
        for o in others.iter().filter(|o| o.lines(upright).iter().any(|l| (l - m).abs() < 0.3)) {
            let (b, len) = o.span(!upright);
            g.from = g.from.min(b);
            g.to = g.to.max(b + len);
            hit = true;
        }
        if hit {
            out.push(g);
        }
    }
}

/// For moving: the extra shift that makes the item line up, for each direction, and the lines to draw.
pub fn moving(r: Rect, others: &[Rect], reach: f64) -> (Option<f64>, Option<f64>, Vec<Guide>) {
    let dx = best(&r.lines(true), others, true, reach);
    let dy = best(&r.lines(false), others, false, reach);
    let at = Rect { x: r.x + dx.unwrap_or(0.0), y: r.y + dy.unwrap_or(0.0), ..r };
    let mut out = vec![];
    if dx.is_some() {
        guides(&at, &at.lines(true), others, true, &mut out);
    }
    if dy.is_some() {
        guides(&at, &at.lines(false), others, false, &mut out);
    }
    (dx, dy, out)
}

/// For resizing: the shift for the one edge that is being dragged.
pub fn edge(r: Rect, at: f64, upright: bool, others: &[Rect], reach: f64) -> (Option<f64>, Vec<Guide>) {
    let d = best(&[at], others, upright, reach);
    let mut out = vec![];
    if let Some(d) = d {
        guides(&r, &[at + d], others, upright, &mut out);
    }
    (d, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: Rect = Rect { x: 100.0, y: 50.0, w: 200.0, h: 40.0 };

    #[test]
    fn lines_up_with_the_nearest_edge() {
        let (dx, dy, lines) = moving(Rect { x: 103.0, y: 200.0, w: 50.0, h: 20.0 }, &[A], 6.0);
        assert_eq!((dx, dy), (Some(-3.0), None));
        assert_eq!(lines, [Guide { upright: true, at: 100.0, from: 50.0, to: 220.0 }]);
    }

    #[test]
    fn lines_up_centres_and_ignores_far_items() {
        assert_eq!(moving(Rect { x: 176.0, y: 200.0, w: 50.0, h: 20.0 }, &[A], 6.0).0, Some(-1.0));
        assert_eq!(moving(Rect { x: 400.0, y: 200.0, w: 50.0, h: 20.0 }, &[A], 6.0), (None, None, vec![]));
    }

    #[test]
    fn dragged_edge_lines_up() {
        let r = Rect { x: 0.0, y: 200.0, w: 296.0, h: 20.0 };
        let (d, lines) = edge(r, 296.0, true, &[A], 6.0);
        assert_eq!(d, Some(4.0));
        assert_eq!(lines[0].at, 300.0);
    }
}
