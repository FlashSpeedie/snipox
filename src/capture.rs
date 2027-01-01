//! Reads pixels from the screen. Only the chosen area or window is read, never the whole
//! desktop first.

use image::RgbaImage;
use xcap::{Monitor, Window};

fn text(e: impl std::fmt::Display) -> String {
    format!("Could not take the picture: {e}")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// The screen that holds this point (in real pixels).
pub fn screen_at(x: i32, y: i32) -> Result<Screen, String> {
    let m = Monitor::from_point(x, y).map_err(text)?;
    Ok(Screen { x: m.x().map_err(text)?, y: m.y().map_err(text)?, width: m.width().map_err(text)?, height: m.height().map_err(text)? })
}

/// Cuts an area down to what is really on the screen. `None` if nothing is left.
pub fn fit(s: Screen, x: i32, y: i32, w: u32, h: u32) -> Option<(u32, u32, u32, u32)> {
    let (left, top) = ((x - s.x).max(0), (y - s.y).max(0));
    let right = (i64::from(x - s.x) + i64::from(w)).min(i64::from(s.width));
    let bottom = (i64::from(y - s.y) + i64::from(h)).min(i64::from(s.height));
    let (w, h) = (right - i64::from(left), bottom - i64::from(top));
    (w > 0 && h > 0).then_some((left as u32, top as u32, w as u32, h as u32))
}

pub fn region(x: i32, y: i32, w: u32, h: u32) -> Result<RgbaImage, String> {
    let (cx, cy) = (x.saturating_add(w as i32 / 2), y.saturating_add(h as i32 / 2));
    let m = Monitor::from_point(cx, cy).map_err(text)?;
    let (x, y, w, h) = fit(screen_at(cx, cy)?, x, y, w, h).ok_or("That area is not on the screen.")?;
    m.capture_region(x, y, w, h).map(opaque).map_err(text)
}

pub fn full(x: i32, y: i32) -> Result<RgbaImage, String> {
    Monitor::from_point(x, y).map_err(text)?.capture_image().map(opaque).map_err(text)
}

/// Open windows as (id, title), without our own.
pub fn windows() -> Vec<(u32, String)> {
    let me = std::process::id();
    let mut all: Vec<(u32, String)> = Window::all()
        .unwrap_or_default()
        .into_iter()
        .filter(|w| w.pid().is_ok_and(|p| p != me) && !w.is_minimized().unwrap_or(true))
        .filter_map(|w| Some((w.id().ok()?, w.title().ok().filter(|t| !t.trim().is_empty())?)))
        .collect();
    all.sort_by_key(|(_, t)| t.to_lowercase());
    all
}

pub fn window(id: u32) -> Result<RgbaImage, String> {
    let all = Window::all().map_err(text)?;
    let w = all.iter().find(|w| w.id().is_ok_and(|i| i == id)).ok_or("That window is gone.")?;
    w.capture_image().map(opaque).map_err(text)
}

pub fn window_titled(part: &str) -> Result<RgbaImage, String> {
    let part = part.to_lowercase();
    let (id, _) = windows().into_iter().find(|(_, t)| t.to_lowercase().contains(&part)).ok_or("No open window has that title.")?;
    window(id)
}

/// Windows leaves the see-through value undefined in screen pixels.
fn opaque(mut i: RgbaImage) -> RgbaImage {
    i.pixels_mut().for_each(|p| p.0[3] = 255);
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: Screen = Screen { x: -1920, y: 0, width: 1920, height: 1080 };

    #[test]
    fn areas_are_cut_to_the_screen() {
        assert_eq!(fit(S, -1900, 10, 100, 50), Some((20, 10, 100, 50)));
        assert_eq!(fit(S, -2000, -10, 100, 50), Some((0, 0, 20, 40)));
        assert_eq!(fit(S, -10, 1070, 100, 50), Some((1910, 1070, 10, 10)));
        assert_eq!(fit(S, 5, 5, 10, 10), None);
        assert_eq!(fit(S, -1900, 10, 0, 50), None);
        assert_eq!(fit(S, -1900, 10, u32::MAX, u32::MAX), Some((20, 10, 1900, 1070)));
    }
}
