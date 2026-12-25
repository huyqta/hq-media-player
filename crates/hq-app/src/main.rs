//! Entry point of HQ Media Player. Everything in this binary runs on the UI
//! thread, which must never block.

// A release build on Windows must not open a console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app;
mod format;
mod loader;
mod media_keys;
mod online;
mod player;
mod skin;
mod storage;
mod strings;
mod theme;
mod views;
mod waveform;
mod widgets;
mod window_fit;

use std::ffi::c_void;
use std::path::PathBuf;

use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

const APP_TITLE: &str = "HQ Media Player";
const DEFAULT_WINDOW_SIZE: [f32; 2] = [640.0, 640.0];
const MIN_WINDOW_SIZE: [f32; 2] = [600.0, 180.0];

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().init();

    let settings_path = storage::settings_path();
    let settings = settings_path
        .as_deref()
        .map(storage::load_settings)
        .unwrap_or_default();

    // Files and folders named on the command line are opened at once.
    let files = std::env::args_os().skip(1).map(PathBuf::from).collect();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_TITLE)
        .with_app_id("hq-media-player")
        .with_inner_size(DEFAULT_WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE);
    if !settings.interface.system_title_bar {
        viewport = if cfg!(target_os = "macos") {
            // Keeps the system buttons and window snapping.
            viewport
                .with_fullsize_content_view(true)
                .with_titlebar_shown(false)
                .with_title_shown(false)
        } else {
            viewport.with_decorations(false)
        };
    }
    let options = eframe::NativeOptions {
        viewport,
        // eframe remembers size and position, and keeps the window on a screen.
        persist_window: true,
        persistence_path: settings_path
            .as_deref()
            .map(|path| path.with_file_name("window.ron")),
        ..Default::default()
    };
    eframe::run_native(
        APP_TITLE,
        options,
        Box::new(|creation| {
            let window = native_window(creation);
            let context = &creation.egui_ctx;
            let app = app::PlayerApp::new(context, window, settings, settings_path, files)?;
            Ok(Box::new(app))
        }),
    )
    // eframe's error is not `Send + Sync`, so only its message is kept.
    .map_err(|error| anyhow::anyhow!("cannot start the user interface: {error}"))
}

/// The handle the system's media controls attach to; only Windows needs one.
fn native_window(creation: &eframe::CreationContext<'_>) -> Option<*mut c_void> {
    match creation.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(window) => Some(window.hwnd.get() as *mut c_void),
        _ => None,
    }
}
