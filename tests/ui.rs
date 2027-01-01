//! Draws on a picture with the mouse, the way a person would.
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, pos2};
use egui_kittest::{Harness, kittest::Queryable};
use image::{Rgba, RgbaImage};
use snipox::app::Snipox;

const PAPER: Rgba<u8> = Rgba([250, 250, 250, 255]);
type H = Harness<'static, Snipox>;

fn open() -> H {
    let mut app = Snipox::default();
    app.open(RgbaImage::from_pixel(400, 300, PAPER));
    let mut h = Harness::builder().with_size([1000.0, 700.0]).build_ui_state(|ui, a: &mut Snipox| a.show(ui), app);
    h.run_steps(3);
    h
}
fn click(h: &mut H, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}
fn drag(h: &mut H, from: Pos2, to: Pos2) {
    h.event(Event::PointerMoved(from));
    h.step();
    h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.step();
    for i in 1..=8 {
        h.event(Event::PointerMoved(from + (to - from) * (i as f32 / 8.0)));
        h.step();
    }
    h.event(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(3);
}
fn changed(h: &H) -> usize {
    h.state().picture().unwrap().pixels().filter(|p| **p != PAPER).count()
}

#[test]
fn every_tool_draws_and_undo_redo_work() {
    let mut h = open();
    let r = h.get_by_label("Picture").rect();
    let (a, b) = (r.min + (r.size() * 0.25), r.min + (r.size() * 0.7));
    for tool in ["Pen", "Arrow", "Box", "Highlight", "Hide"] {
        click(&mut h, tool);
        drag(&mut h, a, b);
        assert!(changed(&h) > 200, "{tool} drew nothing");
        click(&mut h, "Undo");
        assert_eq!(changed(&h), 0, "{tool} was not undone");
    }
    click(&mut h, "Redo");
    assert!(changed(&h) > 10_000);
}

#[test]
fn crop_then_save() {
    let mut h = open();
    let r = h.get_by_label("Picture").rect();
    click(&mut h, "Crop");
    drag(&mut h, r.min + r.size() * 0.25, r.min + r.size() * 0.75);
    let (w, hgt) = h.state().picture().unwrap().dimensions();
    assert!((198..=202).contains(&w) && (148..=152).contains(&hgt), "{w}x{hgt}");
    let d = tempfile::tempdir().unwrap();
    for name in ["a.png", "a.jpg"] {
        h.state_mut().save_to(&d.path().join(name));
        assert_eq!(image::open(d.path().join(name)).unwrap().width(), w);
    }
}

#[test]
fn text_is_typed_and_placed() {
    let mut h = open();
    let c = h.get_by_label("Picture").rect().center();
    click(&mut h, "Text");
    for pressed in [true, false] {
        h.event(Event::PointerMoved(c));
        h.event(Event::PointerButton { pos: c, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
        h.step();
    }
    h.run_steps(3);
    h.event(Event::Text("Look here".into()));
    h.run_steps(3);
    click(&mut h, "Done");
    assert!(changed(&h) > 100);
    let _ = pos2(0.0, 0.0);
}

/// Needs a real screen, so it is run by hand: `cargo test -- --ignored`.
#[test]
#[ignore]
fn real_screen_area_has_the_right_size() {
    let p = snipox::capture::region(10, 10, 120, 80).unwrap();
    assert_eq!(p.dimensions(), (120, 80));
}
