//! The root application object, driven by eframe on the UI thread.

use eframe::egui;

/// State of the main window.
#[derive(Debug, Default)]
pub struct PlayerApp {}

impl eframe::App for PlayerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |_ui| {});
    }
}
