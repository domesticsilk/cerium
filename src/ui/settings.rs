//! The settings screen: typed rows over `Settings`, never a raw mpv option
//! editor.

use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use egui::{Align, Color32, Layout, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::{controls, theme};
use crate::settings::schema::{PROFILE_LIMIT, PROFILE_NAME_MAX};
use crate::settings::{
    Appearance, AudioBackdrop, DebandStrength, Deinterlace, EqPreset, FrameRate, Hwdec,
    PlayerLayout, ScreenshotFormat, Settings, ShaderPreset, SubtitleAuto, SubtitleProfile,
    SubtitleSettings, Theme, VolumeLimit, EQ_FREQUENCIES,
};
use crate::state::{
    AssOverride, PlaybackState, SubtitleAlignX, SubtitleBorderStyle, SubtitleFallback,
    SubtitleForcedFallback, SubtitleHinting, SubtitleMatchingAudio, SubtitleShaper, SubtitleStyle,
};
use crate::update::{UpdateState, UpdateStatus};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Standard,
    Expert,
    Advanced,
}

impl Level {
    const ALL: [Level; 3] = [Level::Standard, Level::Expert, Level::Advanced];

    fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Expert => "Expert",
            Self::Advanced => "Advanced",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Playback,
    Video,
    Audio,
    Subtitles,
    Interface,
    Window,
    Playlist,
    History,
    Screenshots,
    Shortcuts,
    Updates,
}

impl Section {
    const ALL: [Section; 11] = [
        Section::Playback,
        Section::Video,
        Section::Audio,
        Section::Subtitles,
        Section::Interface,
        Section::Window,
        Section::Playlist,
        Section::History,
        Section::Screenshots,
        Section::Shortcuts,
        Section::Updates,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Playback => "Playback",
            Self::Video => "Video",
            Self::Audio => "Audio",
            Self::Subtitles => "Subtitles",
            Self::Interface => "Interface",
            Self::Window => "Window",
            Self::Playlist => "Playlist",
            Self::History => "History",
            Self::Screenshots => "Screenshots",
            Self::Shortcuts => "Shortcuts",
            Self::Updates => "Updates",
        }
    }
}

struct Filter {
    query: String,
    level: Level,
}

impl Filter {
    fn searching(&self) -> bool {
        !self.query.is_empty()
    }

    fn matches(&self, label: &str, help: &str, level: Level) -> bool {
        if !self.searching() && level > self.level {
            return false;
        }
        if !self.searching() {
            return true;
        }
        contains_case_insensitive(label, &self.query)
            || contains_case_insensitive(help, &self.query)
    }
}

/// `query` is already lowercased. The common all-ASCII case searches in
/// place instead of lowercasing every label and help text on every frame.
fn contains_case_insensitive(text: &str, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    if text.is_ascii() && query.is_ascii() {
        let (text, query) = (text.as_bytes(), query.as_bytes());
        return text.len() >= query.len()
            && text
                .windows(query.len())
                .any(|window| window.eq_ignore_ascii_case(query));
    }
    text.to_lowercase().contains(query)
}

#[derive(Default)]
pub struct SettingsResponse {
    pub open_shortcuts: bool,
    pub restart_now: bool,
    pub check_update: bool,
    pub install_update: bool,
    pub export_settings: bool,
    pub import_settings: bool,
    /// Absolute subtitle delay requested from the Synchronization group.
    pub subtitle_delay: Option<f64>,
}

pub struct SettingsEditor {
    open: bool,
    section: Section,
    level: Level,
    search: String,
    focus_search_requested: bool,
    section_changed_at: Option<Instant>,
    changed_at: Option<Instant>,
    restart_pending: bool,
    /// `playlist.restore` as it was when Cerium started; restart is only
    /// needed while the current value differs from this.
    startup_restore: Option<bool>,
    confirm_reset: bool,
    shortcuts_requested: bool,
    subtitle_profiles_open: bool,
    subtitle_profile_name: String,
    subtitle_profile_selected: Option<usize>,
    pending_subtitle_delay: Option<f64>,
    check_update_requested: bool,
    install_update_requested: bool,
    export_settings_requested: bool,
    import_settings_requested: bool,
    /// Screenshot-folder picker running on a background thread.
    folder_picker: Option<mpsc::Receiver<Option<PathBuf>>>,
}

impl Default for SettingsEditor {
    fn default() -> Self {
        Self {
            open: false,
            section: Section::Playback,
            level: Level::Standard,
            search: String::new(),
            focus_search_requested: false,
            section_changed_at: None,
            changed_at: None,
            restart_pending: false,
            startup_restore: None,
            confirm_reset: false,
            shortcuts_requested: false,
            subtitle_profiles_open: false,
            subtitle_profile_name: String::new(),
            subtitle_profile_selected: None,
            pending_subtitle_delay: None,
            check_update_requested: false,
            install_update_requested: false,
            export_settings_requested: false,
            import_settings_requested: false,
            folder_picker: None,
        }
    }
}

impl SettingsEditor {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.search.clear();
        self.confirm_reset = false;
        self.focus_search_requested = self.open;
        self.section_changed_at = if self.open {
            Some(Instant::now())
        } else {
            None
        };
    }

    pub fn close(&mut self) {
        self.open = false;
        self.focus_search_requested = false;
    }

    /// Clear the search; true when there was a query to clear.
    pub fn clear_search(&mut self) -> bool {
        if self.search.is_empty() {
            return false;
        }
        self.search.clear();
        self.confirm_reset = false;
        true
    }

    pub fn focus_search(&mut self) {
        self.focus_search_requested = true;
    }

    /// Draw the page into `ui`; the host owns the window chrome.
    pub fn page(
        &mut self,
        ui: &mut Ui,
        settings: &mut Settings,
        state: &PlaybackState,
        update: &UpdateState,
    ) -> SettingsResponse {
        let mut response = SettingsResponse::default();
        if !self.open {
            return response;
        }
        let defaults = Settings::default();
        if self.startup_restore.is_none() {
            self.startup_restore = Some(settings.playlist.restore);
        }
        let filter = Filter {
            query: self.search.trim().to_lowercase(),
            level: self.level,
        };
        let mut changed = false;
        if let Some(receiver) = &self.folder_picker {
            match receiver.try_recv() {
                Ok(picked) => {
                    if let Some(path) = picked {
                        settings.screenshots.directory = path;
                        changed = true;
                    }
                    self.folder_picker = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.folder_picker = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        ui.set_width(ui.available_width());

        let header_width = ui.available_width();
        if header_width < 460.0 {
            // Narrow window: title and Back on one row, search full-width
            // below, instead of overflowing past the right edge.
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Settings")
                        .font(theme::semibold(20.0))
                        .color(theme::foreground()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Back to player").clicked() {
                        self.open = false;
                    }
                    saved_indicator(ui, self.changed_at);
                });
            });
            ui.add_space(6.0);
            let search = search_field(
                ui,
                &mut self.search,
                (header_width - 16.0).max(120.0),
                self.focus_search_requested,
            );
            self.focus_search_requested = false;
            if search.changed() {
                self.confirm_reset = false;
            }
        } else {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Settings")
                        .font(theme::semibold(20.0))
                        .color(theme::foreground()),
                );
                ui.add_space(14.0);
                let search_width = (header_width - 260.0).clamp(160.0, 300.0);
                let search = search_field(
                    ui,
                    &mut self.search,
                    search_width,
                    self.focus_search_requested,
                );
                self.focus_search_requested = false;
                if search.changed() {
                    self.confirm_reset = false;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Back to player").clicked() {
                        self.open = false;
                    }
                    saved_indicator(ui, self.changed_at);
                });
            });
        }
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        if self.restart_pending {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Some changes take effect when Cerium restarts.")
                        .font(theme::sans(12.0))
                        .color(theme::secondary()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Restart now").clicked() {
                        response.restart_now = true;
                    }
                    if ui.button("Later").clicked() {
                        self.restart_pending = false;
                    }
                });
            });
            ui.add_space(6.0);
            ui.separator();
        }

        ui.horizontal_top(|ui| {
            let nav_width = 200.0_f32.min(ui.available_width() * 0.34);
            ui.allocate_ui_with_layout(
                Vec2::new(nav_width, ui.available_height()),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(nav_width);
                    let nav_height = ui.available_height();
                    egui::ScrollArea::vertical()
                        .id_salt("settings.nav")
                        .max_height(nav_height)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(nav_width);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for section in Section::ALL {
                                if nav_item(ui, section.label(), self.section == section) {
                                    self.section = section;
                                    self.search.clear();
                                    self.confirm_reset = false;
                                    self.section_changed_at = Some(Instant::now());
                                }
                            }
                            ui.add_space(18.0);
                            ui.label(
                                RichText::new("Show")
                                    .font(theme::sans(10.5))
                                    .color(theme::tertiary()),
                            );
                            ui.add_space(4.0);
                            level_selector(ui, &mut self.level, !filter.searching());
                            if filter.searching() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("Search covers all levels.")
                                        .font(theme::sans(10.5))
                                        .color(theme::tertiary()),
                                );
                            }
                            ui.add_space(14.0);
                            let reset_label = if self.confirm_reset {
                                "Click again to reset"
                            } else {
                                "Reset all settings"
                            };
                            if ui
                                .add_sized(
                                    [nav_width, 28.0],
                                    egui::Button::new(
                                        RichText::new(reset_label).font(theme::sans(11.5)).color(
                                            if self.confirm_reset {
                                                theme::danger()
                                            } else {
                                                theme::tertiary()
                                            },
                                        ),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                if self.confirm_reset {
                                    *settings = defaults.clone();
                                    changed = true;
                                    self.restart_pending =
                                        self.startup_restore.is_some_and(|startup| {
                                            settings.playlist.restore != startup
                                        });
                                    self.confirm_reset = false;
                                } else {
                                    self.confirm_reset = true;
                                }
                            }
                        });
                },
            );
            ui.separator();
            let wide_subtitles = !filter.searching()
                && self.section == Section::Subtitles
                && self.level != Level::Standard;
            let max_width = if wide_subtitles { 960.0 } else { 720.0 };
            let width = (ui.available_width() - 24.0).min(max_width);
            ui.add_space(((ui.available_width() - width) * 0.5).max(0.0));
            let preview = !filter.searching() && self.section == Section::Subtitles;
            let height = ui.available_height().max(200.0);
            ui.allocate_ui_with_layout(
                Vec2::new(width, height),
                Layout::top_down(Align::LEFT),
                |ui| {
                    if preview {
                        changed |= subtitle_preview(ui, &mut settings.subtitles);
                        ui.add_space(8.0);
                    }
                    let scroll_height = ui.available_height().max(120.0);
                    let alpha = content_fade(ui.ctx(), self.section_changed_at);
                    egui::ScrollArea::vertical()
                        .id_salt(("settings.content", filter.searching(), self.section as u8))
                        .max_height(scroll_height)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(width);
                            if alpha < 1.0 {
                                ui.set_opacity(alpha);
                            }
                            let before = ui.min_rect().bottom();
                            changed |=
                                self.content(ui, settings, &defaults, &filter, state, update);
                            if filter.searching()
                                && ui.min_rect().bottom() - before < 0.5
                                && empty_search(ui, &self.search)
                            {
                                self.search.clear();
                                self.confirm_reset = false;
                            }
                        });
                },
            );
        });
        if self.subtitle_profiles_open {
            changed |= subtitle_profiles_panel(
                ui.ctx(),
                settings,
                &mut self.subtitle_profile_name,
                &mut self.subtitle_profile_selected,
                &mut self.subtitle_profiles_open,
            );
        }
        response.subtitle_delay = self.pending_subtitle_delay.take();
        if changed {
            self.changed_at = Some(Instant::now());
        }
        response.open_shortcuts = self.shortcuts_requested;
        self.shortcuts_requested = false;
        response.check_update = self.check_update_requested;
        self.check_update_requested = false;
        response.install_update = self.install_update_requested;
        self.install_update_requested = false;
        response.export_settings = self.export_settings_requested;
        self.export_settings_requested = false;
        response.import_settings = self.import_settings_requested;
        self.import_settings_requested = false;
        response
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        settings: &mut Settings,
        defaults: &Settings,
        filter: &Filter,
        state: &PlaybackState,
        update: &UpdateState,
    ) -> bool {
        let mut changed = false;
        let current = self.section;
        let sections: &[Section] = if filter.searching() {
            &Section::ALL
        } else {
            std::slice::from_ref(&current)
        };
        for section in sections {
            let mut section_changed = false;
            match section {
                Section::Playback => {
                    if !filter.searching() {
                        ui.label(section_heading("Playback"));
                    }
                    section_changed |= row(
                        ui,
                        filter,
                        "Resume where you left off",
                        "Applies the next time a file opens.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.playback.resume != defaults.playback.resume;
                            let mut changed = toggle(
                                ui,
                                &mut settings.playback.resume,
                                "Resume where you left off",
                            );
                            if reset(ui, was) {
                                settings.playback.resume = defaults.playback.resume;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Continue files longer than",
                        "Shorter files always start at the beginning.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.playback.resume_min_seconds
                                != defaults.playback.resume_min_seconds;
                            let mut changed = number(
                                ui,
                                &mut settings.playback.resume_min_seconds,
                                0..=3600,
                                " s",
                            );
                            if reset(ui, was) {
                                settings.playback.resume_min_seconds =
                                    defaults.playback.resume_min_seconds;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Autoplay the next item",
                        "Continue with the next file in the queue.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was =
                                settings.playback.autoplay_next != defaults.playback.autoplay_next;
                            let mut changed = toggle(
                                ui,
                                &mut settings.playback.autoplay_next,
                                "Autoplay the next item",
                            );
                            if reset(ui, was) {
                                settings.playback.autoplay_next = defaults.playback.autoplay_next;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Keep the last frame",
                        "Show the end of the file with the play button.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.playback.keep_open != defaults.playback.keep_open;
                            let mut changed =
                                toggle(ui, &mut settings.playback.keep_open, "Keep the last frame");
                            if reset(ui, was) {
                                settings.playback.keep_open = defaults.playback.keep_open;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Chapter shortcuts",
                        "Ctrl+Left and Ctrl+Right jump between chapters.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was =
                                settings.playback.chapter_skip != defaults.playback.chapter_skip;
                            let mut changed = toggle(
                                ui,
                                &mut settings.playback.chapter_skip,
                                "Chapter shortcuts",
                            );
                            if reset(ui, was) {
                                settings.playback.chapter_skip = defaults.playback.chapter_skip;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Audio language",
                        "Comma-separated ISO codes, preferred first.",
                        Level::Expert,
                        Some("Next file"),
                        |ui| {
                            let was = settings.playback.audio_language
                                != defaults.playback.audio_language;
                            let mut changed = text(ui, &mut settings.playback.audio_language);
                            if reset(ui, was) {
                                settings.playback.audio_language =
                                    defaults.playback.audio_language.clone();
                                changed = true;
                            }
                            changed
                        },
                    );
                    // Search shows this once, as "Preferred languages"
                    // in the Subtitles section.
                    if !filter.searching() {
                        section_changed |= row(
                            ui,
                            filter,
                            "Subtitle language",
                            "Comma-separated ISO codes, preferred first.",
                            Level::Expert,
                            Some("Next file"),
                            |ui| {
                                let was = settings.playback.subtitle_language
                                    != defaults.playback.subtitle_language;
                                let mut changed =
                                    text(ui, &mut settings.playback.subtitle_language);
                                if reset(ui, was) {
                                    settings.playback.subtitle_language =
                                        defaults.playback.subtitle_language.clone();
                                    changed = true;
                                }
                                changed
                            },
                        );
                    }
                    section_changed |= row(
                        ui,
                        filter,
                        "Seek step",
                        "Right and Left jump this many seconds.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.playback.seek_step_seconds
                                != defaults.playback.seek_step_seconds;
                            let mut changed =
                                number(ui, &mut settings.playback.seek_step_seconds, 1..=60, " s");
                            if reset(ui, was) {
                                settings.playback.seek_step_seconds =
                                    defaults.playback.seek_step_seconds;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Fine seek step",
                        "Shift+Right and Shift+Left.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.playback.seek_step_fine_seconds
                                != defaults.playback.seek_step_fine_seconds;
                            let mut changed = number(
                                ui,
                                &mut settings.playback.seek_step_fine_seconds,
                                1..=10,
                                " s",
                            );
                            if reset(ui, was) {
                                settings.playback.seek_step_fine_seconds =
                                    defaults.playback.seek_step_fine_seconds;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Volume step",
                        "Up and Down change the level by this much.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was =
                                settings.playback.volume_step != defaults.playback.volume_step;
                            let mut changed =
                                number(ui, &mut settings.playback.volume_step, 1..=20, " %");
                            if reset(ui, was) {
                                settings.playback.volume_step = defaults.playback.volume_step;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Custom speed",
                        "The toggle shortcut switches between 1× and this speed.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was =
                                settings.playback.custom_speed != defaults.playback.custom_speed;
                            let mut changed = ui
                                .add(
                                    egui::DragValue::new(&mut settings.playback.custom_speed)
                                        .range(0.25..=4.0)
                                        .speed(0.01)
                                        .fixed_decimals(2)
                                        .suffix("×"),
                                )
                                .changed();
                            if reset(ui, was) {
                                settings.playback.custom_speed = defaults.playback.custom_speed;
                                changed = true;
                            }
                            changed
                        },
                    );
                }
                Section::Video => {
                    if !filter.searching() {
                        ui.label(section_heading("Video"));
                    }
                    if cfg!(windows) {
                        if filter.matches(
                            "Hardware decoding",
                            "Automatic (D3D11VA copy-back).",
                            Level::Advanced,
                        ) {
                            ui.label(
                                "Hardware decoding uses D3D11VA copy-back: the GPU decodes, then frames are copied to system memory for the OpenGL upload. Software fallback is automatic.",
                            );
                        }
                    } else {
                        section_changed |= row(
                            ui,
                            filter,
                            "Hardware decoding",
                            "Automatic is safe for this machine. A manual choice can fail per file.",
                            Level::Advanced,
                            None,
                            |ui| {
                                let was = settings.video.hwdec != defaults.video.hwdec;
                                let mut changed = enum_combo(
                                    ui,
                                    &mut settings.video.hwdec,
                                    &[
                                        (Hwdec::AutoSafe, "Automatic (safe)"),
                                        (Hwdec::Auto, "Automatic"),
                                        (Hwdec::Off, "Off"),
                                        (Hwdec::Vaapi, "VA-API"),
                                        (Hwdec::Nvdec, "NVDEC"),
                                        (Hwdec::Vulkan, "Vulkan"),
                                    ],
                                );
                                if reset(ui, was) {
                                    settings.video.hwdec = defaults.video.hwdec;
                                    changed = true;
                                }
                                changed
                            },
                        );
                    }
                    section_changed |= row(
                        ui,
                        filter,
                        "Anime shaders",
                        "Anime4K upscales; FSRCNNX keeps line art. Higher tiers cost more GPU; applies to the current file.",
                        Level::Advanced,
                        None,
                        |ui| {
                            let was =
                                settings.video.shader_preset != defaults.video.shader_preset;
                            let options =
                                ShaderPreset::ALL.map(|preset| (preset, preset.label()));
                            let mut changed =
                                enum_combo(ui, &mut settings.video.shader_preset, &options);
                            if reset(ui, was) {
                                settings.video.shader_preset = defaults.video.shader_preset;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Deband",
                        "Smooths colour banding in gradients and anime. Costs some GPU.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.video.deband != defaults.video.deband;
                            let mut changed = toggle(ui, &mut settings.video.deband, "Deband");
                            if reset(ui, was) {
                                settings.video.deband = defaults.video.deband;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Deband strength",
                        "Higher removes more banding and can soften detail.",
                        Level::Advanced,
                        None,
                        |ui| {
                            let was =
                                settings.video.deband_strength != defaults.video.deband_strength;
                            let options = DebandStrength::ALL.map(|value| (value, value.label()));
                            let mut changed =
                                enum_combo(ui, &mut settings.video.deband_strength, &options);
                            if reset(ui, was) {
                                settings.video.deband_strength = defaults.video.deband_strength;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Deinterlace",
                        "For interlaced broadcast and DVD sources. Auto detects it.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.video.deinterlace != defaults.video.deinterlace;
                            let options = Deinterlace::ALL.map(|value| (value, value.label()));
                            let mut changed =
                                enum_combo(ui, &mut settings.video.deinterlace, &options);
                            if reset(ui, was) {
                                settings.video.deinterlace = defaults.video.deinterlace;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Sharpen (CAS)",
                        "Contrast-adaptive sharpening after any anime shader. Cheap on the GPU.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.video.sharpen != defaults.video.sharpen;
                            let mut changed =
                                toggle(ui, &mut settings.video.sharpen, "Sharpen (CAS)");
                            if reset(ui, was) {
                                settings.video.sharpen = defaults.video.sharpen;
                                changed = true;
                            }
                            changed
                        },
                    );
                }
                Section::Audio => {
                    if !filter.searching() {
                        ui.label(section_heading("Audio"));
                    }
                    section_changed |= row(
                        ui,
                        filter,
                        "Volume",
                        "Stored level; the limit below caps it.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.audio.volume != defaults.audio.volume;
                            let max = settings.audio.volume_limit.max();
                            let mut changed = ui
                                .add(
                                    egui::DragValue::new(&mut settings.audio.volume)
                                        .range(0.0..=max)
                                        .speed(1.0)
                                        .suffix(" %"),
                                )
                                .changed();
                            if reset(ui, was) {
                                settings.audio.volume = defaults.audio.volume;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Mute",
                        "Start muted. Playback keys unmute when raising the level.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.audio.mute != defaults.audio.mute;
                            let mut changed = toggle(ui, &mut settings.audio.mute, "Mute");
                            if reset(ui, was) {
                                settings.audio.mute = defaults.audio.mute;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Volume limit",
                        "Standard stops at 100%; Extended reaches 130%.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.audio.volume_limit != defaults.audio.volume_limit;
                            let mut changed = enum_combo(
                                ui,
                                &mut settings.audio.volume_limit,
                                &[
                                    (VolumeLimit::Standard, "Standard · 100%"),
                                    (VolumeLimit::Extended, "Extended · 130%"),
                                ],
                            );
                            if reset(ui, was) {
                                settings.audio.volume_limit = defaults.audio.volume_limit;
                                changed = true;
                            }
                            if changed {
                                // Lowering the limit clamps the stored level
                                // now, not whenever it is next edited.
                                let max = settings.audio.volume_limit.max();
                                if !settings.audio.volume.is_finite() || settings.audio.volume > max
                                {
                                    settings.audio.volume = max;
                                }
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Output device",
                        "An mpv device name. auto follows the system.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.audio.device != defaults.audio.device;
                            let mut changed = text(ui, &mut settings.audio.device);
                            if reset(ui, was) {
                                settings.audio.device = defaults.audio.device.clone();
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Equalizer",
                        "Ten-band equalizer applied to playback audio.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.audio.eq_enabled != defaults.audio.eq_enabled;
                            let mut changed =
                                toggle(ui, &mut settings.audio.eq_enabled, "Equalizer");
                            if reset(ui, was) {
                                settings.audio.eq_enabled = defaults.audio.eq_enabled;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Equalizer preset",
                        "Choosing a preset sets the band sliders below.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.audio.eq_preset != defaults.audio.eq_preset
                                || settings.audio.eq_bands != defaults.audio.eq_bands;
                            let options = EqPreset::ALL.map(|preset| (preset, preset.label()));
                            let mut changed =
                                enum_combo(ui, &mut settings.audio.eq_preset, &options);
                            if changed {
                                settings.audio.eq_bands = settings.audio.eq_preset.bands();
                            }
                            if reset(ui, was) {
                                settings.audio.eq_preset = defaults.audio.eq_preset;
                                settings.audio.eq_bands = defaults.audio.eq_bands;
                                changed = true;
                            }
                            changed
                        },
                    );
                    if filter.matches(
                        "Equalizer bands",
                        "Per-band gain in decibels, 31 Hz to 16 kHz.",
                        Level::Expert,
                    ) {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("Equalizer bands")
                                        .font(theme::sans(13.0))
                                        .color(theme::foreground()),
                                );
                                ui.label(
                                    RichText::new("Per-band gain in decibels, 31 Hz to 16 kHz.")
                                        .font(theme::sans(11.5))
                                        .color(theme::secondary()),
                                );
                            });
                        });
                        for (index, frequency) in EQ_FREQUENCIES.iter().enumerate() {
                            ui.horizontal(|ui| {
                                let label = if *frequency >= 1000 {
                                    format!("{}k", frequency / 1000)
                                } else {
                                    frequency.to_string()
                                };
                                ui.add_sized(
                                    [36.0, 18.0],
                                    egui::Label::new(
                                        RichText::new(label)
                                            .font(theme::mono(10.5))
                                            .color(theme::tertiary()),
                                    ),
                                );
                                ui.spacing_mut().slider_width = 220.0;
                                // The theme makes inactive widgets transparent,
                                // which would hide the slider rail.
                                ui.visuals_mut().widgets.inactive.weak_bg_fill =
                                    theme::hairline_strong();
                                ui.visuals_mut().widgets.inactive.bg_fill =
                                    theme::hairline_strong();
                                let slider = egui::Slider::new(
                                    &mut settings.audio.eq_bands[index],
                                    -12.0..=12.0,
                                )
                                .show_value(false);
                                if ui.add(slider).changed() {
                                    section_changed = true;
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{:+.1} dB",
                                        settings.audio.eq_bands[index]
                                    ))
                                    .font(theme::mono(10.5))
                                    .color(theme::secondary()),
                                );
                            });
                        }
                        ui.add_space(6.0);
                        ui.separator();
                    }
                    section_changed |= row(
                        ui,
                        filter,
                        "Dialogue normalizer",
                        "Levels quiet dialogue and loud effects (dynamic audio normalization).",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.audio.normalizer != defaults.audio.normalizer;
                            let mut changed =
                                toggle(ui, &mut settings.audio.normalizer, "Dialogue normalizer");
                            if reset(ui, was) {
                                settings.audio.normalizer = defaults.audio.normalizer;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Normalize downmix",
                        "Keeps volume steady when surround audio is mixed to stereo.",
                        Level::Advanced,
                        None,
                        |ui| {
                            let was = settings.audio.normalize_downmix
                                != defaults.audio.normalize_downmix;
                            let mut changed = toggle(
                                ui,
                                &mut settings.audio.normalize_downmix,
                                "Normalize downmix",
                            );
                            if reset(ui, was) {
                                settings.audio.normalize_downmix = defaults.audio.normalize_downmix;
                                changed = true;
                            }
                            changed
                        },
                    );
                }
                Section::Subtitles => {
                    let mut delay_request = None;
                    if !filter.searching() {
                        ui.horizontal(|ui| {
                            ui.label(section_heading("Subtitles"));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Reset subtitles").clicked() {
                                    settings.subtitles = defaults.subtitles.clone();
                                    section_changed = true;
                                }
                            });
                        });
                    }
                    if !filter.searching()
                        && filter.level != Level::Standard
                        && ui.available_width() >= 880.0
                    {
                        ui.horizontal_top(|ui| {
                            let gap = 28.0;
                            let width = ((ui.available_width() - gap) / 2.0).max(300.0);
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                ui.set_max_width(width);
                                section_changed |=
                                    subtitles_appearance(ui, settings, defaults, filter);
                            });
                            ui.add_space(gap);
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                ui.set_max_width(width);
                                section_changed |= self.subtitles_behavior(
                                    ui,
                                    settings,
                                    defaults,
                                    filter,
                                    state,
                                    &mut delay_request,
                                );
                            });
                        });
                    } else {
                        section_changed |= subtitles_appearance(ui, settings, defaults, filter);
                        section_changed |= self.subtitles_behavior(
                            ui,
                            settings,
                            defaults,
                            filter,
                            state,
                            &mut delay_request,
                        );
                    }
                    self.pending_subtitle_delay = delay_request;
                }
                Section::Interface => {
                    if !filter.searching() {
                        ui.label(section_heading("Interface"));
                    }
                    section_changed |= layout_cards(ui, filter, settings, defaults);
                    section_changed |= row(
                        ui,
                        filter,
                        "macOS traffic lights",
                        "Applies to the macOS layout. Off uses the normal minimize, maximize and close buttons.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.interface.macos_traffic_lights
                                != defaults.interface.macos_traffic_lights;
                            let mut changed = toggle(
                                ui,
                                &mut settings.interface.macos_traffic_lights,
                                "macOS traffic lights",
                            );
                            if reset(ui, was) {
                                settings.interface.macos_traffic_lights =
                                    defaults.interface.macos_traffic_lights;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Appearance",
                        "Dark or light variant of the selected theme.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was =
                                settings.interface.appearance != defaults.interface.appearance;
                            let options =
                                Appearance::ALL.map(|appearance| (appearance, appearance.label()));
                            let mut changed =
                                enum_combo(ui, &mut settings.interface.appearance, &options);
                            if reset(ui, was) {
                                settings.interface.appearance = defaults.interface.appearance;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= theme_cards(ui, filter, settings, defaults);
                    section_changed |= row(
                        ui,
                        filter,
                        "Audio backdrop",
                        "What fills the window in audio mode: a blur of the cover, its dominant colour, or the plain theme.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.interface.audio_backdrop
                                != defaults.interface.audio_backdrop;
                            let options = AudioBackdrop::ALL.map(|mode| (mode, mode.label()));
                            let mut changed =
                                enum_combo(ui, &mut settings.interface.audio_backdrop, &options);
                            if reset(ui, was) {
                                settings.interface.audio_backdrop =
                                    defaults.interface.audio_backdrop;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Accent colour",
                        "Overrides the theme accent. Choices are adjusted toward black or white so labels stay readable in either appearance.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.interface.custom_accent.is_some();
                            // Show the colour the user picked; the UI may
                            // paint a contrast-adjusted variant of it.
                            let current = settings
                                .interface
                                .custom_accent
                                .as_deref()
                                .and_then(theme::parse_hex)
                                .unwrap_or_else(theme::accent);
                            let mut srgb = [current.r(), current.g(), current.b()];
                            let mut changed = ui.color_edit_button_srgb(&mut srgb).changed();
                            if changed {
                                settings.interface.custom_accent = Some(format!(
                                    "#{:02X}{:02X}{:02X}",
                                    srgb[0], srgb[1], srgb[2]
                                ));
                            }
                            if reset(ui, was) {
                                settings.interface.custom_accent =
                                    defaults.interface.custom_accent.clone();
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Frame rate",
                        "The visible chrome redraws at least this often. `auto` follows the display; a hidden chrome repaints on video frames only.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.interface.frame_rate != defaults.interface.frame_rate;
                            let options =
                                FrameRate::ALL.map(|rate| (rate, rate.label()));
                            let mut changed =
                                enum_combo(ui, &mut settings.interface.frame_rate, &options);
                            if reset(ui, was) {
                                settings.interface.frame_rate = defaults.interface.frame_rate;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Interface scale",
                        "Zooms the interface, not the video.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.interface.scale != defaults.interface.scale;
                            let mut changed = ui
                                .add(
                                    egui::DragValue::new(&mut settings.interface.scale)
                                        .range(0.75..=2.0)
                                        .speed(0.05)
                                        .fixed_decimals(2)
                                        .suffix("×"),
                                )
                                .changed();
                            if reset(ui, was) {
                                settings.interface.scale = defaults.interface.scale;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Reduce motion",
                        "Removes chrome fades and non-essential animation.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.interface.reduced_motion
                                != defaults.interface.reduced_motion;
                            let mut changed =
                                toggle(ui, &mut settings.interface.reduced_motion, "Reduce motion");
                            if reset(ui, was) {
                                settings.interface.reduced_motion =
                                    defaults.interface.reduced_motion;
                                changed = true;
                            }
                            changed
                        },
                    );
                }
                Section::Window => {
                    if !filter.searching() {
                        ui.label(section_heading("Window"));
                    }
                    section_changed |= row(
                        ui,
                        filter,
                        "Remember window size and position",
                        "Applied when Cerium exits.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.window.remember_geometry
                                != defaults.window.remember_geometry;
                            let mut changed = toggle(
                                ui,
                                &mut settings.window.remember_geometry,
                                "Remember window size and position",
                            );
                            if reset(ui, was) {
                                settings.window.remember_geometry =
                                    defaults.window.remember_geometry;
                                changed = true;
                            }
                            changed
                        },
                    );
                }
                Section::Playlist => {
                    if !filter.searching() {
                        ui.label(section_heading("Playlist"));
                    }
                    section_changed |= row(
                        ui,
                        filter,
                        "Restore the queue at startup",
                        "Reopen the last queue and its selected item.",
                        Level::Standard,
                        Some("Restart"),
                        |ui| {
                            let was = settings.playlist.restore != defaults.playlist.restore;
                            let mut changed = toggle(
                                ui,
                                &mut settings.playlist.restore,
                                "Restore the queue at startup",
                            );
                            if reset(ui, was) {
                                settings.playlist.restore = defaults.playlist.restore;
                                changed = true;
                            }
                            changed
                        },
                    );
                    if section_changed {
                        // Compare with the value active at startup, so
                        // toggling back re-arms/clears the banner correctly.
                        self.restart_pending = self
                            .startup_restore
                            .is_some_and(|startup| settings.playlist.restore != startup);
                    }
                }
                Section::History => {
                    if !filter.searching() {
                        ui.label(section_heading("History"));
                    }
                    section_changed |= row(
                        ui,
                        filter,
                        "Recent files",
                        "How many entries are kept; the empty screen shows the first five.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was =
                                settings.history.recent_limit != defaults.history.recent_limit;
                            let mut changed =
                                number(ui, &mut settings.history.recent_limit, 0..=50, "");
                            if reset(ui, was) {
                                settings.history.recent_limit = defaults.history.recent_limit;
                                changed = true;
                            }
                            changed
                        },
                    );
                }
                Section::Screenshots => {
                    if !filter.searching() {
                        ui.label(section_heading("Screenshots"));
                    }
                    section_changed |= row(
                        ui,
                        filter,
                        "Folder",
                        "Empty uses Pictures/Cerium.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was =
                                settings.screenshots.directory != defaults.screenshots.directory;
                            // Display lossily, but only write back when the
                            // text actually changes, so a non-UTF-8 path is
                            // not corrupted with U+FFFD replacements.
                            let mut folder = settings
                                .screenshots
                                .directory
                                .to_string_lossy()
                                .into_owned();
                            let mut text_changed = false;
                            let mut changed = false;
                            ui.horizontal(|ui| {
                                text_changed = ui
                                    .add(
                                        egui::TextEdit::singleline(&mut folder)
                                            .desired_width(140.0)
                                            .hint_text("Pictures/Cerium"),
                                    )
                                    .on_hover_text(&folder)
                                    .changed();
                                let picking = self.folder_picker.is_some();
                                if ui
                                    .add_enabled(!picking, egui::Button::new("Choose…"))
                                    .clicked()
                                {
                                    // The native dialog runs off the UI
                                    // thread; page() applies the result.
                                    let (sender, receiver) = mpsc::channel();
                                    let ctx = ui.ctx().clone();
                                    std::thread::spawn(move || {
                                        let picked = rfd::FileDialog::new().pick_folder();
                                        let _ = sender.send(picked);
                                        ctx.request_repaint();
                                    });
                                    self.folder_picker = Some(receiver);
                                }
                            });
                            if text_changed {
                                settings.screenshots.directory = PathBuf::from(folder);
                                changed = true;
                            }
                            if reset(ui, was) {
                                settings.screenshots.directory =
                                    defaults.screenshots.directory.clone();
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Format",
                        "PNG is lossless; JPEG and WebP are smaller.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.screenshots.format != defaults.screenshots.format;
                            let mut changed = enum_combo(
                                ui,
                                &mut settings.screenshots.format,
                                &[
                                    (ScreenshotFormat::Png, "PNG"),
                                    (ScreenshotFormat::Jpeg, "JPEG"),
                                    (ScreenshotFormat::Webp, "WebP"),
                                ],
                            );
                            if reset(ui, was) {
                                settings.screenshots.format = defaults.screenshots.format;
                                changed = true;
                            }
                            changed
                        },
                    );
                }
                Section::Shortcuts => {
                    if !filter.matches(
                        "Keyboard shortcuts",
                        "Rebind playback actions, or restore the defaults.",
                        Level::Standard,
                    ) {
                        continue;
                    }
                    if !filter.searching() {
                        ui.label(section_heading("Shortcuts"));
                    }
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("Keyboard shortcuts")
                                    .font(theme::sans(13.0))
                                    .color(theme::foreground()),
                            );
                            ui.label(
                                RichText::new("Rebind playback actions, or restore the defaults.")
                                    .font(theme::sans(11.5))
                                    .color(theme::secondary()),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Edit shortcuts…").clicked() {
                                self.shortcuts_requested = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.separator();
                }
                Section::Updates => {
                    if !filter.searching() {
                        ui.label(section_heading("Updates"));
                    }
                    section_changed |= row(
                        ui,
                        filter,
                        "Check for updates on startup",
                        "Asks GitHub for the latest release when Cerium starts. No telemetry is sent.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.updates.auto_check != defaults.updates.auto_check;
                            let mut changed = toggle(
                                ui,
                                &mut settings.updates.auto_check,
                                "Check for updates on startup",
                            );
                            if reset(ui, was) {
                                settings.updates.auto_check = defaults.updates.auto_check;
                                changed = true;
                            }
                            changed
                        },
                    );
                    if filter.matches(
                        "Software updates",
                        "Check GitHub for a newer release and install it.",
                        Level::Standard,
                    ) {
                        let busy = update.status.busy();
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("Software updates")
                                        .font(theme::sans(13.0))
                                        .color(theme::foreground()),
                                );
                                ui.label(
                                    RichText::new(update_status_text(update))
                                        .font(theme::sans(11.5))
                                        .color(
                                            if matches!(update.status, UpdateStatus::Failed(_)) {
                                                theme::danger()
                                            } else {
                                                theme::secondary()
                                            },
                                        ),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if update.info.is_some()
                                    && !busy
                                    && ui.button("Download and install").clicked()
                                {
                                    self.install_update_requested = true;
                                }
                                if ui
                                    .add_enabled(!busy, egui::Button::new("Check now"))
                                    .clicked()
                                {
                                    self.check_update_requested = true;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.separator();
                    }

                    if filter.matches(
                        "Settings backup",
                        "Export or import all settings, profiles and shortcuts as JSON.",
                        Level::Standard,
                    ) {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("Settings backup")
                                        .font(theme::sans(13.0))
                                        .color(theme::foreground()),
                                );
                                ui.label(
                                    RichText::new(
                                        "Export or import all settings, profiles and shortcuts as JSON.",
                                    )
                                    .font(theme::sans(11.5))
                                    .color(theme::secondary()),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Import…").clicked() {
                                    self.import_settings_requested = true;
                                }
                                if ui.button("Export…").clicked() {
                                    self.export_settings_requested = true;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.separator();
                    }
                }
            }
            changed |= section_changed;
        }
        changed
    }

    fn subtitles_behavior(
        &mut self,
        ui: &mut Ui,
        settings: &mut Settings,
        defaults: &Settings,
        filter: &Filter,
        state: &PlaybackState,
        delay_request: &mut Option<f64>,
    ) -> bool {
        let mut changed = false;
        subtitle_group(ui, filter, "Synchronization", Level::Standard);
        if !filter.searching() {
            ui.label(
                RichText::new(format!("Current track: {}", subtitle_track_label(state)))
                    .font(theme::sans(11.0))
                    .color(theme::tertiary()),
            );
            ui.add_space(4.0);
        }
        changed |= row(
            ui,
            filter,
            "Subtitle delay",
            "Positive values show subtitles later. Saved for the current file.",
            Level::Standard,
            Some("Live"),
            |ui| {
                let mut value = if state.sub_delay.is_finite() {
                    state.sub_delay.clamp(-10.0, 10.0)
                } else {
                    0.0
                };
                let mut changed = false;
                ui.add_enabled_ui(state.path.is_some(), |ui| {
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (label, delta) in [("-1", -1.0), ("-0.1", -0.1)] {
                            if ui.small_button(label).clicked() {
                                *delay_request = Some((value + delta).clamp(-10.0, 10.0));
                                changed = true;
                            }
                        }
                        if ui
                            .add(
                                egui::DragValue::new(&mut value)
                                    .range(-10.0..=10.0)
                                    .speed(0.05)
                                    .fixed_decimals(2)
                                    .suffix(" s"),
                            )
                            .changed()
                        {
                            *delay_request = Some(value.clamp(-10.0, 10.0));
                            changed = true;
                        }
                        for (label, delta) in [("+0.1", 0.1), ("+1", 1.0)] {
                            if ui.small_button(label).clicked() {
                                *delay_request = Some((value + delta).clamp(-10.0, 10.0));
                                changed = true;
                            }
                        }
                        if ui.small_button("Reset").clicked() {
                            *delay_request = Some(0.0);
                            changed = true;
                        }
                    });
                });
                changed
            },
        );
        changed |= style_toggle(
            ui,
            filter,
            "Fix timing",
            "Repair overlapping or very short cues when mpv loads them.",
            Level::Expert,
            &mut settings.subtitles.fix_timing,
            defaults.subtitles.fix_timing,
        );

        if subtitle_group(ui, filter, "Tracks and language", Level::Expert) {
            ui.label(
                RichText::new("These choices apply when the next file loads.")
                    .font(theme::sans(10.5))
                    .color(theme::tertiary()),
            );
            ui.add_space(4.0);
        }
        changed |= style_combo(
            ui,
            filter,
            "Automatic subtitles",
            "How mpv picks subtitle files next to the video.",
            Level::Expert,
            &mut settings.subtitles.auto,
            defaults.subtitles.auto,
            &[
                (SubtitleAuto::No, "Off"),
                (SubtitleAuto::Exact, "Exact name"),
                (SubtitleAuto::Fuzzy, "Fuzzy name"),
                (SubtitleAuto::All, "All matching"),
            ],
        );
        changed |= row(
            ui,
            filter,
            "Preferred languages",
            "Comma-separated ISO codes, preferred first.",
            Level::Expert,
            Some("Next file"),
            |ui| {
                let was =
                    settings.playback.subtitle_language != defaults.playback.subtitle_language;
                let mut changed = text(ui, &mut settings.playback.subtitle_language);
                if reset(ui, was) {
                    settings.playback.subtitle_language =
                        defaults.playback.subtitle_language.clone();
                    changed = true;
                }
                changed
            },
        );
        changed |= style_combo(
            ui,
            filter,
            "Language fallback",
            "What mpv does when no preferred language matches.",
            Level::Expert,
            &mut settings.subtitles.fallback,
            defaults.subtitles.fallback,
            &[
                (SubtitleFallback::No, "No subtitles"),
                (SubtitleFallback::Default, "Default track"),
                (SubtitleFallback::Yes, "Any subtitle"),
            ],
        );
        changed |= style_combo(
            ui,
            filter,
            "Forced fallback",
            "Whether forced subtitles can stand in for a full track.",
            Level::Expert,
            &mut settings.subtitles.fallback_forced,
            defaults.subtitles.fallback_forced,
            &[
                (SubtitleForcedFallback::No, "Never"),
                (SubtitleForcedFallback::Yes, "When no full track"),
                (SubtitleForcedFallback::Always, "Always"),
            ],
        );
        changed |= style_combo(
            ui,
            filter,
            "Subtitles matching audio",
            "Prefer subtitles in the same language as the selected audio.",
            Level::Expert,
            &mut settings.subtitles.matching_audio,
            defaults.subtitles.matching_audio,
            &[
                (SubtitleMatchingAudio::No, "Off"),
                (SubtitleMatchingAudio::Forced, "Forced only"),
                (SubtitleMatchingAudio::Yes, "Yes"),
            ],
        );
        changed |= style_toggle(
            ui,
            filter,
            "Prefer the OS language",
            "Include the desktop language when choosing a track.",
            Level::Expert,
            &mut settings.subtitles.match_os_language,
            defaults.subtitles.match_os_language,
        );
        changed |= style_toggle(
            ui,
            filter,
            "Remove SDH annotations",
            "Strip sound descriptions and speaker labels from subtitles.",
            Level::Expert,
            &mut settings.subtitles.filter_sdh,
            defaults.subtitles.filter_sdh,
        );

        if subtitle_group(ui, filter, "File handling", Level::Advanced) {
            ui.label(
                RichText::new("Used when mpv loads the next file.")
                    .font(theme::sans(10.5))
                    .color(theme::tertiary()),
            );
            ui.add_space(4.0);
        }
        let (folders_help, folders_hint) = if cfg!(windows) {
            (
                "Semicolon-separated folders searched for sidecar subtitles.",
                r"C:\Movies\Subs;D:\TV\Subs",
            )
        } else {
            (
                "Colon-separated folders searched for sidecar subtitles.",
                "/movies/subs:/tv/subs",
            )
        };
        changed |= style_text(
            ui,
            filter,
            "Extra subtitle folders",
            folders_help,
            Level::Advanced,
            &mut settings.subtitles.file_paths,
            &defaults.subtitles.file_paths,
            folders_hint,
            512,
        );
        changed |= style_text(
            ui,
            filter,
            "Subtitle encoding",
            "Text encoding for external subtitles; auto lets mpv detect it.",
            Level::Advanced,
            &mut settings.subtitles.codepage,
            &defaults.subtitles.codepage,
            "auto",
            64,
        );

        subtitle_group(ui, filter, "ASS / SSA", Level::Expert);
        changed |= style_combo(
            ui,
            filter,
            "ASS override",
            "ASS files carry their own fonts and alignment. “Force my style” applies your Appearance settings, “Strip ASS styling” drops the file's styling, and the other modes keep the file's look.",
            Level::Expert,
            &mut settings.subtitles.ass_override,
            defaults.subtitles.ass_override,
            &[
                (AssOverride::No, "Keep original styling"),
                (AssOverride::Yes, "Apply ASS overrides"),
                (AssOverride::Scale, "Scale original styling"),
                (AssOverride::Force, "Force my style"),
                (AssOverride::Strip, "Strip ASS styling"),
            ],
        );
        changed |= style_toggle(
            ui,
            filter,
            "Force ASS margins",
            "Ignore the subtitle file's own margins.",
            Level::Advanced,
            &mut settings.subtitles.ass_force_margins,
            defaults.subtitles.ass_force_margins,
        );
        changed |= style_toggle(
            ui,
            filter,
            "Justify ASS text",
            "Stretch lines to the subtitle margins.",
            Level::Advanced,
            &mut settings.subtitles.ass_justify,
            defaults.subtitles.ass_justify,
        );
        changed |= style_toggle(
            ui,
            filter,
            "Use embedded fonts",
            "Let ASS files use fonts attached to the container.",
            Level::Expert,
            &mut settings.subtitles.embedded_fonts,
            defaults.subtitles.embedded_fonts,
        );
        changed |= style_toggle(
            ui,
            filter,
            "Scale ASS with the window",
            "Scale ASS rendering when the window changes size.",
            Level::Advanced,
            &mut settings.subtitles.ass_scale_with_window,
            defaults.subtitles.ass_scale_with_window,
        );
        changed |= style_text(
            ui,
            filter,
            "ASS style overrides",
            "Comma-separated ASS parameters, e.g. FontName=Noto Sans,Outline=2.",
            Level::Advanced,
            &mut settings.subtitles.ass_style_overrides,
            &defaults.subtitles.ass_style_overrides,
            "FontName=Noto Sans,Outline=2",
            512,
        );

        subtitle_group(ui, filter, "Rendering", Level::Advanced);
        changed |= style_toggle(
            ui,
            filter,
            "Scale with the window",
            "Grow and shrink subtitles with the video window.",
            Level::Advanced,
            &mut settings.subtitles.scale_with_window,
            defaults.subtitles.scale_with_window,
        );
        changed |= style_toggle(
            ui,
            filter,
            "Scale by the window",
            "Treat Subtitle size as relative to the window.",
            Level::Advanced,
            &mut settings.subtitles.scale_by_window,
            defaults.subtitles.scale_by_window,
        );
        changed |= style_toggle(
            ui,
            filter,
            "Respect video margins",
            "Keep subtitles out of the letterbox area.",
            Level::Advanced,
            &mut settings.subtitles.use_margins,
            defaults.subtitles.use_margins,
        );
        changed |= style_combo(
            ui,
            filter,
            "Hinting",
            "Font hinting for bitmap subtitle rendering.",
            Level::Advanced,
            &mut settings.subtitles.hinting,
            defaults.subtitles.hinting,
            &[
                (SubtitleHinting::None, "None"),
                (SubtitleHinting::Light, "Light"),
                (SubtitleHinting::Normal, "Normal"),
                (SubtitleHinting::Native, "Native"),
            ],
        );
        changed |= style_combo(
            ui,
            filter,
            "Text shaper",
            "Complex shaping handles Arabic and Indic scripts better.",
            Level::Advanced,
            &mut settings.subtitles.shaper,
            defaults.subtitles.shaper,
            &[
                (SubtitleShaper::Simple, "Simple"),
                (SubtitleShaper::Complex, "Complex"),
            ],
        );

        subtitle_group(ui, filter, "Profiles", Level::Expert);
        changed |= row(
            ui,
            filter,
            "Subtitle profiles",
            "Save and reuse appearance and position without playback state.",
            Level::Expert,
            None,
            |ui| {
                ui.label(
                    RichText::new(format!("{} saved", settings.subtitle_profiles.len()))
                        .font(theme::sans(11.0))
                        .color(theme::tertiary()),
                );
                if ui.button("Manage…").clicked() {
                    self.subtitle_profiles_open = true;
                }
                false
            },
        );
        changed
    }
}

fn subtitles_appearance(
    ui: &mut Ui,
    settings: &mut Settings,
    defaults: &Settings,
    filter: &Filter,
) -> bool {
    let mut changed = false;
    if subtitle_group(ui, filter, "Appearance", Level::Standard)
        && !matches!(
            settings.subtitles.ass_override,
            AssOverride::Force | AssOverride::Strip
        )
    {
        ui.label(
            RichText::new(
                "ASS subtitles keep their own styling until ASS override is “Force my style” or “Strip ASS styling”.",
            )
            .font(theme::sans(10.5))
            .color(theme::tertiary()),
        );
    }
    changed |= style_number(
        ui,
        filter,
        "Subtitle size",
        "Scales the whole subtitle rendering; live on the current file.",
        Level::Standard,
        &mut settings.subtitles.scale,
        defaults.subtitles.scale,
        0.5..=2.0,
        0.05,
        "×",
    );
    changed |= style_text(
        ui,
        filter,
        "Font",
        "Fontconfig family name, e.g. Inter or Noto Sans.",
        Level::Expert,
        &mut settings.subtitles.font,
        &defaults.subtitles.font,
        "sans-serif",
        80,
    );
    changed |= style_number(
        ui,
        filter,
        "Font size",
        "Base size in pixels before Subtitle size is applied.",
        Level::Expert,
        &mut settings.subtitles.font_size,
        defaults.subtitles.font_size,
        8.0..=200.0,
        0.5,
        " px",
    );
    changed |= style_toggle(
        ui,
        filter,
        "Bold",
        "Use the bold face of the chosen font.",
        Level::Expert,
        &mut settings.subtitles.bold,
        defaults.subtitles.bold,
    );
    changed |= style_toggle(
        ui,
        filter,
        "Italic",
        "Use the italic face of the chosen font.",
        Level::Expert,
        &mut settings.subtitles.italic,
        defaults.subtitles.italic,
    );
    changed |= style_number(
        ui,
        filter,
        "Line spacing",
        "Extra space between lines in pixels.",
        Level::Expert,
        &mut settings.subtitles.line_spacing,
        defaults.subtitles.line_spacing,
        -20.0..=20.0,
        0.5,
        " px",
    );
    changed |= style_number(
        ui,
        filter,
        "Letter spacing",
        "Extra space between letters in pixels.",
        Level::Expert,
        &mut settings.subtitles.letter_spacing,
        defaults.subtitles.letter_spacing,
        -5.0..=5.0,
        0.1,
        " px",
    );
    changed |= style_color(
        ui,
        filter,
        "Text color",
        "Subtitle text colour.",
        Level::Expert,
        &mut settings.subtitles.text_color,
        &defaults.subtitles.text_color,
    );
    changed |= style_int(
        ui,
        filter,
        "Text opacity",
        "0 makes the text invisible; 100 is fully opaque.",
        Level::Expert,
        &mut settings.subtitles.text_opacity,
        defaults.subtitles.text_opacity,
        0..=100,
        " %",
    );
    let outline_style = settings.subtitles.border_style == SubtitleBorderStyle::OutlineAndShadow;
    changed |= style_number(
        ui,
        filter,
        "Outline size",
        if outline_style {
            "Text outline in scaled pixels; 0 disables it."
        } else {
            "Padding of the background box, in scaled pixels."
        },
        Level::Expert,
        &mut settings.subtitles.border_size,
        defaults.subtitles.border_size,
        0.0..=10.0,
        0.05,
        " px",
    );
    changed |= style_color(
        ui,
        filter,
        "Outline color",
        if outline_style {
            "Colour of the text outline."
        } else {
            "Only applies with Border style “Outline and shadow”."
        },
        Level::Expert,
        &mut settings.subtitles.outline_color,
        &defaults.subtitles.outline_color,
    );
    changed |= style_color(
        ui,
        filter,
        "Background color",
        if outline_style {
            "Shadow colour; visible when Shadow offset is above 0."
        } else {
            "Background box colour."
        },
        Level::Expert,
        &mut settings.subtitles.background_color,
        &defaults.subtitles.background_color,
    );
    changed |= style_int(
        ui,
        filter,
        "Background opacity",
        if outline_style {
            "Opacity of the text shadow."
        } else {
            "Opacity of the background box."
        },
        Level::Standard,
        &mut settings.subtitles.background_opacity,
        defaults.subtitles.background_opacity,
        0..=100,
        " %",
    );
    changed |= style_combo(
        ui,
        filter,
        "Border style",
        "Outline options apply only to Outline and shadow; background options only to boxes.",
        Level::Expert,
        &mut settings.subtitles.border_style,
        defaults.subtitles.border_style,
        &[
            (SubtitleBorderStyle::OutlineAndShadow, "Outline and shadow"),
            (SubtitleBorderStyle::OpaqueBox, "Opaque box"),
            (SubtitleBorderStyle::BackgroundBox, "Background box"),
        ],
    );
    changed |= style_number(
        ui,
        filter,
        "Shadow offset",
        if outline_style {
            "Displacement of the text shadow; 0 disables it."
        } else {
            "Only applies with Border style “Outline and shadow”."
        },
        Level::Expert,
        &mut settings.subtitles.shadow_offset,
        defaults.subtitles.shadow_offset,
        0.0..=10.0,
        0.05,
        " px",
    );

    subtitle_group(ui, filter, "Position", Level::Standard);
    changed |= style_int(
        ui,
        filter,
        "Vertical position",
        "0 is the top of the frame and 100 the bottom.",
        Level::Standard,
        &mut settings.subtitles.position,
        defaults.subtitles.position,
        0..=100,
        " %",
    );
    changed |= style_combo(
        ui,
        filter,
        "Horizontal alignment",
        "Anchors plain subtitles left, centre or right.",
        Level::Expert,
        &mut settings.subtitles.align_x,
        defaults.subtitles.align_x,
        &[
            (SubtitleAlignX::Left, "Left"),
            (SubtitleAlignX::Center, "Centre"),
            (SubtitleAlignX::Right, "Right"),
        ],
    );
    changed |= row(
        ui,
        filter,
        "Position preset",
        "Quickly place subtitles at the top, middle or bottom.",
        Level::Expert,
        None,
        |ui| {
            let was = settings.subtitles.position != defaults.subtitles.position;
            let mut changed = position_preset(ui, &mut settings.subtitles.position);
            if reset(ui, was) {
                settings.subtitles.position = defaults.subtitles.position;
                changed = true;
            }
            changed
        },
    );
    changed |= style_int(
        ui,
        filter,
        "Horizontal margin",
        "Minimum side margin in pixels.",
        Level::Expert,
        &mut settings.subtitles.margin_x,
        defaults.subtitles.margin_x,
        0..=500,
        " px",
    );
    changed |= style_int(
        ui,
        filter,
        "Vertical margin",
        "Distance from the anchored edge in pixels.",
        Level::Expert,
        &mut settings.subtitles.margin_y,
        defaults.subtitles.margin_y,
        0..=500,
        " px",
    );

    changed
}

fn section_heading(title: &str) -> RichText {
    RichText::new(title)
        .font(theme::semibold(15.0))
        .color(theme::foreground())
}

/// A pinned preview for the Subtitles section. The real font and ASS overrides
/// are applied by mpv; this shows the layout the settings describe.
enum SubtitleProfileAction {
    Apply(usize),
    Rename(usize),
    Duplicate(usize),
    Delete(usize),
}

fn subtitle_profiles_panel(
    ctx: &egui::Context,
    settings: &mut Settings,
    name: &mut String,
    selected: &mut Option<usize>,
    open: &mut bool,
) -> bool {
    if !*open {
        return false;
    }
    let mut action = None;
    let mut save = false;
    let mut reset = false;
    let frame = egui::Frame::new()
        .fill(theme::surface())
        .stroke(Stroke::new(1.0, theme::hairline()))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(20));
    let modal = egui::Modal::new(egui::Id::unique("cerium-subtitle-profiles"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(super::modal_width(ui.ctx(), 460.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Subtitle profiles")
                        .font(theme::semibold(15.0))
                        .color(theme::foreground()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        ui.close();
                    }
                });
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Appearance and position only. Track choice, delay and file handling stay in Settings.",
                )
                .font(theme::sans(12.0))
                .color(theme::secondary()),
            );
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            if settings.subtitle_profiles.is_empty() {
                ui.label(
                    RichText::new(
                        "No profiles yet. Style the preview the way you like, name it below and save.",
                    )
                    .font(theme::sans(12.0))
                    .color(theme::tertiary()),
                );
            } else {
                egui::ScrollArea::vertical()
                    .max_height(180.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (index, profile) in settings.subtitle_profiles.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&profile.name)
                                        .font(theme::sans(12.0))
                                        .color(theme::foreground()),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button("Delete").clicked() {
                                        action = Some(SubtitleProfileAction::Delete(index));
                                    }
                                    if ui
                                        .add_enabled(
                                            settings.subtitle_profiles.len() < PROFILE_LIMIT,
                                            egui::Button::new("Duplicate"),
                                        )
                                        .clicked()
                                    {
                                        action = Some(SubtitleProfileAction::Duplicate(index));
                                    }
                                    if ui.button("Rename").clicked() {
                                        action = Some(SubtitleProfileAction::Rename(index));
                                    }
                                    if ui.button("Apply").clicked() {
                                        action = Some(SubtitleProfileAction::Apply(index));
                                    }
                                });
                            });
                        }
                    });
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(name)
                        .hint_text("Profile name")
                        .desired_width(200.0)
                        .char_limit(PROFILE_NAME_MAX),
                );
                let trimmed = name.trim();
                let collides = settings.subtitle_profiles.iter().enumerate().any(
                    |(index, profile)| {
                        Some(index) != *selected
                            && profile.name.eq_ignore_ascii_case(trimmed)
                    },
                );
                let updates_existing = selected
                    .is_some_and(|index| index < settings.subtitle_profiles.len())
                    || settings
                        .subtitle_profiles
                        .iter()
                        .any(|profile| profile.name.eq_ignore_ascii_case(trimmed));
                let at_limit = settings.subtitle_profiles.len() >= PROFILE_LIMIT;
                if ui
                    .add_enabled(
                        !trimmed.is_empty() && !collides && (updates_existing || !at_limit),
                        egui::Button::new("Save current"),
                    )
                    .clicked()
                {
                    save = true;
                }
                if ui.button("Reset style").clicked() {
                    reset = true;
                }
            });
            ui.add_space(4.0);
            let hint = if settings.subtitle_profiles.len() >= PROFILE_LIMIT {
                "Profile limit reached; delete one or save over an existing name. Rename fills the field with that profile."
            } else {
                "Saving over an existing name updates it; Rename fills the field with that profile."
            };
            ui.label(
                RichText::new(hint)
                    .font(theme::sans(11.0))
                    .color(theme::tertiary()),
            );
        });
    if modal.should_close() {
        *open = false;
        // A half-finished rename must not leak into the next open, where
        // Save would overwrite that profile.
        *selected = None;
        name.clear();
    }

    let mut changed = false;
    match action {
        Some(SubtitleProfileAction::Apply(index)) => {
            if let Some(profile) = settings.subtitle_profiles.get(index) {
                settings.subtitles.set_style(&profile.style);
                changed = true;
            }
        }
        Some(SubtitleProfileAction::Rename(index)) => {
            if let Some(profile) = settings.subtitle_profiles.get(index) {
                *name = profile.name.clone();
                *selected = Some(index);
            }
        }
        Some(SubtitleProfileAction::Duplicate(index)) => {
            if settings.subtitle_profiles.len() < PROFILE_LIMIT {
                if let Some(profile) = settings.subtitle_profiles.get(index).cloned() {
                    let candidate = duplicate_profile_name(settings, &profile.name);
                    settings.subtitle_profiles.push(SubtitleProfile {
                        name: candidate,
                        style: profile.style,
                    });
                    changed = true;
                }
            }
        }
        Some(SubtitleProfileAction::Delete(index)) if index < settings.subtitle_profiles.len() => {
            settings.subtitle_profiles.remove(index);
            match *selected {
                Some(current) if current == index => *selected = None,
                Some(current) if current > index => *selected = Some(current - 1),
                _ => {}
            }
            changed = true;
        }
        Some(SubtitleProfileAction::Delete(_)) => {}
        None => {}
    }

    if reset {
        settings.subtitles.set_style(&SubtitleStyle::default());
        changed = true;
    }
    if save && save_subtitle_profile(settings, name.trim(), *selected) {
        changed = true;
        *selected = None;
        name.clear();
    }
    changed
}

/// A unique "<name> copy" variant that fits `PROFILE_NAME_MAX`.
fn duplicate_profile_name(settings: &Settings, name: &str) -> String {
    let taken = |candidate: &str| {
        settings
            .subtitle_profiles
            .iter()
            .any(|profile| profile.name.eq_ignore_ascii_case(candidate))
    };
    for suffix in 1.. {
        let tail = if suffix == 1 {
            " copy".to_string()
        } else {
            format!(" copy {suffix}")
        };
        let keep = PROFILE_NAME_MAX.saturating_sub(tail.chars().count());
        let base: String = name.chars().take(keep).collect();
        let candidate = format!("{}{tail}", base.trim_end());
        if !taken(&candidate) {
            return candidate;
        }
    }
    unreachable!("suffix search always finds a free name")
}

/// Save the current style under `name`. Renaming `selected` onto another
/// profile's name, and adding past `PROFILE_LIMIT`, fail without touching
/// anything (the caller keeps the typed name).
fn save_subtitle_profile(settings: &mut Settings, name: &str, selected: Option<usize>) -> bool {
    if name.is_empty() || name.chars().count() > PROFILE_NAME_MAX {
        return false;
    }
    // Renaming the selected profile onto another profile's name is a
    // collision; saving over an existing name with no selection updates it.
    let collides = selected.is_some_and(|selected| {
        settings
            .subtitle_profiles
            .iter()
            .enumerate()
            .any(|(index, profile)| index != selected && profile.name.eq_ignore_ascii_case(name))
    });
    if collides {
        return false;
    }
    let style = settings.subtitles.style();
    let existing = selected
        .filter(|index| *index < settings.subtitle_profiles.len())
        .or_else(|| {
            settings
                .subtitle_profiles
                .iter()
                .position(|profile| profile.name.eq_ignore_ascii_case(name))
        });
    match existing {
        Some(index) => {
            let profile = &mut settings.subtitle_profiles[index];
            profile.name = name.to_string();
            profile.style = style;
            true
        }
        None if settings.subtitle_profiles.len() < PROFILE_LIMIT => {
            settings.subtitle_profiles.push(SubtitleProfile {
                name: name.to_string(),
                style,
            });
            true
        }
        None => false,
    }
}

fn subtitle_preview(ui: &mut Ui, subtitles: &mut SubtitleSettings) -> bool {
    let mut changed = false;
    let size =
        (13.0_f32 * subtitles.scale as f32 * (subtitles.font_size as f32 / 38.0)).clamp(8.0, 40.0);
    let (font, fallback) = preview_font(ui, subtitles, size);
    let hint = match &fallback {
        Some((requested, resolved)) => format!(
            "“{requested}” isn’t installed; using “{resolved}”. Drag to set the vertical position."
        ),
        None => "Approximate ASS rendering. Drag to set the vertical position.".to_string(),
    };
    let hint_color = if fallback.is_some() {
        theme::accent()
    } else {
        theme::tertiary()
    };
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Preview")
                .font(theme::sans(12.0))
                .color(theme::secondary()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(hint)
                    .font(theme::sans(10.5))
                    .color(hint_color),
            );
        });
    });
    ui.add_space(4.0);
    let width = ui.available_width().max(240.0);
    let height = 150.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    if response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let travel = (rect.height() - 20.0).max(1.0);
            let position = (pointer.y - rect.top() - 10.0) / travel * 100.0;
            let position = position.clamp(0.0, 100.0).round() as i32;
            if position != subtitles.position {
                subtitles.position = position;
                changed = true;
            }
        }
    }
    let painter = ui.painter_at(rect);
    // A fake video frame, so the scene stays dark in either appearance:
    // subtitle colours are chosen against picture, not against the page.
    // The hairline keeps the frame's edge defined on a light page.
    painter.rect_filled(rect, 8.0, Color32::from_rgb(16, 18, 22));
    painter.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, theme::hairline()),
        StrokeKind::Inside,
    );
    let scene = rect.shrink(2.0);
    let split = scene.width() * 0.38;
    painter.rect_filled(
        egui::Rect::from_min_size(scene.min, Vec2::new(split, scene.height())),
        0.0,
        Color32::from_rgb(29, 45, 49),
    );
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(scene.left() + split, scene.top()),
            Vec2::new(scene.width() - split, scene.height()),
        ),
        0.0,
        Color32::from_rgb(47, 38, 29),
    );
    painter.circle_filled(
        rect.center() + Vec2::new(-rect.width() * 0.18, 0.0),
        rect.height() * 0.42,
        Color32::from_white_alpha(7),
    );

    let color = preview_color(&subtitles.text_color, subtitles.text_opacity);
    let outline_color = preview_color(&subtitles.outline_color, 100);
    let box_color = preview_color(&subtitles.background_color, subtitles.background_opacity);
    let spacing = (subtitles.letter_spacing as f32 * size / 38.0).clamp(-4.0, 8.0);
    let line_extra = subtitles.line_spacing as f32 * size / 38.0;
    let line_height = (size * 1.2 + line_extra).max(size * 0.9);
    let line1 = preview_galley(&painter, "Subtitle preview", &font, color, spacing);
    let line2 = preview_galley(&painter, "Background and outline", &font, color, spacing);
    let block = Vec2::new(line1.size().x.max(line2.size().x), line_height * 2.0);
    let (origin, background) = preview_layout(rect, subtitles, block);

    match subtitles.border_style {
        SubtitleBorderStyle::OutlineAndShadow => {
            let shadow = (subtitles.shadow_offset as f32 * size / 38.0).clamp(0.0, 6.0);
            if shadow > 0.2 {
                let offset = Vec2::splat(shadow);
                painter.galley(origin + offset, line1.clone(), box_color);
                painter.galley(
                    origin + offset + Vec2::new(0.0, line_height),
                    line2.clone(),
                    box_color,
                );
            }
            let outline = (subtitles.border_size as f32 * size / 38.0).clamp(0.0, 4.0);
            if outline > 0.2 {
                // egui text has no stroke, so dilate the glyphs with offset copies.
                let steps = outline.ceil() as i32;
                let step = outline / steps as f32;
                for ix in -steps..=steps {
                    for iy in -steps..=steps {
                        if ix * ix + iy * iy > steps * steps {
                            continue;
                        }
                        let offset = Vec2::new(ix as f32 * step, iy as f32 * step);
                        painter.galley(origin + offset, line1.clone(), outline_color);
                        painter.galley(
                            origin + offset + Vec2::new(0.0, line_height),
                            line2.clone(),
                            outline_color,
                        );
                    }
                }
            }
        }
        SubtitleBorderStyle::OpaqueBox => {
            if box_color.a() > 0 {
                painter.rect_filled(background, 1.0, box_color);
            }
        }
        SubtitleBorderStyle::BackgroundBox => {
            if box_color.a() > 0 {
                painter.rect_filled(background, 3.0, box_color);
            }
        }
    }

    painter.galley(origin, line1, color);
    painter.galley(origin + Vec2::new(0.0, line_height), line2, color);
    changed
}

fn preview_galley(
    painter: &egui::Painter,
    text: &str,
    font: &egui::FontId,
    color: Color32,
    spacing: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font.clone(),
            color,
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    painter.layout_job(job)
}

/// The one font slot the subtitle preview owns in egui's definitions.
/// Installing a new face replaces this slot instead of registering a new
/// family per keystroke, so font bytes never accumulate.
const PREVIEW_FONT_SLOT: &str = "subtitle-preview";
/// Typing settles this long before fontconfig is consulted.
const PREVIEW_FONT_DEBOUNCE: Duration = Duration::from_millis(250);
/// Largest font file the preview will read (big CJK collections included).
const PREVIEW_FONT_MAX_BYTES: u64 = 64 * 1024 * 1024;

struct LoadedPreviewFont {
    key: String,
    fallback: Option<(String, String)>,
    font: Option<(Vec<u8>, u32)>,
}

#[derive(Default)]
struct PreviewFontState {
    loaded_key: Option<String>,
    family: Option<egui::FontFamily>,
    fallback: Option<(String, String)>,
    installed_at: Option<Instant>,
    pending_key: Option<String>,
    pending_since: Option<Instant>,
    receiver: Option<mpsc::Receiver<LoadedPreviewFont>>,
}

/// Loads the font fontconfig would give mpv, so the preview shows the real
/// face. Resolution and file IO run on a background thread after a short
/// debounce; while a new face loads, the previous one stays on screen.
fn preview_font(
    ui: &Ui,
    subtitles: &SubtitleSettings,
    size: f32,
) -> (egui::FontId, Option<(String, String)>) {
    let requested = subtitles.font.trim();
    let requested = if requested.is_empty() {
        "sans-serif"
    } else {
        requested
    };
    let key = format!("{requested}|{}|{}", subtitles.bold, subtitles.italic);
    let cache_id = egui::Id::unique("cerium.subtitle_preview.font");
    let shared = ui
        .data(|data| data.get_temp::<Arc<Mutex<PreviewFontState>>>(cache_id))
        .unwrap_or_else(|| {
            let shared = Arc::new(Mutex::new(PreviewFontState::default()));
            ui.data_mut(|data| data.insert_temp(cache_id, shared.clone()));
            shared
        });
    let mut state = shared.lock().unwrap_or_else(|error| error.into_inner());

    // Install a finished load, if it is still the one being waited for.
    if let Some(receiver) = &state.receiver {
        match receiver.try_recv() {
            Ok(loaded) => {
                state.receiver = None;
                if state.pending_key.as_deref() == Some(loaded.key.as_str()) {
                    state.pending_key = None;
                    state.pending_since = None;
                    state.loaded_key = Some(loaded.key);
                    state.fallback = loaded.fallback;
                    state.family = Some(match loaded.font {
                        Some((bytes, index)) => install_preview_font(ui.ctx(), bytes, index),
                        None => egui::FontFamily::Proportional,
                    });
                    state.installed_at = Some(Instant::now());
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                state.receiver = None;
                if let Some(pending) = state.pending_key.take() {
                    state.pending_since = None;
                    state.loaded_key = Some(pending);
                    state.family = Some(egui::FontFamily::Proportional);
                    state.fallback = None;
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    if state.loaded_key.as_deref() == Some(key.as_str()) {
        let family = state
            .family
            .clone()
            .unwrap_or(egui::FontFamily::Proportional);
        let bound = ui
            .ctx()
            .fonts(|fonts| fonts.definitions().families.contains_key(&family));
        if bound {
            return (egui::FontId::new(size, family), state.fallback.clone());
        }
        // Installed last pass; egui binds it at the next one. If it is still
        // unbound long after installing, the definitions were replaced
        // under us: forget the load so it runs again.
        if state
            .installed_at
            .is_some_and(|at| at.elapsed() > Duration::from_secs(1))
        {
            state.loaded_key = None;
            state.family = None;
            state.installed_at = None;
        } else {
            ui.ctx().request_repaint();
            return (
                egui::FontId::new(size, egui::FontFamily::Proportional),
                state.fallback.clone(),
            );
        }
    }

    if state.pending_key.as_deref() != Some(key.as_str()) {
        state.pending_key = Some(key.clone());
        state.pending_since = Some(Instant::now());
        // Any in-flight load is for a stale key; its result is dropped by
        // the key check above, and the receiver is replaced below.
        state.receiver = None;
    }
    let waited = state
        .pending_since
        .map(|since| since.elapsed())
        .unwrap_or_default();
    if state.receiver.is_none() {
        if waited >= PREVIEW_FONT_DEBOUNCE {
            let (sender, receiver) = mpsc::channel();
            let ctx = ui.ctx().clone();
            let requested = requested.to_string();
            let (bold, italic) = (subtitles.bold, subtitles.italic);
            std::thread::spawn(move || {
                let loaded = load_preview_font(&requested, bold, italic, key);
                let _ = sender.send(loaded);
                ctx.request_repaint();
            });
            state.receiver = Some(receiver);
        } else {
            ui.ctx()
                .request_repaint_after(PREVIEW_FONT_DEBOUNCE - waited);
        }
    }

    // Previous face (or the default) until the new one is bound.
    let family = state
        .family
        .clone()
        .filter(|family| {
            ui.ctx()
                .fonts(|fonts| fonts.definitions().families.contains_key(family))
        })
        .unwrap_or(egui::FontFamily::Proportional);
    (egui::FontId::new(size, family), state.fallback.clone())
}

/// Replace the preview slot in the current font definitions, dropping any
/// faces earlier versions of this code registered per keystroke.
fn install_preview_font(ctx: &egui::Context, bytes: Vec<u8>, index: u32) -> egui::FontFamily {
    let mut definitions = ctx.fonts(|fonts| fonts.definitions().clone());
    definitions
        .font_data
        .retain(|name, _| !name.starts_with(PREVIEW_FONT_SLOT));
    definitions.families.retain(|family, _| match family {
        egui::FontFamily::Name(name) => !name.starts_with(PREVIEW_FONT_SLOT),
        _ => true,
    });
    let mut data = egui::FontData::from_owned(bytes);
    data.index = index;
    definitions
        .font_data
        .insert(PREVIEW_FONT_SLOT.to_string(), Arc::new(data));
    let mut faces = vec![PREVIEW_FONT_SLOT.to_string()];
    if let Some(proportional) = definitions.families.get(&egui::FontFamily::Proportional) {
        faces.extend(
            proportional
                .iter()
                .filter(|name| !name.starts_with(PREVIEW_FONT_SLOT))
                .cloned(),
        );
    }
    let family = egui::FontFamily::Name(PREVIEW_FONT_SLOT.into());
    definitions.families.insert(family.clone(), faces);
    ctx.set_fonts(definitions);
    ctx.request_repaint();
    family
}

fn load_preview_font(requested: &str, bold: bool, italic: bool, key: String) -> LoadedPreviewFont {
    use std::io::Read as _;

    let mut fallback = None;
    let mut font = None;
    if let Some((resolved, path, index, missing)) = resolve_preview_font(requested, bold, italic) {
        if missing {
            fallback = Some((requested.to_string(), resolved));
        }
        font = std::fs::File::open(&path).ok().and_then(|file| {
            if file.metadata().map(|meta| meta.len()).unwrap_or(u64::MAX) > PREVIEW_FONT_MAX_BYTES {
                return None;
            }
            let mut bytes = Vec::new();
            file.take(PREVIEW_FONT_MAX_BYTES + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            (bytes.len() as u64 <= PREVIEW_FONT_MAX_BYTES).then_some((bytes, index))
        });
    }
    LoadedPreviewFont {
        key,
        fallback,
        font,
    }
}

/// Mirrors mpv's fontconfig lookup: family, bold/italic face, file and the
/// face index inside a collection. Windows has no fontconfig, so the
/// preview keeps the default face there instead of spawning a missing
/// `fc-match` on every keystroke.
fn resolve_preview_font(
    requested: &str,
    bold: bool,
    italic: bool,
) -> Option<(String, String, u32, bool)> {
    if cfg!(windows) {
        return resolve_preview_font_windows(requested, bold, italic);
    }
    let weight = if bold { "bold" } else { "regular" };
    let slant = if italic { "italic" } else { "roman" };
    let pattern = format!(
        "{}:weight={weight}:slant={slant}",
        escape_fontconfig_pattern(requested)
    );
    let output = std::process::Command::new("fc-match")
        .args(["-f", "%{family}\t%{file}\t%{index}", "--", &pattern])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut fields = text.split('\t');
    let families = fields.next()?;
    let path = fields.next()?.trim().to_string();
    let index = fields
        .next()
        .and_then(|value| value.trim().parse::<u32>().ok())
        .unwrap_or(0);
    let resolved = families.split(',').next()?.trim().to_string();
    let supported = ["ttf", "otf", "ttc", "otc"].iter().any(|extension| {
        path.to_ascii_lowercase()
            .ends_with(&format!(".{extension}"))
    });
    if resolved.is_empty() || !supported {
        return None;
    }
    let generic = matches!(
        requested.to_ascii_lowercase().as_str(),
        "sans-serif" | "serif" | "monospace" | "cursive" | "fantasy" | "system-ui"
    );
    let missing = !generic && normalize_family(requested) != normalize_family(&resolved);
    Some((resolved, path, index, missing))
}

/// Windows has no fontconfig; scan the system and per-user font folders
/// and match the family against file names (`DejaVuSans-Bold.ttf`,
/// `segoeui.ttf`). A heuristic, but it previews the real face for the
/// common families instead of always showing the default.
fn resolve_preview_font_windows(
    requested: &str,
    bold: bool,
    italic: bool,
) -> Option<(String, String, u32, bool)> {
    let mut dirs = Vec::new();
    if let Some(windir) = std::env::var_os("WINDIR") {
        dirs.push(std::path::PathBuf::from(windir).join("Fonts"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(
            std::path::PathBuf::from(local)
                .join("Microsoft")
                .join("Windows")
                .join("Fonts"),
        );
    }
    let mut names: Vec<(String, std::path::PathBuf)> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let supported = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    ["ttf", "otf", "ttc", "otc"]
                        .iter()
                        .any(|known| ext.eq_ignore_ascii_case(known))
                });
            if supported {
                if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                    names.push((name.to_string(), path));
                }
            }
        }
    }
    let file_names: Vec<&str> = names.iter().map(|(name, _)| name.as_str()).collect();
    let chosen = match_font_file(&file_names, requested, bold, italic)?;
    let path = names
        .iter()
        .find(|(name, _)| name == chosen)
        .map(|(_, path)| path.to_string_lossy().into_owned())?;
    Some((requested.trim().to_string(), path, 0, false))
}

/// Pick the file whose stem matches the family, preferring the asked
/// weight/slant suffixes. Pure so it is testable off Windows.
fn match_font_file<'a>(
    file_names: &[&'a str],
    requested: &str,
    bold: bool,
    italic: bool,
) -> Option<&'a str> {
    let compact = |value: &str| -> String {
        value
            .chars()
            .filter(|ch| ch.is_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase()
    };
    let family = compact(requested);
    if family.is_empty() {
        return None;
    }
    let mut best: Option<(i32, &str)> = None;
    for name in file_names {
        let stem = name.rsplit_once('.').map_or(*name, |(stem, _)| stem);
        let normalized = compact(stem);
        let Some(rest) = normalized.strip_prefix(&family) else {
            continue;
        };
        // The family must end at a word boundary, not mid-name
        // ("Arial" must not match "ArialNova").
        if !rest.is_empty()
            && ![
                "bold", "italic", "oblique", "regular", "bd", "it", "bi", "z",
            ]
            .iter()
            .any(|suffix| rest.starts_with(suffix))
        {
            continue;
        }
        let mut score = 0;
        let has_bold = rest.contains("bold") || rest == "bd" || rest == "z";
        let has_italic = rest.contains("italic") || rest.contains("oblique") || rest == "it";
        if has_bold == bold {
            score += 2;
        }
        if has_italic == italic {
            score += 2;
        }
        if rest.is_empty() {
            score += 1;
        }
        if best.is_none_or(|(best_score, _)| score > best_score) {
            best = Some((score, name));
        }
    }
    best.map(|(_, name)| name)
}

/// Escape fontconfig pattern metacharacters in a user-typed family name.
fn escape_fontconfig_pattern(name: &str) -> String {
    let mut escaped = String::with_capacity(name.len());
    for ch in name.chars() {
        match ch {
            '\\' | ':' | '=' | ',' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            ch if ch.is_control() => {}
            ch => escaped.push(ch),
        }
    }
    escaped
}

fn normalize_family(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

fn preview_color(value: &str, opacity: i32) -> Color32 {
    let color = theme::parse_hex(value).unwrap_or(Color32::WHITE);
    let alpha = (opacity.clamp(0, 100) as f32 / 100.0 * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Text origin and background box for a preview of `block`.
fn preview_layout(
    rect: egui::Rect,
    subtitles: &SubtitleSettings,
    block: Vec2,
) -> (egui::Pos2, egui::Rect) {
    let inset = 10.0;
    let margin_x =
        (subtitles.margin_x as f32 * rect.width() / 1280.0).clamp(0.0, rect.width() * 0.3);
    let margin_y =
        (subtitles.margin_y as f32 * rect.height() / 720.0).clamp(0.0, rect.height() * 0.3);
    let top = rect.top() + inset;
    let bottom = rect.bottom() - inset - margin_y;
    let travel = (bottom - top - block.y).max(0.0);
    let position = subtitles.position.clamp(0, 100) as f32 / 100.0;
    let y = top + travel * position;
    let raw_x = match subtitles.align_x {
        SubtitleAlignX::Left => rect.left() + inset + margin_x,
        SubtitleAlignX::Center => rect.center().x - block.x / 2.0,
        SubtitleAlignX::Right => rect.right() - inset - margin_x - block.x,
    };
    // Whatever the alignment and margin, the block stays inside the frame.
    let lo = rect.left() + inset;
    let hi = (rect.right() - inset - block.x).max(lo);
    let x = raw_x.clamp(lo, hi);
    // Box padding follows the outline size, as in libass; shadow offset
    // only displaces the shadow in Outline-and-shadow style.
    let pad = match subtitles.border_style {
        SubtitleBorderStyle::BackgroundBox => {
            (subtitles.border_size as f32 * rect.width() / 1280.0).clamp(0.0, 12.0)
        }
        _ => 0.0,
    };
    let background =
        egui::Rect::from_min_size(egui::pos2(x - pad, y - pad), block + Vec2::splat(pad * 2.0));
    (egui::pos2(x, y), background)
}

fn subtitle_group(ui: &mut Ui, filter: &Filter, title: &str, min_level: Level) -> bool {
    if filter.searching() || filter.level < min_level {
        return false;
    }
    ui.add_space(10.0);
    ui.label(
        RichText::new(title)
            .font(theme::semibold(12.5))
            .color(theme::secondary()),
    );
    ui.add_space(2.0);
    true
}

#[allow(clippy::too_many_arguments)]
fn style_number(
    ui: &mut Ui,
    filter: &Filter,
    label: &str,
    help: &str,
    level: Level,
    value: &mut f64,
    default: f64,
    range: RangeInclusive<f64>,
    speed: f64,
    suffix: &str,
) -> bool {
    row(ui, filter, label, help, level, None, |ui| {
        let was = *value != default;
        let mut changed = ui
            .add(
                egui::DragValue::new(value)
                    .range(range)
                    .speed(speed)
                    .fixed_decimals(2)
                    .suffix(suffix),
            )
            .changed();
        if reset(ui, was) {
            *value = default;
            changed = true;
        }
        changed
    })
}

#[allow(clippy::too_many_arguments)]
fn style_int(
    ui: &mut Ui,
    filter: &Filter,
    label: &str,
    help: &str,
    level: Level,
    value: &mut i32,
    default: i32,
    range: RangeInclusive<i32>,
    suffix: &str,
) -> bool {
    row(ui, filter, label, help, level, None, |ui| {
        let was = *value != default;
        let mut changed = number(ui, value, range, suffix);
        if reset(ui, was) {
            *value = default;
            changed = true;
        }
        changed
    })
}

#[allow(clippy::too_many_arguments)]
fn style_toggle(
    ui: &mut Ui,
    filter: &Filter,
    label: &str,
    help: &str,
    level: Level,
    value: &mut bool,
    default: bool,
) -> bool {
    row(ui, filter, label, help, level, None, |ui| {
        let was = *value != default;
        let mut changed = toggle(ui, value, label);
        if reset(ui, was) {
            *value = default;
            changed = true;
        }
        changed
    })
}

#[allow(clippy::too_many_arguments)]
fn style_text(
    ui: &mut Ui,
    filter: &Filter,
    label: &str,
    help: &str,
    level: Level,
    value: &mut String,
    default: &str,
    hint: &str,
    max: usize,
) -> bool {
    row(ui, filter, label, help, level, None, |ui| {
        let was = *value != default;
        let mut changed = ui
            .add(
                egui::TextEdit::singleline(value)
                    .desired_width(ui.available_width().min(240.0))
                    .hint_text(hint)
                    .char_limit(max),
            )
            .changed();
        if reset(ui, was) {
            *value = default.to_string();
            changed = true;
        }
        changed
    })
}

#[allow(clippy::too_many_arguments)]
fn style_color(
    ui: &mut Ui,
    filter: &Filter,
    label: &str,
    help: &str,
    level: Level,
    value: &mut String,
    default: &str,
) -> bool {
    row(ui, filter, label, help, level, None, |ui| {
        let was = *value != default;
        let mut changed = color_edit(ui, value, default);
        ui.label(
            RichText::new(value.as_str())
                .font(theme::mono(10.5))
                .color(theme::tertiary()),
        );
        if reset(ui, was) {
            *value = default.to_string();
            changed = true;
        }
        changed
    })
}

#[allow(clippy::too_many_arguments)]
fn style_combo<T: Copy + PartialEq>(
    ui: &mut Ui,
    filter: &Filter,
    label: &str,
    help: &str,
    level: Level,
    value: &mut T,
    default: T,
    options: &[(T, &str)],
) -> bool {
    row(ui, filter, label, help, level, None, |ui| {
        let was = *value != default;
        let mut changed = enum_combo(ui, value, options);
        if reset(ui, was) {
            *value = default;
            changed = true;
        }
        changed
    })
}

fn color_edit(ui: &mut Ui, value: &mut String, fallback: &str) -> bool {
    let color = theme::parse_hex(value)
        .or_else(|| theme::parse_hex(fallback))
        .unwrap_or(Color32::WHITE);
    // No alpha channel: the stored colour is plain #RRGGBB, and opacity has
    // its own rows.
    let mut srgb = [color.r(), color.g(), color.b()];
    if ui.color_edit_button_srgb(&mut srgb).changed() {
        *value = format!("#{:02X}{:02X}{:02X}", srgb[0], srgb[1], srgb[2]);
        true
    } else {
        false
    }
}

fn position_preset(ui: &mut Ui, position: &mut i32) -> bool {
    let before = *position;
    let mut choice = match before {
        0..=10 => Some(0),
        45..=55 => Some(50),
        90..=100 => Some(100),
        _ => None,
    };
    let initial = choice;
    let selected = match choice {
        Some(0) => "Top",
        Some(50) => "Middle",
        Some(100) => "Bottom",
        _ => "Custom",
    };
    egui::ComboBox::from_id_salt(ui.next_auto_id())
        .selected_text(selected)
        .width(ui.available_width().min(200.0))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut choice, Some(0), "Top");
            ui.selectable_value(&mut choice, Some(50), "Middle");
            ui.selectable_value(&mut choice, Some(100), "Bottom");
        });
    if choice != initial {
        if let Some(value) = choice {
            *position = value;
        }
    }
    *position != before
}

fn subtitle_track_label(state: &PlaybackState) -> String {
    if state.path.is_none() {
        return "No file".to_string();
    }
    let Some(id) = state.subtitle_id else {
        return "Off".to_string();
    };
    state
        .subtitle_tracks
        .iter()
        .find(|track| track.id == id)
        .map(|track| track.label())
        .unwrap_or_else(|| format!("Track {id}"))
}

fn search_field(ui: &mut Ui, query: &mut String, width: f32, focus: bool) -> egui::Response {
    let mut edit = None;
    let frame = egui::Frame::new()
        .fill(theme::sunken())
        .stroke(Stroke::new(1.0, theme::hairline()))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            // `width` is the outer width; the frame adds 8pt a side.
            ui.set_width((width - 16.0).max(80.0));
            ui.horizontal(|ui| {
                let (icon, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                controls::draw_search(ui.painter(), icon.center(), theme::tertiary());
                let clear = !query.is_empty();
                let text_width = (ui.available_width() - if clear { 22.0 } else { 0.0 }).max(40.0);
                let response = ui.add(
                    egui::TextEdit::singleline(query)
                        .hint_text("Search settings…")
                        .frame(egui::Frame::NONE)
                        .desired_width(text_width),
                );
                if focus {
                    response.request_focus();
                }
                if clear {
                    let (rect, clear_response) =
                        ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                    clear_response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, true, "Clear search")
                    });
                    if clear_response.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    controls::draw_close(ui.painter(), rect.center(), theme::tertiary());
                    controls::focus_ring(ui, &clear_response, 5.0, 1.0);
                    if clear_response.clicked() {
                        query.clear();
                        response.request_focus();
                    }
                }
                edit = Some(response);
            });
        });
    let response = edit.expect("search field");
    if response.has_focus() {
        ui.painter().rect_stroke(
            frame.response.rect,
            8.0,
            Stroke::new(1.0, theme::hairline_strong()),
            StrokeKind::Inside,
        );
    }
    response
}

fn saved_indicator(ui: &mut Ui, changed_at: Option<Instant>) {
    let Some(at) = changed_at else {
        return;
    };
    let elapsed = at.elapsed().as_secs_f32();
    let alpha = if super::reduced_motion(ui.ctx()) {
        if elapsed < 1.0 {
            1.0
        } else {
            0.0
        }
    } else if elapsed < 0.15 {
        elapsed / 0.15
    } else if elapsed < 1.0 {
        1.0
    } else {
        (1.0 - (elapsed - 1.0) / 0.25).max(0.0)
    };
    if alpha <= 0.0 {
        return;
    }
    if elapsed < 1.25 {
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
    ui.label(
        RichText::new("Saved")
            .font(theme::sans(11.0))
            .color(theme::tertiary().gamma_multiply(alpha)),
    );
}

fn content_fade(ctx: &egui::Context, changed_at: Option<Instant>) -> f32 {
    let Some(at) = changed_at else {
        return 1.0;
    };
    if super::reduced_motion(ctx) {
        return 1.0;
    }
    let t = (at.elapsed().as_secs_f32() / 0.12).min(1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    1.0 - (1.0 - t) * (1.0 - t)
}

fn empty_search(ui: &mut Ui, query: &str) -> bool {
    ui.add_space(24.0);
    ui.label(
        RichText::new(format!("No settings match “{}”.", query.trim()))
            .font(theme::sans(13.0))
            .color(theme::secondary()),
    );
    ui.add_space(2.0);
    ui.label(
        RichText::new("Try a shorter word, or search by what the setting does.")
            .font(theme::sans(11.5))
            .color(theme::tertiary()),
    );
    ui.add_space(8.0);
    ui.button("Clear search").clicked()
}

fn nav_item(ui: &mut Ui, label: &str, selected: bool) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    let selected_t = super::motion(ui.ctx(), response.id.with("selected"), selected, 0.14);
    let hover_t = super::motion(
        ui.ctx(),
        response.id.with("hover"),
        response.hovered(),
        0.10,
    );
    let background = theme::background()
        .lerp_to_gamma(theme::raised(), hover_t * (1.0 - selected_t))
        .lerp_to_gamma(theme::accent_soft(), selected_t);
    ui.painter().rect_filled(rect, 6.0, background);
    let bar_height = (rect.height() - 12.0) * selected_t;
    if bar_height > 0.5 {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left() + 2.0, rect.center().y - bar_height * 0.5),
                Vec2::new(2.0, bar_height),
            ),
            1.0,
            theme::accent().gamma_multiply(selected_t),
        );
    }
    let color = theme::secondary().lerp_to_gamma(theme::foreground(), selected_t.max(hover_t));
    ui.painter().text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        theme::sans(13.0),
        color,
    );
    controls::focus_ring(ui, &response, 6.0, 1.0);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

fn level_selector(ui: &mut Ui, level: &mut Level, enabled: bool) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(theme::sunken())
        .stroke(Stroke::new(1.0, theme::hairline()))
        .corner_radius(egui::CornerRadius::same(7))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().item_spacing.y = 2.0;
            // Stack vertically in a narrow nav column instead of running
            // past the divider.
            let stacked = ui.available_width() < 175.0;
            let mut draw_option = |ui: &mut Ui, option: Level| {
                let selected = *level == option;
                let width = if stacked {
                    ui.available_width()
                } else {
                    let galley = ui.painter().layout_no_wrap(
                        option.label().to_string(),
                        theme::sans(10.5),
                        theme::foreground(),
                    );
                    galley.size().x + 14.0
                };
                let sense = if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 22.0), sense);
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::RadioButton,
                        enabled,
                        selected,
                        option.label(),
                    )
                });
                let selected_t =
                    super::motion(ui.ctx(), response.id.with("selected"), selected, 0.12);
                let hover_t = super::motion(
                    ui.ctx(),
                    response.id.with("hover"),
                    enabled && response.hovered(),
                    0.10,
                );
                let fill = if enabled {
                    theme::sunken()
                        .lerp_to_gamma(theme::raised(), hover_t * (1.0 - selected_t))
                        .lerp_to_gamma(theme::accent_soft(), selected_t)
                } else {
                    theme::sunken()
                };
                ui.painter().rect_filled(rect, 5.0, fill);
                let color = if enabled {
                    theme::secondary().lerp_to_gamma(theme::accent(), selected_t)
                } else {
                    // Tertiary on the sunken track falls below 4.5:1 in the
                    // light palettes; secondary stays readable while searching.
                    theme::secondary()
                };
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    option.label(),
                    theme::sans(10.5),
                    color,
                );
                if enabled {
                    controls::focus_ring(ui, &response, 5.0, 1.0);
                    if response.clicked() {
                        *level = option;
                        changed = true;
                    }
                }
            };
            if stacked {
                ui.vertical(|ui| {
                    for level_option in Level::ALL {
                        draw_option(ui, level_option);
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    for level_option in Level::ALL {
                        draw_option(ui, level_option);
                    }
                });
            }
        });
    changed
}

/// The player-layout picker: a wrapping grid of window-shaped cards, each
/// carrying a schematic of that layout's chrome, so the choice is visual
/// instead of a name in a combo box. Clicking applies immediately, exactly
/// like the combo it replaces.
fn layout_cards(
    ui: &mut Ui,
    filter: &Filter,
    settings: &mut Settings,
    defaults: &Settings,
) -> bool {
    let label = "Player layout";
    let help = "Pick a skin; it applies immediately.";
    let searching_match = filter.searching()
        && PlayerLayout::ALL.iter().any(|layout| {
            contains_case_insensitive(layout.label(), &filter.query)
                || contains_case_insensitive(layout.description(), &filter.query)
        });
    if !filter.matches(label, help, Level::Standard) && !searching_match {
        return false;
    }
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(theme::sans(13.0))
                .color(theme::foreground()),
        );
        if filter.searching() {
            pill(
                ui,
                Level::Standard.label(),
                theme::tertiary(),
                theme::raised(),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let was = settings.interface.layout != defaults.interface.layout;
            if reset(ui, was) {
                settings.interface.layout = defaults.interface.layout;
                changed = true;
            }
        });
    });
    ui.label(
        RichText::new(help)
            .font(theme::sans(11.5))
            .color(theme::secondary()),
    );
    ui.add_space(8.0);

    let gap = 10.0;
    let available = ui.available_width();
    let columns = ((available + gap) / 134.0).floor().clamp(2.0, 5.0) as usize;
    let card_width = ((available - gap * (columns - 1) as f32) / columns as f32).min(168.0);
    let window_height = (card_width - 16.0) * 9.0 / 16.0;
    let card_height = window_height + 38.0;
    for chunk in PlayerLayout::ALL.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &layout in chunk {
                if layout_card(
                    ui,
                    layout,
                    settings.interface.layout == layout,
                    Vec2::new(card_width, card_height),
                ) && settings.interface.layout != layout
                {
                    settings.interface.layout = layout;
                    changed = true;
                }
            }
        });
        ui.add_space(gap);
    }
    ui.label(
        RichText::new(format!(
            "{} — {}",
            settings.interface.layout.label(),
            settings.interface.layout.description()
        ))
        .font(theme::sans(11.5))
        .color(theme::secondary()),
    );
    ui.add_space(6.0);
    ui.separator();
    changed
}

/// One layout card: window mock with the layout's schematic, name below.
/// Returns true when clicked.
fn layout_card(ui: &mut Ui, layout: PlayerLayout, selected: bool, size: Vec2) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, layout.label())
    });
    let response = response.on_hover_text(layout.description());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    let fill = if selected {
        theme::mix(theme::surface(), theme::accent_soft(), 0.55)
    } else if response.hovered() {
        theme::raised()
    } else {
        theme::surface()
    };
    painter.rect_filled(rect, 10.0, fill);
    let (border_width, border) = if selected {
        (1.5, theme::accent())
    } else if response.hovered() {
        (1.0, theme::hairline_strong())
    } else {
        (1.0, theme::hairline())
    };
    painter.rect_stroke(
        rect.shrink(border_width / 2.0),
        10.0,
        Stroke::new(border_width, border),
        StrokeKind::Inside,
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            12.0,
            Stroke::new(2.0, theme::foreground()),
            StrokeKind::Outside,
        );
    }

    let window = egui::Rect::from_min_size(
        rect.min + Vec2::new(8.0, 8.0),
        Vec2::new(size.x - 16.0, (size.x - 16.0) * 9.0 / 16.0),
    );
    layout_schematic(painter, window, layout);

    if selected {
        let badge = egui::pos2(rect.right() - 11.0, rect.top() + 11.0);
        painter.circle_filled(badge, 7.5, theme::accent());
        let check = Stroke::new(1.6, theme::background());
        painter.line_segment(
            [badge + Vec2::new(-3.2, 0.2), badge + Vec2::new(-1.0, 2.6)],
            check,
        );
        painter.line_segment(
            [badge + Vec2::new(-1.0, 2.6), badge + Vec2::new(3.4, -2.4)],
            check,
        );
    }

    let font = if selected {
        theme::semibold(11.5)
    } else {
        theme::sans(11.5)
    };
    let label = controls::fit_text(
        painter,
        layout.label().to_string(),
        font.clone(),
        theme::foreground(),
        size.x - 10.0,
    );
    let galley = painter.layout_no_wrap(label, font, theme::foreground());
    painter.galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            window.bottom() + 7.0,
        ),
        galley,
        theme::foreground(),
    );
    response.clicked()
}

/// The theme picker: compact window cards like the layout cards, each
/// painted in that family's own palette for the current appearance.
/// Selecting a theme also adopts its signature accent (any custom accent
/// override is cleared; the accent row below can override again).
fn theme_cards(ui: &mut Ui, filter: &Filter, settings: &mut Settings, defaults: &Settings) -> bool {
    let label = "Theme";
    let help = "Colour palette and accent for the interface. Playback is unchanged.";
    let searching_match = filter.searching()
        && Theme::ALL
            .iter()
            .any(|theme| contains_case_insensitive(theme.label(), &filter.query));
    if !filter.matches(label, help, Level::Standard) && !searching_match {
        return false;
    }
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(theme::sans(13.0))
                .color(theme::foreground()),
        );
        if filter.searching() {
            pill(
                ui,
                Level::Standard.label(),
                theme::tertiary(),
                theme::raised(),
            );
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let was = settings.interface.theme != defaults.interface.theme
                || settings.interface.custom_accent.is_some();
            if reset(ui, was) {
                settings.interface.theme = defaults.interface.theme;
                settings.interface.custom_accent = None;
                changed = true;
            }
        });
    });
    ui.label(
        RichText::new(help)
            .font(theme::sans(11.5))
            .color(theme::secondary()),
    );
    ui.add_space(8.0);

    let gap = 8.0;
    let available = ui.available_width();
    let columns = ((available + gap) / 104.0).floor().clamp(2.0, 5.0) as usize;
    let card_width = ((available - gap * (columns - 1) as f32) / columns as f32).min(132.0);
    let window_height = (card_width - 12.0) * 9.0 / 16.0;
    let card_height = window_height + 30.0;
    for chunk in Theme::ALL.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for &family in chunk {
                if theme_card(
                    ui,
                    family,
                    settings.interface.appearance,
                    settings.interface.theme == family,
                    Vec2::new(card_width, card_height),
                ) && settings.interface.theme != family
                {
                    settings.interface.theme = family;
                    // The accent travels with the theme.
                    settings.interface.custom_accent = None;
                    changed = true;
                }
            }
        });
        ui.add_space(gap);
    }
    ui.add_space(2.0);
    ui.separator();
    changed
}

/// One compact theme card: a mini window in the family's palette —
/// background, panel, text lines and its accent — with the name below.
fn theme_card(
    ui: &mut Ui,
    family: Theme,
    appearance: Appearance,
    selected: bool,
    size: Vec2,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, family.label())
    });
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let palette = theme::palette_for(family, appearance);
    let painter = ui.painter();
    let fill = if selected {
        theme::mix(theme::surface(), theme::accent_soft(), 0.55)
    } else if response.hovered() {
        theme::raised()
    } else {
        theme::surface()
    };
    painter.rect_filled(rect, 9.0, fill);
    let (border_width, border) = if selected {
        (1.5, theme::accent())
    } else if response.hovered() {
        (1.0, theme::hairline_strong())
    } else {
        (1.0, theme::hairline())
    };
    painter.rect_stroke(
        rect.shrink(border_width / 2.0),
        9.0,
        Stroke::new(border_width, border),
        StrokeKind::Inside,
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            11.0,
            Stroke::new(2.0, theme::foreground()),
            StrokeKind::Outside,
        );
    }

    let window = egui::Rect::from_min_size(
        rect.min + Vec2::new(6.0, 6.0),
        Vec2::new(size.x - 12.0, (size.x - 12.0) * 9.0 / 16.0),
    );
    painter.rect_filled(window, 5.0, palette.background);
    // Title bar with traffic dots in the palette's own colours.
    let bar = egui::Rect::from_min_size(window.min, Vec2::new(window.width(), 9.0));
    painter.rect_filled(bar, 5.0, palette.surface);
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(bar.left(), bar.bottom() - 4.0),
            Vec2::new(bar.width(), 4.0),
        ),
        0.0,
        palette.surface,
    );
    for (index, color) in [palette.danger, palette.accent, palette.secondary]
        .iter()
        .enumerate()
    {
        painter.circle_filled(
            egui::pos2(bar.left() + 7.0 + index as f32 * 7.0, bar.center().y),
            2.0,
            *color,
        );
    }
    // Text lines and a panel.
    let text_x = window.left() + 7.0;
    let line = |y: f32, width: f32, color: Color32| {
        painter.rect_filled(
            egui::Rect::from_min_size(egui::pos2(text_x, y), Vec2::new(width, 3.0)),
            1.5,
            color,
        );
    };
    line(
        bar.bottom() + 6.0,
        window.width() * 0.52,
        palette.foreground,
    );
    line(
        bar.bottom() + 12.0,
        window.width() * 0.38,
        palette.secondary,
    );
    line(bar.bottom() + 18.0, window.width() * 0.44, palette.tertiary);
    // Accent seek bar + button along the bottom, like the player chrome.
    let seek_y = window.bottom() - 12.0;
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(text_x, seek_y),
            Vec2::new(window.width() - 14.0, 3.0),
        ),
        1.5,
        palette.hairline_strong,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(text_x, seek_y),
            Vec2::new((window.width() - 14.0) * 0.45, 3.0),
        ),
        1.5,
        palette.accent,
    );
    painter.circle_filled(
        egui::pos2(text_x + 4.0, window.bottom() - 5.5),
        3.0,
        palette.accent,
    );
    painter.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(text_x + 12.0, window.bottom() - 7.0),
            Vec2::new(16.0, 3.0),
        ),
        1.5,
        palette.secondary,
    );
    painter.rect_stroke(
        window.shrink(0.5),
        5.0,
        Stroke::new(1.0, palette.hairline),
        StrokeKind::Inside,
    );

    if selected {
        let badge = egui::pos2(rect.right() - 10.0, rect.top() + 10.0);
        painter.circle_filled(badge, 7.0, theme::accent());
        let check = Stroke::new(1.6, theme::background());
        painter.line_segment(
            [badge + Vec2::new(-3.0, 0.2), badge + Vec2::new(-0.9, 2.4)],
            check,
        );
        painter.line_segment(
            [badge + Vec2::new(-0.9, 2.4), badge + Vec2::new(3.2, -2.2)],
            check,
        );
    }

    let font = if selected {
        theme::semibold(11.0)
    } else {
        theme::sans(11.0)
    };
    let label = controls::fit_text(
        painter,
        family.label().to_string(),
        font.clone(),
        theme::foreground(),
        size.x - 10.0,
    );
    let galley = painter.layout_no_wrap(label, font, theme::foreground());
    painter.galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            window.bottom() + 5.0,
        ),
        galley,
        theme::foreground(),
    );
    response.clicked()
}

fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}

/// Schematic of one layout inside a small window mock. Pure painter
/// primitives in theme colours, so it follows dark/light and the accent.
fn layout_schematic(painter: &egui::Painter, w: egui::Rect, layout: PlayerLayout) {
    use egui::{pos2, Rect};
    let accent = theme::accent();
    let fg = theme::foreground();
    let secondary = theme::secondary();
    let panel = theme::raised();
    let track = theme::hairline_strong();

    // The picture inside the window.
    let picture = if layout == PlayerLayout::Omarchy {
        // Tokyo Night backdrop, sharp corners handled in the schematic.
        if theme::is_light() {
            Color32::from_rgb(225, 226, 231)
        } else {
            Color32::from_rgb(26, 27, 38)
        }
    } else {
        theme::sunken()
    };
    let window_radius = if layout == PlayerLayout::Omarchy {
        0.0
    } else {
        6.0
    };
    painter.rect_filled(w, window_radius, picture);
    if layout == PlayerLayout::Ambient {
        // Halo bleeding out of the window edges.
        for (expand, a) in [(5.0, 26u8), (3.0, 44), (1.5, 72)] {
            painter.rect_stroke(
                w.expand(expand),
                8.0,
                Stroke::new(2.5, alpha(accent, a)),
                StrokeKind::Outside,
            );
        }
    }
    painter.rect_stroke(
        w.shrink(0.5),
        window_radius,
        Stroke::new(1.0, theme::hairline()),
        StrokeKind::Inside,
    );
    // A faint play glyph marks "this is the picture" where chrome leaves
    // the centre free.
    let centre_free = matches!(
        layout,
        PlayerLayout::Classic
            | PlayerLayout::Island
            | PlayerLayout::Rail
            | PlayerLayout::TopDeck
            | PlayerLayout::Chapters
            | PlayerLayout::MiniCard
            | PlayerLayout::Glass
            | PlayerLayout::Macos
            | PlayerLayout::Fluent
            | PlayerLayout::Vertical
            | PlayerLayout::Ambient
    );
    if centre_free {
        controls::draw_play(
            painter,
            w.center() + Vec2::new(0.0, -3.0),
            11.0,
            alpha(secondary, 110),
        );
    }
    // Window dots, except where the layout's own chrome owns the corner.
    if !matches!(
        layout,
        PlayerLayout::Macos
            | PlayerLayout::Fluent
            | PlayerLayout::Omarchy
            | PlayerLayout::Tv
            | PlayerLayout::Cinema
    ) {
        for i in 0..3 {
            painter.circle_filled(
                pos2(w.left() + 7.0 + i as f32 * 6.0, w.top() + 6.0),
                1.8,
                alpha(secondary, 150),
            );
        }
    }

    let seek = |painter: &egui::Painter, rect: Rect, frac: f32, color: Color32| {
        painter.rect_filled(rect, rect.height() / 2.0, track);
        let done = Rect::from_min_max(
            rect.min,
            pos2(rect.left() + rect.width() * frac, rect.bottom()),
        );
        painter.rect_filled(done, rect.height() / 2.0, color);
        painter.circle_filled(
            pos2(done.right(), rect.center().y),
            rect.height() * 0.95,
            fg,
        );
    };
    let dots = |painter: &egui::Painter, center: egui::Pos2, n: usize, color: Color32| {
        let start = center.x - (n as f32 - 1.0) * 5.0;
        for i in 0..n {
            painter.circle_filled(pos2(start + i as f32 * 10.0, center.y), 2.2, color);
        }
    };
    let bottom = w.bottom();
    match layout {
        PlayerLayout::Classic => {
            let band = Rect::from_min_max(pos2(w.left(), bottom - 15.0), w.right_bottom());
            painter.rect_filled(
                band,
                egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 6,
                    se: 6,
                },
                alpha(panel, 235),
            );
            seek(
                painter,
                Rect::from_min_size(
                    pos2(w.left() + 6.0, bottom - 13.0),
                    Vec2::new(w.width() - 12.0, 2.4),
                ),
                0.42,
                accent,
            );
            controls::draw_play(painter, pos2(w.left() + 10.0, bottom - 5.5), 6.0, fg);
            dots(
                painter,
                pos2(w.center().x + 6.0, bottom - 5.5),
                3,
                secondary,
            );
        }
        PlayerLayout::Island | PlayerLayout::Ambient => {
            let pill = Rect::from_center_size(
                pos2(w.center().x, bottom - 9.0),
                Vec2::new(w.width() * 0.64, 13.0),
            );
            theme::soft_shadow(painter, pill, 6.5, 0.5);
            painter.rect_filled(pill, 6.5, panel);
            seek(
                painter,
                Rect::from_min_size(
                    pos2(pill.left() + 6.0, pill.top() + 3.0),
                    Vec2::new(pill.width() - 12.0, 2.2),
                ),
                0.42,
                accent,
            );
            dots(
                painter,
                pos2(pill.center().x, pill.bottom() - 3.6),
                3,
                secondary,
            );
        }
        PlayerLayout::Cinema => {
            let bar = if theme::is_light() {
                Color32::from_rgb(30, 30, 34)
            } else {
                Color32::BLACK
            };
            painter.rect_filled(
                Rect::from_min_max(w.left_top(), pos2(w.right(), w.top() + 7.0)),
                egui::CornerRadius {
                    nw: 6,
                    ne: 6,
                    sw: 0,
                    se: 0,
                },
                bar,
            );
            painter.rect_filled(
                Rect::from_min_max(pos2(w.left(), bottom - 7.0), w.right_bottom()),
                egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 6,
                    se: 6,
                },
                bar,
            );
            seek(
                painter,
                Rect::from_min_size(
                    pos2(w.left() + 6.0, bottom - 4.6),
                    Vec2::new(w.width() - 30.0, 1.8),
                ),
                0.42,
                accent,
            );
            painter.text(
                pos2(w.right() - 5.0, bottom - 3.6),
                egui::Align2::RIGHT_CENTER,
                "1:24",
                theme::mono(6.0),
                secondary,
            );
        }
        PlayerLayout::Rail | PlayerLayout::Vertical => {
            let rail = Rect::from_min_max(pos2(w.right() - 17.0, w.top()), w.right_bottom());
            painter.rect_filled(
                rail,
                egui::CornerRadius {
                    nw: 0,
                    ne: 6,
                    sw: 0,
                    se: 6,
                },
                alpha(panel, 235),
            );
            if layout == PlayerLayout::Rail {
                for i in 0..4 {
                    painter.circle_filled(
                        pos2(rail.center().x, w.top() + 11.0 + i as f32 * 10.0),
                        2.4,
                        if i == 0 { accent } else { secondary },
                    );
                }
                let band =
                    Rect::from_min_max(pos2(w.left(), bottom - 12.0), pos2(rail.left(), bottom));
                painter.rect_filled(
                    band,
                    egui::CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 6,
                        se: 0,
                    },
                    alpha(panel, 235),
                );
                seek(
                    painter,
                    Rect::from_min_size(
                        pos2(w.left() + 6.0, bottom - 8.5),
                        Vec2::new(band.width() - 12.0, 2.4),
                    ),
                    0.42,
                    accent,
                );
            } else {
                // Vertical seek inside the rail, clock on top, play below.
                let line = Rect::from_min_size(
                    pos2(rail.center().x - 1.2, w.top() + 14.0),
                    Vec2::new(2.4, w.height() - 32.0),
                );
                painter.rect_filled(line, 1.2, track);
                let done = Rect::from_min_max(
                    pos2(line.left(), line.bottom() - line.height() * 0.42),
                    line.right_bottom(),
                );
                painter.rect_filled(done, 1.2, accent);
                painter.circle_filled(pos2(rail.center().x, done.top()), 3.0, fg);
                painter.circle_filled(pos2(rail.center().x, w.top() + 7.0), 2.4, secondary);
                controls::draw_play(painter, pos2(rail.center().x, bottom - 7.0), 7.0, fg);
            }
        }
        PlayerLayout::TopDeck => {
            let band = Rect::from_min_max(w.left_top(), pos2(w.right(), w.top() + 15.0));
            painter.rect_filled(
                band,
                egui::CornerRadius {
                    nw: 6,
                    ne: 6,
                    sw: 0,
                    se: 0,
                },
                alpha(panel, 235),
            );
            controls::draw_play(painter, pos2(w.left() + 10.0, w.top() + 6.0), 6.0, fg);
            dots(
                painter,
                pos2(w.center().x + 8.0, w.top() + 6.0),
                3,
                secondary,
            );
            seek(
                painter,
                Rect::from_min_size(
                    pos2(w.left() + 6.0, w.top() + 11.5),
                    Vec2::new(w.width() - 12.0, 2.4),
                ),
                0.42,
                accent,
            );
        }
        PlayerLayout::CenterCluster => {
            let c = w.center() + Vec2::new(0.0, -4.0);
            painter.circle_filled(c, 13.0, theme::accent_soft());
            painter.circle_stroke(c, 13.0, Stroke::new(1.2, accent));
            controls::draw_play(painter, c, 11.0, accent);
            for side in [-1.0, 1.0] {
                let p = c + Vec2::new(side * 24.0, 0.0);
                painter.circle_filled(p, 7.5, alpha(panel, 235));
                painter.circle_filled(p, 2.2, secondary);
            }
            seek(
                painter,
                Rect::from_min_size(
                    pos2(w.left() + 8.0, bottom - 7.0),
                    Vec2::new(w.width() - 16.0, 2.4),
                ),
                0.42,
                accent,
            );
        }
        PlayerLayout::Chapters => {
            let band = Rect::from_min_max(pos2(w.left(), bottom - 15.0), w.right_bottom());
            painter.rect_filled(
                band,
                egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 6,
                    se: 6,
                },
                alpha(panel, 235),
            );
            let total = w.width() - 12.0;
            let seg = (total - 9.0) / 4.0;
            for i in 0..4 {
                let x = w.left() + 6.0 + i as f32 * (seg + 3.0);
                let rect = Rect::from_min_size(pos2(x, bottom - 11.0), Vec2::new(seg, 3.2));
                painter.rect_filled(rect, 1.6, track);
                if i == 0 {
                    painter.rect_filled(rect, 1.6, accent);
                } else if i == 1 {
                    let done =
                        Rect::from_min_max(rect.min, pos2(rect.left() + seg * 0.45, rect.bottom()));
                    painter.rect_filled(done, 1.6, accent);
                    painter.circle_filled(pos2(done.right(), rect.center().y), 3.0, fg);
                }
                painter.rect_filled(
                    Rect::from_min_size(pos2(x, bottom - 5.5), Vec2::new(seg * 0.55, 2.0)),
                    1.0,
                    alpha(secondary, 140),
                );
            }
        }
        PlayerLayout::MiniCard => {
            let card =
                Rect::from_min_size(pos2(w.right() - 50.0, bottom - 27.0), Vec2::new(44.0, 21.0));
            theme::soft_shadow(painter, card, 6.0, 0.5);
            painter.rect_filled(card, 6.0, panel);
            seek(
                painter,
                Rect::from_min_size(
                    pos2(card.left() + 5.0, card.top() + 4.5),
                    Vec2::new(card.width() - 10.0, 2.2),
                ),
                0.42,
                accent,
            );
            controls::draw_play(
                painter,
                pos2(card.left() + 9.0, card.bottom() - 6.0),
                6.5,
                fg,
            );
            dots(
                painter,
                pos2(card.center().x + 8.0, card.bottom() - 6.0),
                2,
                secondary,
            );
        }
        PlayerLayout::Glass => {
            let band = Rect::from_min_max(pos2(w.left(), bottom - 16.0), w.right_bottom());
            theme::fade_strip(
                painter,
                Rect::from_min_max(
                    pos2(w.left(), band.top() - 8.0),
                    pos2(w.right(), band.top()),
                ),
                true,
                &[(0.0, Color32::TRANSPARENT), (1.0, theme::panel_alpha(150))],
            );
            painter.rect_filled(
                band,
                egui::CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 6,
                    se: 6,
                },
                theme::panel_alpha(150),
            );
            seek(
                painter,
                Rect::from_min_size(
                    pos2(w.left() + 6.0, bottom - 13.0),
                    Vec2::new(w.width() - 12.0, 2.4),
                ),
                0.42,
                accent,
            );
            dots(painter, pos2(w.center().x, bottom - 5.5), 3, fg);
        }
        PlayerLayout::Macos => {
            let toolbar = Rect::from_min_max(w.left_top(), pos2(w.right(), w.top() + 12.0));
            painter.rect_filled(
                toolbar,
                egui::CornerRadius {
                    nw: 6,
                    ne: 6,
                    sw: 0,
                    se: 0,
                },
                alpha(panel, 235),
            );
            for (i, color) in [
                Color32::from_rgb(255, 95, 87),
                Color32::from_rgb(254, 188, 46),
                Color32::from_rgb(40, 200, 64),
            ]
            .iter()
            .enumerate()
            {
                painter.circle_filled(
                    pos2(w.left() + 8.0 + i as f32 * 8.0, w.top() + 6.0),
                    2.8,
                    *color,
                );
            }
            painter.rect_filled(
                Rect::from_center_size(pos2(w.center().x, w.top() + 6.0), Vec2::new(30.0, 3.0)),
                1.5,
                alpha(secondary, 130),
            );
            let pill = Rect::from_center_size(
                pos2(w.center().x, bottom - 9.0),
                Vec2::new(w.width() * 0.56, 13.0),
            );
            theme::soft_shadow(painter, pill, 6.5, 0.5);
            painter.rect_filled(pill, 6.5, panel);
            seek(
                painter,
                Rect::from_min_size(
                    pos2(pill.left() + 6.0, pill.top() + 3.0),
                    Vec2::new(pill.width() - 12.0, 2.2),
                ),
                0.42,
                accent,
            );
            dots(
                painter,
                pos2(pill.center().x, pill.bottom() - 3.6),
                3,
                secondary,
            );
        }
        PlayerLayout::Fluent => {
            for i in 0..3 {
                let x = w.right() - 9.0 - i as f32 * 9.0;
                painter.rect_stroke(
                    Rect::from_center_size(pos2(x, w.top() + 6.0), Vec2::new(5.0, 5.0)),
                    1.0,
                    Stroke::new(1.0, alpha(secondary, 170)),
                    StrokeKind::Inside,
                );
            }
            let bar = Rect::from_center_size(
                pos2(w.center().x, bottom - 10.0),
                Vec2::new(w.width() * 0.78, 15.0),
            );
            theme::soft_shadow(painter, bar, 5.0, 0.5);
            painter.rect_filled(bar, 5.0, alpha(panel, 240));
            seek(
                painter,
                Rect::from_min_size(
                    pos2(bar.left() + 6.0, bar.top() + 3.5),
                    Vec2::new(bar.width() - 12.0, 2.2),
                ),
                0.42,
                accent,
            );
            dots(
                painter,
                pos2(bar.center().x, bar.bottom() - 4.0),
                3,
                secondary,
            );
        }
        PlayerLayout::Tv => {
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(w.left() + 8.0, w.top() + 8.0),
                    Vec2::new(w.width() * 0.52, 5.0),
                ),
                2.5,
                fg,
            );
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(w.left() + 8.0, w.top() + 16.0),
                    Vec2::new(w.width() * 0.34, 3.0),
                ),
                1.5,
                alpha(secondary, 150),
            );
            seek(
                painter,
                Rect::from_min_size(
                    pos2(w.left() + 8.0, bottom - 22.0),
                    Vec2::new(w.width() - 16.0, 2.6),
                ),
                0.42,
                accent,
            );
            for (i, r) in [8.5, 6.5, 6.5].iter().enumerate() {
                let p = pos2(w.left() + 17.0 + i as f32 * 21.0, bottom - 10.0);
                painter.circle_filled(p, *r, if i == 0 { accent } else { alpha(panel, 240) });
                if i == 0 {
                    controls::draw_play(painter, p, 8.0, theme::background());
                } else {
                    painter.circle_filled(p, 2.0, secondary);
                }
            }
        }
        PlayerLayout::Omarchy => {
            // Flat waybar, flat bottom band, solid accent border. No
            // numbers, no gradient: the quiet distro look.
            let (bg, fg, dim, blue, border) = if theme::is_light() {
                (
                    Color32::from_rgb(225, 226, 231),
                    Color32::from_rgb(52, 59, 88),
                    Color32::from_rgb(104, 112, 148),
                    Color32::from_rgb(46, 125, 233),
                    Color32::from_rgb(168, 174, 203),
                )
            } else {
                (
                    Color32::from_rgb(26, 27, 38),
                    Color32::from_rgb(169, 177, 214),
                    Color32::from_rgb(86, 95, 137),
                    Color32::from_rgb(122, 162, 247),
                    Color32::from_rgb(65, 72, 104),
                )
            };
            // Waybar: title left, clock centre, module squares right.
            painter.rect_filled(
                Rect::from_min_max(w.left_top(), pos2(w.right(), w.top() + 8.0)),
                0.0,
                bg,
            );
            painter.line_segment(
                [
                    pos2(w.left(), w.top() + 8.0),
                    pos2(w.right(), w.top() + 8.0),
                ],
                Stroke::new(0.8, border),
            );
            painter.rect_filled(
                Rect::from_min_size(
                    pos2(w.left() + 5.0, w.top() + 3.0),
                    Vec2::new(w.width() * 0.26, 2.2),
                ),
                0.0,
                alpha(fg, 170),
            );
            painter.rect_filled(
                Rect::from_center_size(pos2(w.center().x, w.top() + 4.0), Vec2::new(16.0, 2.2)),
                0.0,
                alpha(fg, 140),
            );
            for i in 0..3 {
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(w.right() - 8.0 - i as f32 * 8.0, w.top() + 2.5),
                        Vec2::splat(3.0),
                    ),
                    0.0,
                    alpha(fg, 170),
                );
            }
            // Bottom band: square seek, glyph transport, module squares.
            let band = Rect::from_min_max(pos2(w.left(), bottom - 14.0), w.right_bottom());
            painter.rect_filled(band, 0.0, bg);
            painter.line_segment(
                [pos2(w.left(), band.top()), pos2(w.right(), band.top())],
                Stroke::new(0.8, border),
            );
            let rect = Rect::from_min_size(
                pos2(w.left() + 5.0, bottom - 11.0),
                Vec2::new(w.width() - 10.0, 1.8),
            );
            painter.rect_filled(rect, 0.0, alpha(dim, 170));
            painter.rect_filled(
                Rect::from_min_max(
                    rect.min,
                    pos2(rect.left() + rect.width() * 0.42, rect.bottom()),
                ),
                0.0,
                blue,
            );
            painter.rect_filled(
                Rect::from_center_size(
                    pos2(rect.left() + rect.width() * 0.42, rect.center().y),
                    Vec2::splat(3.4),
                ),
                0.0,
                fg,
            );
            controls::draw_play(painter, pos2(w.left() + 10.0, bottom - 4.5), 5.5, fg);
            for i in 0..2 {
                painter.rect_filled(
                    Rect::from_min_size(
                        pos2(w.right() - 9.0 - i as f32 * 9.0, bottom - 6.5),
                        Vec2::splat(3.6),
                    ),
                    0.0,
                    alpha(fg, 170),
                );
            }
            // Hyprland focused-window border: solid accent.
            painter.rect_stroke(
                w.shrink(0.8),
                0.0,
                Stroke::new(1.6, blue),
                StrokeKind::Inside,
            );
        }
    }
}

fn row(
    ui: &mut Ui,
    filter: &Filter,
    label: &str,
    help: &str,
    level: Level,
    badge: Option<&str>,
    add: impl FnOnce(&mut Ui) -> bool,
) -> bool {
    if !filter.matches(label, help, level) {
        return false;
    }
    let mut changed = false;
    ui.horizontal(|ui| {
        let available = ui.available_width();
        let gap = ui.spacing().item_spacing.x;
        let (label_width, control_width) = row_widths(available, gap);
        ui.allocate_ui_with_layout(
            Vec2::new(label_width, 48.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(label_width);
                ui.horizontal(|ui| {
                    ui.set_max_width(label_width);
                    ui.label(
                        RichText::new(label)
                            .font(theme::sans(13.0))
                            .color(theme::foreground()),
                    );
                    if let Some(badge) = badge {
                        pill(ui, badge, theme::accent(), theme::accent_soft());
                    }
                    if filter.searching() {
                        pill(ui, level.label(), theme::tertiary(), theme::raised());
                    }
                });
                ui.label(
                    RichText::new(help)
                        .font(theme::sans(11.5))
                        .color(theme::secondary()),
                );
            },
        );
        ui.allocate_ui_with_layout(
            Vec2::new(control_width, 48.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.set_width(control_width);
                changed = add(ui);
            },
        );
    });
    ui.add_space(6.0);
    ui.separator();
    changed
}

/// Label/control split for a settings row; the pair plus the gap must
/// fit `available` even in the narrowest content column.
fn row_widths(available: f32, gap: f32) -> (f32, f32) {
    let control = if available >= 430.0 {
        280.0
    } else {
        (available * 0.42).clamp(110.0, 240.0)
    }
    .min((available - gap - 80.0).max(60.0));
    let label = (available - control - gap).max(40.0);
    (label, control)
}

fn pill(ui: &mut Ui, text: &str, color: Color32, fill: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), theme::sans(10.5), color);
    let size = Vec2::new(galley.size().x + 10.0, 16.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 4.0, fill);
    ui.painter().galley(
        egui::pos2(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
}

fn toggle(ui: &mut Ui, value: &mut bool, label: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(36.0, 20.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *value, label));
    if response.clicked() {
        *value = !*value;
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let on = *value;
    let t = super::motion(ui.ctx(), response.id.with("on"), on, 0.12);
    ui.painter().rect_filled(
        rect,
        10.0,
        theme::hairline_strong().lerp_to_gamma(theme::accent(), t),
    );
    let x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), t);
    ui.painter().circle_filled(
        egui::pos2(x, rect.center().y),
        7.0,
        theme::foreground().lerp_to_gamma(theme::background(), t),
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            12.0,
            Stroke::new(2.0, theme::foreground()),
            StrokeKind::Outside,
        );
    }
    response.clicked()
}

fn update_status_text(update: &UpdateState) -> String {
    match &update.status {
        UpdateStatus::Idle => format!(
            "Cerium {}. Updates have not been checked yet.",
            env!("CARGO_PKG_VERSION")
        ),
        UpdateStatus::Checking => "Checking for updates…".to_string(),
        UpdateStatus::UpToDate => {
            format!("Cerium {} is up to date.", env!("CARGO_PKG_VERSION"))
        }
        UpdateStatus::Available { version } => format!("Cerium {version} is available."),
        UpdateStatus::Downloading {
            version,
            received,
            total,
        } => match total {
            Some(total) if *total > 0 => format!(
                "Downloading Cerium {version}… {}%",
                (received.saturating_mul(100) / total).min(100)
            ),
            _ => format!(
                "Downloading Cerium {version}… {:.1} MB",
                *received as f64 / (1024.0 * 1024.0)
            ),
        },
        UpdateStatus::Failed(message) => format!("Update failed: {message}"),
    }
}

fn reset(ui: &mut Ui, changed: bool) -> bool {
    if !changed {
        return false;
    }
    ui.add(
        egui::Button::new(
            RichText::new("Reset")
                .font(theme::sans(10.5))
                .color(theme::tertiary()),
        )
        .frame(false),
    )
    .on_hover_text("Reset to default")
    .clicked()
}

fn number<T: egui::emath::Numeric>(
    ui: &mut Ui,
    value: &mut T,
    range: std::ops::RangeInclusive<T>,
    suffix: &str,
) -> bool {
    ui.add(
        egui::DragValue::new(value)
            .range(range)
            .speed(1.0)
            .suffix(suffix),
    )
    .changed()
}

fn text(ui: &mut Ui, value: &mut String) -> bool {
    ui.add(
        egui::TextEdit::singleline(value)
            .desired_width(ui.available_width().min(240.0))
            .hint_text("Any"),
    )
    .changed()
}

fn enum_combo<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let before = *value;
    let selected = options
        .iter()
        .find(|(option, _)| option == value)
        .map(|(_, label)| *label)
        .unwrap_or("—");
    egui::ComboBox::from_id_salt(ui.next_auto_id())
        .selected_text(selected)
        .width(ui.available_width().min(200.0))
        .show_ui(ui, |ui| {
            for (option, label) in options {
                ui.selectable_value(value, *option, *label);
            }
        });
    *value != before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_widths_fit_narrow_columns() {
        for available in [180.0, 240.0, 320.0, 430.0, 720.0] {
            let (label, control) = row_widths(available, 8.0);
            assert!(
                label + control + 8.0 <= available + 0.01,
                "{available}: {label} + {control}"
            );
            assert!(control >= 60.0 && label >= 40.0);
        }
        assert_eq!(row_widths(720.0, 8.0).1, 280.0);
    }

    #[test]
    fn windows_font_files_match_by_family_and_style() {
        let files = [
            "DejaVuSans.ttf",
            "DejaVuSans-Bold.ttf",
            "DejaVuSans-Oblique.ttf",
            "DejaVuSans-BoldOblique.ttf",
            "arial.ttf",
            "arialbd.ttf",
            "ArialNova.ttf",
        ];
        assert_eq!(
            match_font_file(&files, "DejaVu Sans", false, false),
            Some("DejaVuSans.ttf")
        );
        assert_eq!(
            match_font_file(&files, "DejaVu Sans", true, true),
            Some("DejaVuSans-BoldOblique.ttf")
        );
        assert_eq!(
            match_font_file(&files, "Arial", true, false),
            Some("arialbd.ttf")
        );
        assert_eq!(match_font_file(&files, "Missing", false, false), None);
    }

    #[test]
    fn escape_clears_the_query_before_closing() {
        let mut editor = SettingsEditor::default();
        editor.toggle();
        assert!(editor.is_open());
        assert!(!editor.clear_search());
        editor.search = "volume".to_string();
        assert!(editor.clear_search());
        assert!(editor.search.is_empty());
        assert!(editor.is_open());
    }

    #[test]
    fn levels_are_cumulative() {
        let standard = Filter {
            query: String::new(),
            level: Level::Standard,
        };
        assert!(standard.matches("Volume", "", Level::Standard));
        assert!(!standard.matches("Volume limit", "", Level::Expert));
        let advanced = Filter {
            query: String::new(),
            level: Level::Advanced,
        };
        assert!(advanced.matches("Volume limit", "", Level::Expert));
        assert!(advanced.matches("Hardware decoding", "", Level::Advanced));
    }

    #[test]
    fn subtitle_preview_stays_inside_its_frame() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(800.0, 112.0));
        let block = Vec2::new(300.0, 40.0);
        let mut subtitles = SubtitleSettings::default();
        let mut tops = Vec::new();
        for position in [0, 50, 100] {
            subtitles.position = position;
            let (origin, background) = preview_layout(rect, &subtitles, block);
            assert!(origin.y >= rect.top());
            assert!(origin.y + block.y <= rect.bottom());
            assert!(background.left() >= rect.left());
            assert!(background.right() <= rect.right());
            tops.push(origin.y);
        }
        assert!(tops[0] < tops[1] && tops[1] < tops[2]);
    }

    #[test]
    fn preview_honours_alignment_and_box_style() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(800.0, 112.0));
        let block = Vec2::new(200.0, 40.0);
        let mut subtitles = SubtitleSettings {
            position: 50,
            margin_x: 40,
            ..Default::default()
        };

        subtitles.align_x = SubtitleAlignX::Left;
        let (left, _) = preview_layout(rect, &subtitles, block);
        subtitles.align_x = SubtitleAlignX::Center;
        let (center, _) = preview_layout(rect, &subtitles, block);
        subtitles.align_x = SubtitleAlignX::Right;
        let (right, _) = preview_layout(rect, &subtitles, block);
        assert!(left.x < center.x && center.x < right.x);
        let scaled_margin = 40.0 * rect.width() / 1280.0;
        assert!(left.x >= rect.left() + scaled_margin);

        subtitles.border_style = SubtitleBorderStyle::OpaqueBox;
        let (_, opaque) = preview_layout(rect, &subtitles, block);
        assert!((opaque.size() - block).length() < 0.01);
        subtitles.border_style = SubtitleBorderStyle::BackgroundBox;
        subtitles.border_size = 8.0;
        let (_, padded) = preview_layout(rect, &subtitles, block);
        assert!(padded.width() > block.x);
    }

    #[test]
    fn update_status_text_reports_progress_and_failure() {
        let mut update = UpdateState::default();
        assert!(update_status_text(&update).contains("not been checked"));
        update.status = UpdateStatus::UpToDate;
        assert!(update_status_text(&update).contains("up to date"));
        update.status = UpdateStatus::Available {
            version: "0.4.0".to_string(),
        };
        assert!(update_status_text(&update).contains("0.4.0 is available"));
        update.status = UpdateStatus::Downloading {
            version: "0.4.0".to_string(),
            received: 50,
            total: Some(200),
        };
        assert!(update_status_text(&update).contains("25%"));
        update.status = UpdateStatus::Downloading {
            version: "0.4.0".to_string(),
            received: 2 * 1024 * 1024,
            total: None,
        };
        assert!(update_status_text(&update).contains("2.0 MB"));
        update.status = UpdateStatus::Failed("network".to_string());
        assert!(update_status_text(&update).contains("network"));
    }

    #[test]
    fn search_matching_is_case_insensitive_without_lowercasing() {
        assert!(contains_case_insensitive("Volume Limit", "limit"));
        assert!(contains_case_insensitive("Volume", ""));
        assert!(!contains_case_insensitive("Volume", "mute"));
        assert!(!contains_case_insensitive("Vol", "volume"));
    }

    #[test]
    fn fontconfig_pattern_escapes_metacharacters() {
        assert_eq!(escape_fontconfig_pattern("Noto Sans"), "Noto Sans");
        assert_eq!(
            escape_fontconfig_pattern("Foo:weight=bold,Bar\\Baz"),
            "Foo\\:weight\\=bold\\,Bar\\\\Baz"
        );
        assert_eq!(escape_fontconfig_pattern("A\nB"), "AB");
    }

    fn profile(name: &str) -> SubtitleProfile {
        SubtitleProfile {
            name: name.to_string(),
            style: SubtitleStyle::default(),
        }
    }

    #[test]
    fn duplicate_profile_names_fit_and_stay_unique() {
        let mut settings = Settings::default();
        let long = "x".repeat(PROFILE_NAME_MAX);
        settings.subtitle_profiles = vec![profile(&long)];
        let first = duplicate_profile_name(&settings, &long);
        assert!(first.chars().count() <= PROFILE_NAME_MAX);
        assert!(first.ends_with(" copy"));
        settings.subtitle_profiles.push(profile(&first));
        let second = duplicate_profile_name(&settings, &long);
        assert!(second.chars().count() <= PROFILE_NAME_MAX);
        assert_ne!(first, second);
    }

    #[test]
    fn saving_a_profile_rejects_collisions_and_the_limit() {
        let mut settings = Settings {
            subtitle_profiles: vec![profile("A"), profile("B")],
            ..Settings::default()
        };
        // Renaming A onto B must not overwrite B.
        assert!(!save_subtitle_profile(&mut settings, "b", Some(0)));
        assert_eq!(settings.subtitle_profiles[1].name, "B");
        // Renaming A to a free name works.
        assert!(save_subtitle_profile(&mut settings, "C", Some(0)));
        assert_eq!(settings.subtitle_profiles[0].name, "C");
        // At the limit a new name is refused, an existing one updates.
        while settings.subtitle_profiles.len() < PROFILE_LIMIT {
            let name = format!("P{}", settings.subtitle_profiles.len());
            settings.subtitle_profiles.push(profile(&name));
        }
        assert!(!save_subtitle_profile(&mut settings, "New", None));
        assert!(save_subtitle_profile(&mut settings, "C", None));
    }

    #[test]
    fn preview_block_stays_inside_with_extreme_margins() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(360.0, 112.0));
        let block = Vec2::new(200.0, 40.0);
        for align_x in [
            SubtitleAlignX::Left,
            SubtitleAlignX::Center,
            SubtitleAlignX::Right,
        ] {
            let subtitles = SubtitleSettings {
                align_x,
                margin_x: 500,
                ..Default::default()
            };
            let (origin, _) = preview_layout(rect, &subtitles, block);
            assert!(origin.x >= rect.left(), "{align_x:?} left");
            assert!(origin.x + block.x <= rect.right(), "{align_x:?} right");
        }
    }

    #[test]
    fn interface_pickers_have_a_label_and_description_for_every_option() {
        // The Interface rows render these directly: combo labels, and the
        // selected layout's description as the row help.
        let mut labels: Vec<&str> = PlayerLayout::ALL
            .iter()
            .map(|layout| layout.label())
            .collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), PlayerLayout::ALL.len());
        for layout in PlayerLayout::ALL {
            assert!(!layout.description().is_empty(), "{}", layout.label());
        }
        for appearance in Appearance::ALL {
            assert!(!appearance.label().is_empty());
        }
        let defaults = Settings::default();
        assert_eq!(defaults.interface.layout, PlayerLayout::Classic);
        assert_eq!(defaults.interface.appearance, Appearance::Dark);
        assert!(defaults.interface.macos_traffic_lights);
    }

    #[test]
    fn search_ignores_the_level_filter() {
        let filter = Filter {
            query: "hardware".to_string(),
            level: Level::Standard,
        };
        assert!(filter.matches("Hardware decoding", "", Level::Advanced));
        assert!(!filter.matches("Volume", "", Level::Standard));
    }
}
