//! The root application object, driven by eframe on the UI thread.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui;
use hq_audio::AudioEngine;
use hq_audio::output::CpalOutput;
use hq_audio::shared::AnalysisTap;
use hq_core::{
    EqPreset, InterfaceSettings, MediaSource, PlaybackState, PlayerCommand, PlayerEvent, Settings,
    TrackId,
};

use hq_library::WaveformCache;

use crate::loader::{Loaded, Loader};
use crate::player::Player;
use crate::skin::Skin;
use crate::strings::{self, Strings};
use crate::views::equalizer::EqualizerView;
use crate::views::visualizer::VisualizerView;
use crate::waveform::{Waveform, WaveformWorker};
use crate::widgets::title_bar;
use crate::window_fit::WindowFit;
use crate::{storage, theme, views};

/// What the panels need besides the player.
pub struct UiState {
    pub skin: Skin,
    pub strings: &'static Strings,
    pub interface: InterfaceSettings,
    pub selected: Option<TrackId>,
    /// Target of a seek being dragged, in seconds.
    pub seek_preview: Option<f32>,
    /// A problem to show on the display until something else happens.
    pub notice: Option<String>,
    pub open_requested: bool,
    /// Equalizer presets saved by the user.
    pub presets: Vec<EqPreset>,
    pub equalizer: EqualizerView,
    pub visualizer: VisualizerView,
    /// Of the track being heard.
    pub waveform: Option<Waveform>,
}

/// Sample rate assumed for the response curve until a device is open.
const FALLBACK_SAMPLE_RATE: u32 = 48_000;

/// State of the main window.
pub struct PlayerApp {
    player: Player<AudioEngine>,
    loader: Loader,
    ui: UiState,
    settings: Settings,
    settings_path: Option<PathBuf>,
    window_fit: WindowFit,
    /// What is being heard, for the displays.
    tap: Arc<AnalysisTap>,
    waveforms: WaveformWorker,
}

/// A seed that differs between runs; nothing depends on its quality.
pub fn random_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64)
}

impl PlayerApp {
    /// Builds the window state and starts the audio engine.
    ///
    /// # Errors
    /// Fails when the engine thread cannot be created.
    pub fn new(
        context: &egui::Context,
        settings: Settings,
        settings_path: Option<PathBuf>,
        files: Vec<PathBuf>,
    ) -> anyhow::Result<Self> {
        let wake = context.clone();
        let engine = AudioEngine::spawn(
            CpalOutput::default,
            Box::new(move || wake.request_repaint()),
        )?;
        let tap = Arc::clone(&engine.shared().tap);
        let mut player = Player::new(engine);
        player.command(PlayerCommand::SetVolume(settings.volume));
        player.command(PlayerCommand::SetBalance(settings.balance));
        player.command(PlayerCommand::SetEqualizer(settings.equalizer));
        player.set_repeat(settings.repeat);
        player.set_shuffle(settings.shuffle.then(random_seed));

        let skin = load_skin(settings.interface.skin.as_deref(), settings_path.as_deref());
        theme::install_font(context);
        theme::apply(context, &skin);
        let loader = Loader::new(context.clone());
        if cfg!(debug_assertions)
            && let Some(path) =
                skin_path(settings.interface.skin.as_deref(), settings_path.as_deref())
        {
            // Lets skin authors see their changes at once.
            loader.watch_skin(path);
        }
        if !files.is_empty() {
            loader.expand(files);
        }
        let ui = UiState {
            skin,
            strings: strings::for_language(settings.interface.language),
            interface: settings.interface.clone(),
            selected: None,
            seek_preview: None,
            notice: None,
            open_requested: false,
            presets: settings.presets.clone(),
            equalizer: EqualizerView::default(),
            visualizer: VisualizerView::default(),
            waveform: None,
        };
        let cache =
            storage::cache_folder().map(|folder| WaveformCache::new(folder.join("waveforms")));
        let waveforms = WaveformWorker::new(context.clone(), cache);
        Ok(Self {
            player,
            loader,
            ui,
            settings,
            settings_path,
            window_fit: WindowFit::default(),
            tap,
            waveforms,
        })
    }

    fn receive(&mut self) {
        while let Some(loaded) = self.loader.try_recv() {
            match loaded {
                Loaded::Files(paths) => {
                    let rows = self.player.add_files(paths);
                    self.loader.read_info(rows);
                }
                Loaded::Skin(skin) => self.ui.skin = *skin,
                Loaded::Info(rows) => {
                    for (id, info) in rows {
                        self.player.set_info(id, &info);
                    }
                }
            }
        }
        for event in self.player.poll() {
            match event {
                PlayerEvent::OutputDeviceLost => {
                    self.ui.notice = Some(self.ui.strings.device_lost.to_owned());
                }
                PlayerEvent::TrackFailed { id, reason } => {
                    tracing::warn!(%reason, "cannot play a track");
                    let name = self
                        .player
                        .playlist()
                        .get(id)
                        .map_or_else(String::new, |entry| entry.title.clone());
                    self.ui.notice = Some(format!("{}: {name}", self.ui.strings.cannot_play));
                }
                PlayerEvent::StateChanged(PlaybackState::Playing) => self.ui.notice = None,
                PlayerEvent::TrackChanged { id, .. } => self.request_waveform(id),
                _ => {}
            }
        }
    }

    fn request_waveform(&mut self, id: TrackId) {
        let Some(entry) = self.player.playlist().get(id) else {
            return;
        };
        let MediaSource::File(path) = &entry.source;
        self.ui.waveform = None;
        self.waveforms.request(path.clone());
    }

    fn take_dropped_files(&mut self, context: &egui::Context) {
        let dropped: Vec<PathBuf> = context.input(|input| {
            let files = input.raw.dropped_files.iter();
            files.map(|file| file.path().to_owned()).collect()
        });
        if !dropped.is_empty() {
            self.loader.expand(dropped);
        }
    }

    fn handle_keys(&mut self, context: &egui::Context) {
        if context.egui_wants_keyboard_input() {
            return;
        }
        let delete = context.input(|input| input.key_pressed(egui::Key::Delete));
        if delete && let Some(id) = self.ui.selected.take() {
            self.player.remove(id);
        }
    }
}

/// Where the skin chosen in the settings lives.
fn skin_path(name: Option<&str>, settings_path: Option<&Path>) -> Option<PathBuf> {
    let folder = settings_path?.parent()?;
    Some(folder.join("skins").join(name?).join("skin.toml"))
}

/// The skin chosen in the settings, or the built-in one when it is unusable.
fn load_skin(name: Option<&str>, settings_path: Option<&Path>) -> Skin {
    let Some(path) = skin_path(name, settings_path) else {
        return Skin::default();
    };
    Skin::load(&path).unwrap_or_else(|error| {
        tracing::warn!(%error, "cannot use the skin");
        Skin::default()
    })
}

impl eframe::App for PlayerApp {
    fn logic(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive();
        if let Some(waveform) = self.waveforms.latest() {
            self.ui.waveform = Some(waveform);
        }
        if self.player.now_playing().is_none() {
            self.ui.waveform = None;
        }
        self.take_dropped_files(context);
        self.handle_keys(context);
        if std::mem::take(&mut self.ui.open_requested) {
            self.loader.open_dialog();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let frame = egui::Frame::new().fill(self.ui.skin.chassis);
        let mut fixed_height = 0.0;
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            let mac = cfg!(target_os = "macos");
            if !self.ui.interface.system_title_bar {
                title_bar::title_bar(ui, &self.ui.skin, self.ui.strings, "HQ", !mac);
                if !mac {
                    title_bar::resize_edges(ui);
                }
            }
            egui::Frame::new().inner_margin(6).show(ui, |ui| {
                views::deck::deck(ui, &mut self.player, &mut self.ui, &self.tap);
                if self.ui.interface.show_equalizer {
                    ui.separator();
                    let rate = match self.tap.sample_rate() {
                        0 => FALLBACK_SAMPLE_RATE,
                        rate => rate,
                    };
                    views::equalizer::equalizer(ui, &mut self.player, &mut self.ui, rate);
                }
                // Everything so far plus the bottom margin.
                fixed_height = ui.min_rect().bottom() + 6.0;
                if self.ui.interface.show_playlist {
                    ui.separator();
                    views::playlist::playlist(ui, &mut self.player, &mut self.ui);
                }
            });
        });
        let window = ui.ctx().content_rect();
        let shown = self.ui.interface.show_playlist;
        if let Some(height) = self.window_fit.update(fixed_height, shown, window.height()) {
            let size = egui::vec2(window.width(), height);
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }
        // Draw at the rate of the screen while something moves, not otherwise.
        let minimized = ui.input(|input| input.viewport().minimized == Some(true));
        // After a pause the bars fall first, then drawing stops altogether.
        let moving =
            self.player.state() == PlaybackState::Playing || self.ui.visualizer.is_moving();
        if moving && !minimized {
            ui.ctx().request_repaint();
        }
    }

    fn on_exit(&mut self) {
        let Some(path) = &self.settings_path else {
            return;
        };
        self.settings.volume = self.player.volume();
        self.settings.balance = self.player.balance();
        self.settings.equalizer = *self.player.equalizer();
        self.settings.repeat = self.player.playlist().repeat();
        self.settings.shuffle = self.player.playlist().is_shuffled();
        self.settings.presets = self.ui.presets.clone();
        self.settings.interface = self.ui.interface.clone();
        if let Err(error) = storage::save_settings(path, &self.settings) {
            tracing::warn!(%error, "cannot save settings");
        }
    }
}
