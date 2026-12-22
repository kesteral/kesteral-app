//! Panning, zooming and sharp drawing, shared by the connection graph and the map.

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

/// Where the drawing sits on screen: `screen = world * scale + (x, y)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
}

impl View {
    pub fn to_screen(self, (wx, wy): (f64, f64)) -> (f64, f64) {
        (wx * self.scale + self.x, wy * self.scale + self.y)
    }

    pub fn to_world(self, (sx, sy): (f64, f64)) -> (f64, f64) {
        ((sx - self.x) / self.scale, (sy - self.y) / self.scale)
    }

    /// Zooms so the point under the pointer stays where it is.
    pub fn zoom_at(self, at: (f64, f64), factor: f64, limits: (f64, f64)) -> View {
        let scale = (self.scale * factor).clamp(limits.0, limits.1);
        let (wx, wy) = self.to_world(at);
        View { x: at.0 - wx * scale, y: at.1 - wy * scale, scale }
    }

    /// Fits a box (left, top, right, bottom) into a window with some room around it.
    pub fn fit(b: (f64, f64, f64, f64), (w, h): (f64, f64), room: f64, limits: (f64, f64)) -> View {
        let (bw, bh) = ((b.2 - b.0).max(1e-6), (b.3 - b.1).max(1e-6));
        let scale = ((w - 2.0 * room).max(1.0) / bw).min((h - 2.0 * room).max(1.0) / bh).clamp(limits.0, limits.1);
        View { x: w / 2.0 - (b.0 + b.2) / 2.0 * scale, y: h / 2.0 - (b.1 + b.3) / 2.0 * scale, scale }
    }

    pub fn centered_on(self, (wx, wy): (f64, f64), (w, h): (f64, f64), scale: f64) -> View {
        View { x: w / 2.0 - wx * scale, y: h / 2.0 - wy * scale, scale }
    }
}

/// How much one notch of the wheel zooms.
pub fn wheel_factor(e: &web_sys::WheelEvent) -> f64 {
    (-e.delta_y() * if e.delta_mode() == 1 { 0.05 } else { 0.0016 }).exp()
}

/// Pointer position inside the canvas.
pub fn pointer(e: &web_sys::MouseEvent) -> (f64, f64) {
    (e.offset_x() as f64, e.offset_y() as f64)
}

/// The canvas, cleared and matched to the screen's pixels, with its size in CSS pixels.
pub fn begin(canvas: &HtmlCanvasElement) -> Option<(CanvasRenderingContext2d, f64, f64)> {
    let dpr = web_sys::window().map_or(1.0, |w| w.device_pixel_ratio());
    let (w, h) = (canvas.client_width() as f64, canvas.client_height() as f64);
    let (pw, ph) = ((w * dpr) as u32, (h * dpr) as u32);
    if canvas.width() != pw || canvas.height() != ph {
        canvas.set_width(pw);
        canvas.set_height(ph);
    }
    let ctx: CanvasRenderingContext2d = canvas.get_context("2d").ok().flatten()?.dyn_into().ok()?;
    ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0).ok()?;
    ctx.clear_rect(0.0, 0.0, w, h);
    Some((ctx, w, h))
}

/// Remembers where text was drawn, so labels never sit on top of each other.
#[derive(Default)]
pub struct Labels(Vec<(f64, f64, f64, f64)>);

impl Labels {
    pub fn fits(&mut self, x: f64, y: f64, w: f64, h: f64) -> bool {
        let free = self.0.iter().all(|r| x + w < r.0 || r.0 + r.2 < x || y + h < r.1 || r.1 + r.3 < y);
        if free {
            self.0.push((x, y, w, h));
        }
        free
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let v = View { x: 10.0, y: 20.0, scale: 2.0 };
        let at = (100.0, 50.0);
        let before = v.to_world(at);
        let after = v.zoom_at(at, 1.7, (0.1, 10.0)).to_world(at);
        assert!((before.0 - after.0).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9);
        assert_eq!(v.zoom_at(at, 100.0, (0.1, 10.0)).scale, 10.0);
    }

    #[test]
    fn fitting_centers_the_box() {
        let v = View::fit((-10.0, -10.0, 10.0, 10.0), (200.0, 100.0), 10.0, (0.1, 10.0));
        assert_eq!(v.to_screen((0.0, 0.0)), (100.0, 50.0));
        assert_eq!(v.scale, 4.0);
    }

    #[test]
    fn labels_do_not_overlap() {
        let mut l = Labels::default();
        assert!(l.fits(0.0, 0.0, 10.0, 10.0));
        assert!(!l.fits(5.0, 5.0, 10.0, 10.0));
        assert!(l.fits(20.0, 0.0, 10.0, 10.0));
        assert_eq!(l.len(), 2);
    }
}
