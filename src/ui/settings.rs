//! The settings screen: typed rows over `Settings`, never a raw mpv option
//! editor.

use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Align, Color32, Layout, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::{controls, theme};
use crate::settings::schema::{PROFILE_LIMIT, PROFILE_NAME_MAX};
use crate::settings::{
    AudioBackdrop, FrameRate, Hwdec, ScreenshotFormat, Settings, ShaderPreset, SubtitleAuto,
    SubtitleProfile, SubtitleSettings, Theme, VolumeLimit,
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
        label.to_lowercase().contains(&self.query) || help.to_lowercase().contains(&self.query)
    }
}

#[derive(Default)]
pub struct SettingsResponse {
    pub open_shortcuts: bool,
    pub restart_now: bool,
    pub check_update: bool,
    pub install_update: bool,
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
    confirm_reset: bool,
    shortcuts_requested: bool,
    subtitle_profiles_open: bool,
    subtitle_profile_name: String,
    subtitle_profile_selected: Option<usize>,
    pending_subtitle_delay: Option<f64>,
    check_update_requested: bool,
    install_update_requested: bool,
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
            confirm_reset: false,
            shortcuts_requested: false,
            subtitle_profiles_open: false,
            subtitle_profile_name: String::new(),
            subtitle_profile_selected: None,
            pending_subtitle_delay: None,
            check_update_requested: false,
            install_update_requested: false,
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
        let filter = Filter {
            query: self.search.trim().to_lowercase(),
            level: self.level,
        };
        let mut changed = false;
        ui.set_width(ui.available_width());

        let header_width = ui.available_width();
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
                                    let restart =
                                        settings.playlist.restore != defaults.playlist.restore;
                                    *settings = defaults.clone();
                                    changed = true;
                                    self.restart_pending |= restart;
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
                            let mut changed = text(ui, &mut settings.playback.subtitle_language);
                            if reset(ui, was) {
                                settings.playback.subtitle_language =
                                    defaults.playback.subtitle_language.clone();
                                changed = true;
                            }
                            changed
                        },
                    );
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
                    section_changed |= row(
                        ui,
                        filter,
                        "Theme",
                        "Colour palette for the interface. Playback is unchanged.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.interface.theme != defaults.interface.theme;
                            let options = Theme::ALL.map(|theme| (theme, theme.label()));
                            let mut changed =
                                enum_combo(ui, &mut settings.interface.theme, &options);
                            if reset(ui, was) {
                                settings.interface.theme = defaults.interface.theme;
                                changed = true;
                            }
                            changed
                        },
                    );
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
                        "Overrides the theme accent. Very dark choices are lightened so labels stay readable.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.interface.custom_accent.is_some();
                            let current = theme::accent();
                            let mut srgb = [current.r(), current.g(), current.b()];
                            let mut changed = ui.color_edit_button_srgb(&mut srgb).changed();
                            if changed {
                                settings.interface.custom_accent = Some(format!(
                                    "#{:02X}{:02X}{:02X}",
                                    srgb[0], srgb[1], srgb[2]
                                ));
                            }
                            if was && ui.button("Theme default").clicked() {
                                settings.interface.custom_accent = None;
                                changed = true;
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
                    if section_changed && settings.playlist.restore != defaults.playlist.restore {
                        self.restart_pending = true;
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
                        "How many entries the empty screen keeps.",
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
                            let mut folder = settings
                                .screenshots
                                .directory
                                .to_string_lossy()
                                .into_owned();
                            let mut changed = false;
                            ui.horizontal(|ui| {
                                changed |= ui
                                    .add(
                                        egui::TextEdit::singleline(&mut folder)
                                            .desired_width(140.0)
                                            .hint_text("Pictures/Cerium"),
                                    )
                                    .on_hover_text(&folder)
                                    .changed();
                                if ui.button("Choose…").clicked() {
                                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                        folder = path.to_string_lossy().into_owned();
                                        changed = true;
                                    }
                                }
                            });
                            if changed {
                                settings.screenshots.directory = PathBuf::from(folder);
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
                let mut value = state.sub_delay;
                let mut changed = false;
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if ui.small_button("-1").clicked() {
                        *delay_request = Some(value - 1.0);
                    }
                    if ui.small_button("-0.1").clicked() {
                        *delay_request = Some(value - 0.1);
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
                        *delay_request = Some(value);
                        changed = true;
                    }
                    if ui.small_button("+0.1").clicked() {
                        *delay_request = Some(value + 0.1);
                    }
                    if ui.small_button("+1").clicked() {
                        *delay_request = Some(value + 1.0);
                    }
                    if ui.small_button("Reset").clicked() {
                        *delay_request = Some(0.0);
                        changed = true;
                    }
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
        changed |= style_text(
            ui,
            filter,
            "Extra subtitle folders",
            "Colon-separated folders searched for sidecar subtitles.",
            Level::Advanced,
            &mut settings.subtitles.file_paths,
            &defaults.subtitles.file_paths,
            "/movies/subs:/tv/subs",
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
            "ASS files carry their own fonts and alignment. Only “Force my style” applies the Appearance fields above; the other modes keep the file's look.",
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
        && settings.subtitles.ass_override != AssOverride::Force
    {
        ui.label(
            RichText::new(
                "ASS subtitles keep their own styling until ASS override is “Force my style”.",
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
            "Only applies with Border style “Outline and shadow”."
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
            ui.set_width((ui.ctx().content_rect().width() - 72.0).clamp(320.0, 460.0));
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
                                    if ui.button("Duplicate").clicked() {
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
                if ui
                    .add_enabled(!name.trim().is_empty(), egui::Button::new("Save current"))
                    .clicked()
                {
                    save = true;
                }
                if ui.button("Reset style").clicked() {
                    reset = true;
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Saving over an existing name updates it; Rename fills the field with that profile.",
                )
                .font(theme::sans(11.0))
                .color(theme::tertiary()),
            );
        });
    if modal.should_close() {
        *open = false;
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
                    let base = format!("{} copy", profile.name);
                    let mut candidate = base.clone();
                    let mut suffix = 2;
                    while settings
                        .subtitle_profiles
                        .iter()
                        .any(|other| other.name.eq_ignore_ascii_case(&candidate))
                    {
                        candidate = format!("{base} {suffix}");
                        suffix += 1;
                    }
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
            if *selected == Some(index) {
                *selected = None;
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
    if save {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            let style = settings.subtitles.style();
            let existing = (*selected)
                .filter(|index| *index < settings.subtitle_profiles.len())
                .or_else(|| {
                    settings
                        .subtitle_profiles
                        .iter()
                        .position(|profile| profile.name.eq_ignore_ascii_case(trimmed))
                });
            match existing {
                Some(index) => {
                    if let Some(profile) = settings.subtitle_profiles.get_mut(index) {
                        profile.name = trimmed.to_string();
                        profile.style = style;
                        changed = true;
                    }
                }
                None if settings.subtitle_profiles.len() < PROFILE_LIMIT => {
                    settings.subtitle_profiles.push(SubtitleProfile {
                        name: trimmed.to_string(),
                        style,
                    });
                    changed = true;
                }
                None => {}
            }
            selected.take();
            name.clear();
        }
    }
    changed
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
    painter.rect_filled(rect, 8.0, Color32::from_rgb(16, 18, 22));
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

#[derive(Clone)]
struct PreviewFont {
    key: String,
    family: egui::FontFamily,
    fallback: Option<(String, String)>,
}

/// Loads the font fontconfig would give mpv, so the preview shows the real face.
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
    if let Some(cached) = ui.data(|data| data.get_temp::<PreviewFont>(cache_id)) {
        if cached.key == key {
            let bound = ui
                .ctx()
                .fonts(|fonts| fonts.definitions().families.contains_key(&cached.family));
            let family = if bound {
                cached.family
            } else {
                // Added last frame; egui binds it at the next pass.
                egui::FontFamily::Proportional
            };
            return (egui::FontId::new(size, family), cached.fallback);
        }
    }

    let mut family = egui::FontFamily::Proportional;
    let mut fallback = None;
    if let Some((resolved, path, missing)) =
        resolve_preview_font(requested, subtitles.bold, subtitles.italic)
    {
        if missing {
            fallback = Some((requested.to_string(), resolved));
        }
        if let Ok(bytes) = std::fs::read(&path) {
            let name = format!("subtitle-preview-{key}");
            let named = egui::FontFamily::Name(name.clone().into());
            ui.ctx().add_font(egui::FontInsert::new(
                &name,
                egui::FontData::from_owned(bytes),
                vec![egui::InsertFontFamily {
                    family: named.clone(),
                    priority: egui::FontPriority::Highest,
                }],
            ));
            family = named;
        }
    }
    ui.data_mut(|data| {
        data.insert_temp(
            cache_id,
            PreviewFont {
                key,
                family: family.clone(),
                fallback: fallback.clone(),
            },
        );
    });
    // The named family is bound on the next pass; draw this frame with the
    // default so epaint never sees an unbound family.
    (
        egui::FontId::new(size, egui::FontFamily::Proportional),
        fallback,
    )
}

/// Mirrors mpv's fontconfig lookup: family, bold/italic face, and the file.
fn resolve_preview_font(
    requested: &str,
    bold: bool,
    italic: bool,
) -> Option<(String, String, bool)> {
    let weight = if bold { "bold" } else { "regular" };
    let slant = if italic { "italic" } else { "roman" };
    let pattern = format!("{requested}:weight={weight}:slant={slant}");
    let output = std::process::Command::new("fc-match")
        .args(["-f", "%{family}\t%{file}", "--", &pattern])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let (families, path) = text.split_once('\t')?;
    let resolved = families.split(',').next()?.trim().to_string();
    let path = path.trim().to_string();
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
    Some((resolved, path, missing))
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
    let x = match subtitles.align_x {
        SubtitleAlignX::Left => rect.left() + inset + margin_x,
        SubtitleAlignX::Center => (rect.center().x - block.x / 2.0)
            .max(rect.left() + inset + margin_x)
            .min(rect.right() - inset - margin_x - block.x),
        SubtitleAlignX::Right => rect.right() - inset - margin_x - block.x,
    };
    let pad = match subtitles.border_style {
        SubtitleBorderStyle::BackgroundBox => {
            (subtitles.shadow_offset as f32 * rect.width() / 1280.0).clamp(0.0, 12.0)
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
    let mut color = theme::parse_hex(value)
        .or_else(|| theme::parse_hex(fallback))
        .unwrap_or(Color32::WHITE);
    if ui.color_edit_button_srgba(&mut color).changed() {
        *value = format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b());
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
            ui.set_width(width);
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
            ui.horizontal(|ui| {
                for option in Level::ALL {
                    let selected = *level == option;
                    let galley = ui.painter().layout_no_wrap(
                        option.label().to_string(),
                        theme::sans(10.5),
                        theme::foreground(),
                    );
                    let width = galley.size().x + 14.0;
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
                        theme::tertiary()
                    };
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        option.label(),
                        theme::sans(10.5),
                        color,
                    );
                    if enabled && response.clicked() {
                        *level = option;
                        changed = true;
                    }
                }
            });
        });
    changed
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
        let control_width = if available >= 430.0 {
            280.0
        } else {
            (available * 0.42).clamp(150.0, 240.0)
        };
        let gap = ui.spacing().item_spacing.x;
        let label_width = (available - control_width - gap).max(120.0);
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
        subtitles.shadow_offset = 8.0;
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
    fn search_ignores_the_level_filter() {
        let filter = Filter {
            query: "hardware".to_string(),
            level: Level::Standard,
        };
        assert!(filter.matches("Hardware decoding", "", Level::Advanced));
        assert!(!filter.matches("Volume", "", Level::Standard));
    }
}
