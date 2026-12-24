//! Entry point of HQ Media Player. Everything in this binary runs on the UI
//! thread, which must never block.

// A release build on Windows must not open a console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod storage;

use eframe::egui;

const APP_TITLE: &str = "HQ Media Player";
const DEFAULT_WINDOW_SIZE: [f32; 2] = [640.0, 480.0];
const MIN_WINDOW_SIZE: [f32; 2] = [480.0, 160.0];

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().init();

    let settings_path = storage::settings_path();
    let settings = settings_path
        .as_deref()
        .map(storage::load_settings)
        .unwrap_or_default();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_TITLE)
            .with_inner_size(DEFAULT_WINDOW_SIZE)
            .with_min_inner_size(MIN_WINDOW_SIZE),
        ..Default::default()
    };
    eframe::run_native(
        APP_TITLE,
        options,
        Box::new(|_cc| Ok(Box::new(app::PlayerApp::new(settings, settings_path)))),
    )
    // eframe's error is not `Send + Sync`, so only its message is kept.
    .map_err(|error| anyhow::anyhow!("cannot start the user interface: {error}"))
}
