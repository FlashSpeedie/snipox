//! Draws the marks into the picture itself, so what you see is exactly what you save.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::{Rgba, RgbaImage, imageops};

pub type Point = (f32, f32);

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Pen(Vec<Point>),
    Arrow(Point, Point),
    Box(Point, Point),
    Highlight(Point, Point),
    /// A solid block. Blurring can sometimes be undone; this cannot.
    Hide(Point, Point),
    Text(Point, String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub shape: Shape,
    pub color: [u8; 3],
    pub width: f32,
}

fn blend(img: &mut RgbaImage, x: i32, y: i32, c: [u8; 3], a: f32) {
    if a <= 0.0 || x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let p = img.get_pixel_mut(x as u32, y as u32);
    for i in 0..3 {
        p.0[i] = (f32::from(p.0[i]) * (1.0 - a) + f32::from(c[i]) * a).round() as u8;
    }
}

/// Whole pixels between two corners, in any order, cut to the picture.
fn area(img: &RgbaImage, a: Point, b: Point) -> (u32, u32, u32, u32) {
    let cut = |v: f32, max: u32| v.round().clamp(0.0, max as f32) as u32;
    let (x0, x1) = (cut(a.0.min(b.0), img.width()), cut(a.0.max(b.0), img.width()));
    let (y0, y1) = (cut(a.1.min(b.1), img.height()), cut(a.1.max(b.1), img.height()));
    (x0, y0, x1 - x0, y1 - y0)
}

/// Line pieces with round ends. All pieces are measured together, so joints stay smooth.
fn lines(img: &mut RgbaImage, pieces: &[(Point, Point)], width: f32, c: [u8; 3]) {
    let r = width / 2.0;
    let mut cover = std::collections::HashMap::<(i32, i32), f32>::new();
    for &(a, b) in pieces {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len2 = dx * dx + dy * dy;
        let low = |u: f32, v: f32| (u.min(v) - r - 1.0).floor().max(-1.0) as i32;
        let high = |u: f32, v: f32, max: u32| ((u.max(v) + r + 1.0).ceil() as i32).min(max as i32);
        for y in low(a.1, b.1)..=high(a.1, b.1, img.height()) {
            for x in low(a.0, b.0)..=high(a.0, b.0, img.width()) {
                let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                let t = if len2 > 0.0 { ((px * dx + py * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let d = (px - t * dx).hypot(py - t * dy);
                let v = (r + 0.5 - d).clamp(0.0, 1.0);
                if v > 0.0 {
                    let old = cover.entry((x, y)).or_default();
                    *old = old.max(v);
                }
            }
        }
    }
    for ((x, y), v) in cover {
        blend(img, x, y, c, v);
    }
}

fn arrow(a: Point, b: Point, width: f32) -> Vec<(Point, Point)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    let mut out = vec![(a, b)];
    if len > 1.0 {
        let head = (width * 4.5).clamp(10.0, len.max(10.0));
        let angle = dy.atan2(dx);
        for turn in [2.6f32, -2.6] {
            let t = angle + turn;
            out.push((b, (b.0 + head * t.cos(), b.1 + head * t.sin())));
        }
    }
    out
}

fn text(img: &mut RgbaImage, at: Point, s: &str, size: f32, c: [u8; 3]) {
    let Ok(font) = FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT) else { return };
    let scaled = font.as_scaled(PxScale::from(size));
    for (row, line) in s.lines().enumerate() {
        let mut x = at.0;
        let y = at.1 + scaled.ascent() + row as f32 * size * 1.15;
        let mut last = None;
        for ch in line.chars() {
            let id = scaled.glyph_id(ch);
            if let Some(l) = last {
                x += scaled.kern(l, id);
            }
            if let Some(o) = font.outline_glyph(id.with_scale_and_position(size, ab_glyph::point(x, y))) {
                let b = o.px_bounds();
                // The font is thin, so it is drawn a little stronger than it is.
                o.draw(|gx, gy, v| blend(img, b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, c, (v * 1.5).min(1.0)));
            }
            x += scaled.h_advance(id);
            last = Some(id);
        }
    }
}

pub fn text_size(width: f32) -> f32 {
    14.0 + width * 4.0
}

pub fn mark(img: &mut RgbaImage, m: &Mark) {
    let c = m.color;
    match &m.shape {
        Shape::Pen(p) if p.len() == 1 => lines(img, &[(p[0], p[0])], m.width, c),
        Shape::Pen(p) => lines(img, &p.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>(), m.width, c),
        Shape::Arrow(a, b) => lines(img, &arrow(*a, *b, m.width), m.width, c),
        Shape::Box(a, b) => {
            let (p, q) = ((b.0, a.1), (a.0, b.1));
            lines(img, &[(*a, p), (p, *b), (*b, q), (q, *a)], m.width, c);
        }
        Shape::Highlight(a, b) => {
            let (x, y, w, h) = area(img, *a, *b);
            for py in y..y + h {
                for px in x..x + w {
                    blend(img, px as i32, py as i32, c, 0.35);
                }
            }
        }
        Shape::Hide(a, b) => {
            let (x, y, w, h) = area(img, *a, *b);
            for py in y..y + h {
                for px in x..x + w {
                    img.put_pixel(px, py, Rgba([20, 20, 24, 255]));
                }
            }
        }
        Shape::Text(at, s) => text(img, *at, s, text_size(m.width), c),
    }
}

/// `None` when the area is too small to be meant.
pub fn crop(img: &RgbaImage, a: Point, b: Point) -> Option<RgbaImage> {
    let (x, y, w, h) = area(img, a, b);
    (w >= 4 && h >= 4).then(|| imageops::crop_imm(img, x, y, w, h).to_image())
}

#[cfg(test)]
mod tests {
    use super::*;
    const WHITE: Rgba<u8> = Rgba([255; 4]);
    const RED: [u8; 3] = [255, 0, 0];

    fn page() -> RgbaImage {
        RgbaImage::from_pixel(100, 80, WHITE)
    }
    fn with(shape: Shape) -> RgbaImage {
        let mut i = page();
        mark(&mut i, &Mark { shape, color: RED, width: 4.0 });
        i
    }

    #[test]
    fn pen_arrow_and_box_hit_the_right_pixels() {
        let red = Rgba([255, 0, 0, 255]);
        let i = with(Shape::Pen(vec![(10.0, 10.0), (50.0, 10.0)]));
        assert_eq!((*i.get_pixel(30, 10), *i.get_pixel(30, 20)), (red, WHITE));
        let i = with(Shape::Arrow((10.0, 40.0), (80.0, 40.0)));
        assert_eq!(*i.get_pixel(40, 40), red);
        assert_ne!(*i.get_pixel(68, 46), WHITE, "the arrow has a head");
        let i = with(Shape::Box((60.0, 60.0), (20.0, 20.0)));
        assert_eq!((*i.get_pixel(40, 20), *i.get_pixel(40, 40)), (red, WHITE));
    }

    #[test]
    fn hide_really_removes_what_was_there() {
        let mut secret = page();
        secret.put_pixel(30, 30, Rgba([1, 2, 3, 255]));
        let m = Mark { shape: Shape::Hide((20.0, 20.0), (40.0, 40.0)), color: RED, width: 4.0 };
        mark(&mut secret, &m);
        let mut plain = page();
        mark(&mut plain, &m);
        assert!(secret == plain);
    }

    #[test]
    fn highlighted_text_stays_readable() {
        let mut i = page();
        i.put_pixel(30, 30, Rgba([0, 0, 0, 255]));
        mark(&mut i, &Mark { shape: Shape::Highlight((20.0, 20.0), (40.0, 40.0)), color: [255, 230, 0], width: 4.0 });
        let (text, paper) = (i.get_pixel(30, 30).0, i.get_pixel(25, 25).0);
        assert!(text[0] < 100 && paper[0] == 255 && paper[2] < 200, "{text:?} {paper:?}");
    }

    #[test]
    fn text_leaves_ink() {
        let i = with(Shape::Text((5.0, 5.0), "Hi é\nyou".into()));
        assert!(i.pixels().filter(|p| **p != WHITE).count() > 100);
    }

    #[test]
    fn nothing_crashes_outside_the_picture() {
        let (a, b) = ((-500.0, -500.0), (9000.0, 9000.0));
        for s in [
            Shape::Pen(vec![a, b]),
            Shape::Pen(vec![a]),
            Shape::Pen(vec![]),
            Shape::Arrow(a, b),
            Shape::Arrow(a, a),
            Shape::Box(a, b),
            Shape::Highlight(b, a),
            Shape::Hide(a, b),
            Shape::Text(b, "x".into()),
            Shape::Text(a, String::new()),
        ] {
            assert_eq!(with(s).dimensions(), (100, 80));
        }
    }

    #[test]
    fn crop_sizes() {
        assert_eq!(crop(&page(), (10.0, 10.0), (40.0, 30.0)).unwrap().dimensions(), (30, 20));
        assert_eq!(crop(&page(), (90.0, 70.0), (500.0, 500.0)).unwrap().dimensions(), (10, 10));
        assert!(crop(&page(), (10.0, 10.0), (11.0, 11.0)).is_none());
    }
}
