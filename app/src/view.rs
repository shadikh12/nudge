//! The camera over the canvas: where it looks and how close.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

pub const MIN: f64 = 0.05;
pub const MAX: f64 = 8.0;
const STEPS: [f64; 11] = [0.05, 0.1, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 5.0, 8.0];

impl View {
    /// Zoom while the point under the mouse stays where it is.
    pub fn zoom_at(self, px: f64, py: f64, zoom: f64) -> View {
        let zoom = zoom.clamp(MIN, MAX);
        let k = zoom / self.zoom;
        View { x: px - (px - self.x) * k, y: py - (py - self.y) * k, zoom }
    }

    pub fn step(self, closer: bool) -> f64 {
        let z = self.zoom;
        if closer {
            STEPS.into_iter().find(|s| *s > z * 1.01).unwrap_or(MAX)
        } else {
            STEPS.into_iter().rev().find(|s| *s < z * 0.99).unwrap_or(MIN)
        }
    }

    /// Show the full width of the content, starting at its top.
    pub fn fit(stage_w: f64, content_w: f64) -> View {
        let side = (stage_w * 0.04).clamp(16.0, 56.0);
        let zoom = ((stage_w - side * 2.0) / content_w).clamp(MIN, 1.0);
        View { x: ((stage_w - content_w * zoom) / 2.0).round(), y: 64.0, zoom }
    }

    /// Never let the pages slide completely out of sight.
    pub fn keep_visible(self, stage: (f64, f64), content: (f64, f64)) -> View {
        let axis = |p: f64, stage: f64, size: f64| p.max(120.0 - size * self.zoom).min(stage - 120.0);
        View { x: axis(self.x, stage.0, content.0), y: axis(self.y, stage.1, content.1), ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_under_mouse_stays() {
        let a = View { x: 10.0, y: 20.0, zoom: 0.5 };
        let b = a.zoom_at(300.0, 200.0, 2.0);
        let world = |v: View| ((300.0 - v.x) / v.zoom, (200.0 - v.y) / v.zoom);
        assert_eq!(world(a), world(b));
        assert_eq!(a.zoom_at(0.0, 0.0, 99.0).zoom, MAX);
    }

    #[test]
    fn steps_and_fit() {
        let v = |zoom| View { x: 0.0, y: 0.0, zoom };
        assert_eq!(v(0.5).step(true), 0.75);
        assert_eq!(v(0.6).step(false), 0.5);
        assert_eq!(v(8.0).step(true), 8.0);
        let f = View::fit(1000.0, 1790.0);
        assert!(f.x >= 0.0 && 1790.0 * f.zoom + f.x <= 1000.0);
    }

    #[test]
    fn pages_stay_in_sight() {
        let v = View { x: -99999.0, y: 99999.0, zoom: 0.5 }.keep_visible((1000.0, 800.0), (1800.0, 4000.0));
        assert_eq!((v.x, v.y), (120.0 - 900.0, 680.0));
    }
}
