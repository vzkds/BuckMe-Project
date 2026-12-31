// Hides the console window in the Windows release build.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod preferences;
mod app;
mod charts;
mod vault;

use eframe::egui;
// What is the same on the phone lives in ../core.
use buckme_core::{data_file, database, exchange, i18n, key, model, sync, t, tn, update, util};

fn main() -> eframe::Result<()> {
    // BUCKME_WINDOW=960x640 opens at another size (useful to test the layout).
    let size = std::env::var("BUCKME_WINDOW")
        .ok()
        .and_then(|v| v.split_once('x').and_then(|(w, h)| Some([w.trim().parse().ok()?, h.trim().parse().ok()?])))
        .unwrap_or([1280.0, 840.0]);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("BuckMe")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default())
            .with_inner_size(size)
            .with_min_inner_size([960.0, 640.0])
            // No Windows title bar: the app draws its own (see app::window_controls).
            .with_decorations(false)
            .with_resizable(true),
        ..Default::default()
    };
    eframe::run_native(
        "BuckMe",
        options,
        Box::new(|cc| Ok(Box::new(app::FinApp::new(cc)))),
    )
}
