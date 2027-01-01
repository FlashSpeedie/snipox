//! The window, and the see-through area picker.

use std::{path::Path, sync::mpsc, time::Duration};

use eframe::egui::{self, Align, Button, CentralPanel, Color32, Key, Layout, Panel, Pos2, Rect, RichText, Sense, Stroke, TextEdit, Ui, ViewportCommand, pos2, vec2};
use image::RgbaImage;

use crate::{
    capture::{self, Screen},
    draw::{self, Mark, Shape},
};

const ACCENT: Color32 = Color32::from_rgb(214, 62, 118);
const COLORS: [([u8; 3], &str); 6] = [
    ([236, 52, 72], "Red"),
    ([255, 196, 0], "Yellow"),
    ([40, 180, 100], "Green"),
    ([50, 130, 246], "Blue"),
    ([24, 24, 28], "Black"),
    ([255, 255, 255], "White"),
];

pub fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(6.0, 8.0);
        s.spacing.button_padding = vec2(10.0, 6.0);
        s.visuals.selection.bg_fill = ACCENT;
        s.visuals.selection.stroke.color = Color32::WHITE;
        for (style, size) in [(egui::TextStyle::Body, 15.0), (egui::TextStyle::Button, 15.0), (egui::TextStyle::Heading, 24.0)] {
            if let Some(f) = s.text_styles.get_mut(&style) {
                f.size = size;
            }
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pen,
    Arrow,
    Box,
    Text,
    Highlight,
    Hide,
    Crop,
}
const TOOLS: [(Tool, &str); 7] = [
    (Tool::Pen, "Pen"),
    (Tool::Arrow, "Arrow"),
    (Tool::Box, "Box"),
    (Tool::Text, "Text"),
    (Tool::Highlight, "Highlight"),
    (Tool::Hide, "Hide"),
    (Tool::Crop, "Crop"),
];

/// Where our window was before the picker, to put it back.
#[derive(Clone, Copy)]
struct Window {
    place: Pos2,
    size: egui::Vec2,
}

enum Picking {
    /// Waiting for the mouse to draw an area.
    Choose { screen: Screen, from: Option<Pos2>, before: Window },
    /// Fully see-through while another thread reads the pixels.
    Wait { rx: mpsc::Receiver<Result<RgbaImage, String>>, before: Option<Window> },
}

/// Finds where a drag began and ended. A quick drag can begin, move and end between two frames,
/// so the places come from the mouse events, not from where the mouse is now.
fn follow_drag(events: &[egui::Event], from: &mut Option<Pos2>) -> (Option<Pos2>, bool) {
    for e in events {
        if let egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, .. } = e {
            if *pressed {
                *from = Some(*pos);
            } else if from.is_some() {
                return (Some(*pos), true);
            }
        }
    }
    (None, false)
}

pub struct Snipox {
    /// Older versions of the picture. The last one is what you see.
    steps: Vec<RgbaImage>,
    undone: Vec<RgbaImage>,
    drag: Option<(draw::Point, Shape)>,
    writing: Option<(draw::Point, String)>,
    tool: Tool,
    color: [u8; 3],
    width: f32,
    texture: Option<egui::TextureHandle>,
    dirty: bool,
    picking: Option<Picking>,
    note: Option<(String, bool)>,
}

impl Default for Snipox {
    fn default() -> Self {
        Self {
            steps: Vec::new(),
            undone: Vec::new(),
            drag: None,
            writing: None,
            tool: Tool::Arrow,
            color: COLORS[0].0,
            width: 5.0,
            texture: None,
            dirty: false,
            picking: None,
            note: None,
        }
    }
}

impl Snipox {
    pub fn open(&mut self, picture: RgbaImage) {
        self.steps = vec![picture];
        self.undone.clear();
        self.drag = None;
        self.writing = None;
        self.dirty = true;
        self.note = None;
    }
    pub fn fail(&mut self, text: impl Into<String>) {
        self.note = Some((text.into(), true));
    }
    fn say(&mut self, text: impl Into<String>) {
        self.note = Some((text.into(), false));
    }
    pub fn picture(&self) -> Option<&RgbaImage> {
        self.steps.last()
    }

    fn push(&mut self, picture: RgbaImage) {
        self.steps.push(picture);
        // Each step is a whole picture, so old ones are dropped. The first is always kept.
        if self.steps.len() > 25 {
            self.steps.remove(1);
        }
        self.undone.clear();
        self.dirty = true;
        self.note = None;
    }

    fn add(&mut self, shape: Shape) {
        if let Some(mut p) = self.picture().cloned() {
            draw::mark(&mut p, &Mark { shape, color: self.color, width: self.width });
            self.push(p);
        }
    }

    fn finish_text(&mut self) {
        if let Some((at, s)) = self.writing.take()
            && !s.trim().is_empty()
        {
            self.add(Shape::Text(at, s));
        }
    }

    fn undo(&mut self) {
        if self.writing.take().is_none() && self.steps.len() > 1 {
            self.undone.extend(self.steps.pop());
            self.dirty = true;
        }
    }
    fn redo(&mut self) {
        if let Some(p) = self.undone.pop() {
            self.steps.push(p);
            self.dirty = true;
        }
    }

    fn copy(&mut self) {
        self.finish_text();
        let Some(p) = self.picture() else { return };
        let data = arboard::ImageData { width: p.width() as usize, height: p.height() as usize, bytes: p.as_raw().into() };
        match arboard::Clipboard::new().and_then(|mut c| c.set_image(data)) {
            Ok(()) => self.say("Copied. Paste it anywhere."),
            Err(e) => self.fail(format!("Could not copy: {e}")),
        }
    }

    fn save(&mut self) {
        self.finish_text();
        if self.steps.is_empty() {
            return;
        }
        let dialog = rfd::FileDialog::new().set_file_name("snip.png").add_filter("PNG", &["png"]).add_filter("JPEG", &["jpg"]);
        if let Some(path) = dialog.save_file() {
            self.save_to(&path);
        }
    }

    pub fn save_to(&mut self, path: &Path) {
        let Some(p) = self.picture() else { return };
        let jpeg = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
        let done = if jpeg { image::DynamicImage::ImageRgba8(p.clone()).into_rgb8().save(path) } else { p.save(path) };
        match done {
            Ok(()) => self.say("Saved."),
            Err(e) => self.fail(format!("Could not save: {e}")),
        }
    }

    // ---- taking pictures ----

    fn window_rect(ctx: &egui::Context) -> Option<Rect> {
        ctx.input(|i| i.viewport().outer_rect)
    }
    /// The middle of our own window in real pixels: that decides which screen is meant.
    fn here(ctx: &egui::Context) -> (i32, i32) {
        let c = Self::window_rect(ctx).map_or(pos2(10.0, 10.0), |r| r.center()) * ctx.pixels_per_point();
        (c.x as i32, c.y as i32)
    }

    fn pick_area(&mut self, ctx: &egui::Context) {
        let (x, y) = Self::here(ctx);
        let Some(before) = ctx.input(|i| Some(Window { place: i.viewport().outer_rect?.min, size: i.viewport().inner_rect?.size() })) else { return self.fail("The window position is not known.") };
        match capture::screen_at(x, y) {
            Ok(screen) => {
                let k = ctx.pixels_per_point();
                ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(screen.x as f32 / k, screen.y as f32 / k)));
                // One pixel taller than the screen. Exactly full size would switch some
                // graphics drivers into a mode that cannot be see-through.
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(screen.width as f32 / k, (screen.height + 1) as f32 / k)));
                self.note = None;
                self.picking = Some(Picking::Choose { screen, from: None, before });
            }
            Err(e) => self.fail(e),
        }
    }

    fn shoot(&mut self, ctx: &egui::Context, before: Option<Window>, job: impl FnOnce() -> Result<RgbaImage, String> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Long enough for the screen to be redrawn without us on it.
            std::thread::sleep(Duration::from_millis(250));
            let _ = tx.send(job());
            ctx.request_repaint();
        });
        self.picking = Some(Picking::Wait { rx, before });
    }

    fn restore(ctx: &egui::Context, before: Option<Window>) {
        if let Some(r) = before {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(r.size));
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(r.place));
        }
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn picking_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        match self.picking.take() {
            Some(Picking::Wait { rx, before }) => match rx.try_recv() {
                Ok(result) => {
                    Self::restore(&ctx, before);
                    match result {
                        Ok(p) => self.open(p),
                        Err(e) => self.fail(e),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(30));
                    self.picking = Some(Picking::Wait { rx, before });
                }
                Err(_) => {
                    Self::restore(&ctx, before);
                    self.fail("Taking the picture failed.");
                }
            },
            Some(Picking::Choose { screen, mut from, before }) => {
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                let (full, latest, events) = ui.input(|i| (i.viewport_rect(), i.pointer.latest_pos(), i.events.clone()));
                let paint = ui.painter();
                let dim = Color32::from_black_alpha(110);
                let (to, released) = follow_drag(&events, &mut from);
                let mouse = to.or(latest);
                if let (Some(a), Some(b)) = (from, mouse) {
                    let r = Rect::from_two_pos(a, b);
                    for (x0, y0, x1, y1) in [
                        (full.left(), full.top(), full.right(), r.top()),
                        (full.left(), r.bottom(), full.right(), full.bottom()),
                        (full.left(), r.top(), r.left(), r.bottom()),
                        (r.right(), r.top(), full.right(), r.bottom()),
                    ] {
                        paint.rect_filled(Rect::from_min_max(pos2(x0, y0), pos2(x1, y1)), 0.0, dim);
                    }
                    paint.rect_stroke(r, 0.0, Stroke::new(2.0, ACCENT), egui::StrokeKind::Outside);
                    if released {
                        let k = ctx.pixels_per_point();
                        let (x, y) = (screen.x + (r.left() * k).round() as i32, screen.y + (r.top() * k).round() as i32);
                        let (w, h) = ((r.width() * k).round() as u32, (r.height() * k).round() as u32);
                        if w < 4 || h < 4 {
                            Self::restore(&ctx, Some(before));
                            return self.say("Drag over the part you want.");
                        }
                        return self.shoot(&ctx, Some(before), move || capture::region(x, y, w, h));
                    }
                } else {
                    paint.rect_filled(full, 0.0, dim);
                    paint.text(full.center(), egui::Align2::CENTER_CENTER, "Drag over the part you want. Esc to cancel.", egui::FontId::proportional(24.0), Color32::WHITE);
                }
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    return Self::restore(&ctx, Some(before));
                }
                ctx.request_repaint();
                self.picking = Some(Picking::Choose { screen, from, before });
            }
            None => {}
        }
    }

    // ---- the normal window ----

    fn top_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.add(Button::new(RichText::new("New snip").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                self.pick_area(&ctx);
            }
            ui.menu_button("Window", |ui| {
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for (id, title) in capture::windows() {
                        let short: String = title.chars().take(60).collect();
                        if ui.button(short).clicked() {
                            ui.close();
                            self.shoot(&ctx, None, move || capture::window(id));
                        }
                    }
                });
            });
            if ui.button("Whole screen").clicked() {
                let (x, y) = Self::here(&ctx);
                self.shoot(&ctx, None, move || capture::full(x, y));
            }
            if ui.button("Open").clicked()
                && let Some(f) = rfd::FileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg"]).pick_file()
            {
                match image::open(f) {
                    Ok(i) => self.open(i.into_rgba8()),
                    Err(e) => self.fail(format!("Could not open it: {e}")),
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(!self.steps.is_empty(), |ui| {
                    if ui.button("Save").clicked() {
                        self.save();
                    }
                    if ui.button("Copy").clicked() {
                        self.copy();
                    }
                });
                if ui.add_enabled(!self.undone.is_empty(), Button::new("Redo")).clicked() {
                    self.redo();
                }
                if ui.add_enabled(self.steps.len() > 1, Button::new("Undo")).clicked() {
                    self.undo();
                }
            });
        });
        ui.horizontal(|ui| {
            for (tool, name) in TOOLS {
                if ui.selectable_label(self.tool == tool, name).clicked() {
                    self.finish_text();
                    self.tool = tool;
                }
            }
            ui.separator();
            for (c, name) in COLORS {
                let (rect, r) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, self.color == c, name));
                ui.painter().circle_filled(rect.center(), 9.0, Color32::from_rgb(c[0], c[1], c[2]));
                ui.painter().circle_stroke(rect.center(), 9.0, Stroke::new(1.0, Color32::from_gray(120)));
                if self.color == c {
                    ui.painter().circle_stroke(rect.center(), 11.5, Stroke::new(2.0, Color32::WHITE));
                }
                if r.on_hover_text(name).clicked() {
                    self.color = c;
                }
            }
            ui.separator();
            ui.spacing_mut().slider_width = 90.0;
            ui.add(egui::Slider::new(&mut self.width, 2.0..=16.0).show_value(false).text("Size"));
            if let Some((text, bad)) = &self.note {
                let c = if *bad { Color32::from_rgb(255, 150, 130) } else { Color32::from_rgb(140, 220, 170) };
                ui.add(egui::Label::new(RichText::new(text).color(c)).truncate());
            }
        });
        ui.add_space(2.0);
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        let Some(shown) = self.picture() else { return };
        let preview = self.drag.as_ref().filter(|_| self.tool != Tool::Crop).map(|(_, shape)| {
            let mut p = shown.clone();
            draw::mark(&mut p, &Mark { shape: shape.clone(), color: self.color, width: self.width });
            p
        });
        let p = preview.as_ref().unwrap_or(shown);
        let pixels = egui::ColorImage::from_rgba_unmultiplied([p.width() as usize, p.height() as usize], p.as_raw());
        match &mut self.texture {
            Some(t) => t.set(pixels, egui::TextureOptions::LINEAR),
            None => self.texture = Some(ctx.load_texture("picture", pixels, egui::TextureOptions::LINEAR)),
        }
        self.dirty = false;
    }

    fn canvas_ui(&mut self, ui: &mut Ui) {
        if self.steps.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.34);
                ui.heading("Take a snip");
                ui.label("Press New snip, then drag over the part of the screen you want.");
                ui.weak("Or open a picture to mark up.");
            });
            return;
        }
        if self.dirty || self.texture.is_none() {
            self.refresh(ui.ctx());
        }
        let Some((id, size)) = self.texture.as_ref().map(|t| (t.id(), t.resolution_vec2())) else { return };
        let room = ui.available_rect_before_wrap().shrink(8.0);
        let k = (room.width() / size.x).min(room.height() / size.y).min(1.0 / ui.ctx().pixels_per_point()).max(0.01);
        let rect = Rect::from_center_size(room.center(), size * k);
        let r = ui.interact(rect, ui.scope_id().with("canvas"), Sense::click_and_drag());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, "Picture"));
        ui.painter().image(id, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let to_picture = |p: Pos2| ((p.x - rect.left()) / k, (p.y - rect.top()) / k);
        let to_screen = |p: draw::Point| pos2(rect.left() + p.0 * k, rect.top() + p.1 * k);

        if self.tool == Tool::Text {
            if r.clicked()
                && let Some(p) = r.interact_pointer_pos()
            {
                self.finish_text();
                self.writing = Some((to_picture(p), String::new()));
            }
        } else {
            if r.drag_started()
                && let Some(p) = ui.input(|i| i.pointer.press_origin())
            {
                let a = to_picture(p);
                self.drag = Some((a, self.shape(a, a)));
            }
            if let (Some(p), Some((a, mut shape))) = (r.interact_pointer_pos(), self.drag.take()) {
                let b = to_picture(p);
                if let Shape::Pen(points) = &mut shape {
                    if points.last() != Some(&b) {
                        points.push(b);
                    }
                } else {
                    shape = self.shape(a, b);
                }
                if r.drag_stopped() {
                    if self.tool == Tool::Crop {
                        if let Some(c) = self.picture().and_then(|i| draw::crop(i, a, b)) {
                            self.push(c);
                            self.texture = None;
                        }
                    } else {
                        self.add(shape);
                    }
                } else {
                    if self.tool == Tool::Crop {
                        ui.painter().rect_stroke(Rect::from_two_pos(to_screen(a), to_screen(b)), 0.0, Stroke::new(2.0, ACCENT), egui::StrokeKind::Outside);
                    }
                    self.drag = Some((a, shape));
                    self.dirty = true;
                }
            }
        }

        if let Some((at, s)) = &mut self.writing {
            let size = draw::text_size(self.width) * k;
            let c = Color32::from_rgb(self.color[0], self.color[1], self.color[2]);
            let empty = s.is_empty();
            let edit = TextEdit::multiline(s).desired_rows(1).desired_width(260.0).hint_text("Type, then click Done").font(egui::FontId::proportional(size)).text_color(c);
            let mut done = false;
            egui::Area::new(ui.scope_id().with("text")).fixed_pos(to_screen(*at)).show(ui.ctx(), |ui| {
                let t = ui.add(edit);
                ui.ctx().accesskit_node_builder(t.id, |n| n.set_label("Text on the picture"));
                if empty && !t.has_focus() {
                    t.request_focus();
                }
                done = ui.button("Done").clicked();
            });
            if done {
                self.finish_text();
            }
        }
    }

    fn shape(&self, a: draw::Point, b: draw::Point) -> Shape {
        match self.tool {
            Tool::Pen => Shape::Pen(vec![a]),
            Tool::Arrow => Shape::Arrow(a, b),
            Tool::Highlight => Shape::Highlight(a, b),
            Tool::Hide => Shape::Hide(a, b),
            Tool::Box | Tool::Crop | Tool::Text => Shape::Box(a, b),
        }
    }

    fn keys(&mut self, ui: &Ui) {
        if self.writing.is_some() {
            return;
        }
        let (undo, redo, save, copy) = ui.input(|i| {
            let ctrl = i.modifiers.command;
            (
                ctrl && !i.modifiers.shift && i.key_pressed(Key::Z),
                ctrl && (i.key_pressed(Key::Y) || i.modifiers.shift && i.key_pressed(Key::Z)),
                ctrl && i.key_pressed(Key::S),
                i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
            )
        });
        if undo {
            self.undo();
        }
        if redo {
            self.redo();
        }
        if save {
            self.save();
        }
        if copy {
            self.copy();
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if self.picking.is_some() {
            return self.picking_ui(ui);
        }
        self.keys(ui);
        Panel::top("top").show(ui, |ui| self.top_ui(ui));
        if self.picking.is_none() {
            CentralPanel::default().show(ui, |ui| self.canvas_ui(ui));
        }
    }
}

impl eframe::App for Snipox {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(x: f32, y: f32, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos: pos2(x, y), button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
    }

    #[test]
    fn a_drag_within_one_frame_keeps_both_ends() {
        let mut from = None;
        let quick = [button(10.0, 20.0, true), egui::Event::PointerMoved(pos2(90.0, 80.0)), button(100.0, 90.0, false)];
        assert_eq!(follow_drag(&quick, &mut from), (Some(pos2(100.0, 90.0)), true));
        assert_eq!(from, Some(pos2(10.0, 20.0)));
    }

    #[test]
    fn letting_go_without_a_start_does_nothing() {
        // This is the release of the click that opened the picker.
        let mut from = None;
        assert_eq!(follow_drag(&[button(1.0, 1.0, false)], &mut from), (None, false));
        assert_eq!(from, None);
    }
}
