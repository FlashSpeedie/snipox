#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use snipox::{app::{Snipox, style}, capture};

const HELP: &str = "snipox [picture.png] [--region x,y,width,height] [--window \"part of its title\"]";

/// Opens a picture, or takes one straight away when asked on the command line.
fn first() -> Result<Option<image::RgbaImage>, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => Ok(None),
        ["--region", area] => {
            let n: Vec<i32> = area.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            let [x, y, w, h] = n[..] else { return Err(HELP.into()) };
            let size = |v: i32| u32::try_from(v).map_err(|_| HELP.to_owned());
            capture::region(x, y, size(w)?, size(h)?).map(Some)
        }
        ["--window", title] => capture::window_titled(title).map(Some),
        [file] if !file.starts_with("--") => image::open(file).map(|i| Some(i.into_rgba8())).map_err(|e| e.to_string()),
        _ => Err(HELP.into()),
    }
}

fn main() -> eframe::Result {
    let first = first();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 700.0])
            .with_min_inner_size([760.0, 460.0])
            // The area picker is this same window, made see-through.
            .with_transparent(true)
            .with_icon(icon),
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "Snipox",
        options,
        Box::new(|cc| {
            style(&cc.egui_ctx);
            let mut app = Snipox::default();
            match first {
                Ok(Some(p)) => app.open(p),
                Ok(None) => {}
                Err(e) => app.fail(e),
            }
            Ok(Box::new(app))
        }),
    )
}
