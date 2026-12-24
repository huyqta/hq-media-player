//! The root application object, driven by eframe on the UI thread.

use std::path::PathBuf;

use eframe::egui;
use hq_core::Settings;

use crate::storage;

/// State of the main window.
pub struct PlayerApp {
    settings: Settings,
    settings_path: Option<PathBuf>,
}

impl PlayerApp {
    /// Creates the window state from previously loaded settings.
    pub fn new(settings: Settings, settings_path: Option<PathBuf>) -> Self {
        Self {
            settings,
            settings_path,
        }
    }
}

impl eframe::App for PlayerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |_ui| {});
    }

    fn on_exit(&mut self) {
        if let Some(path) = &self.settings_path
            && let Err(error) = storage::save_settings(path, &self.settings)
        {
            tracing::warn!(%error, "cannot save settings");
        }
    }
}
