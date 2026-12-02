//! The settings screen: typed rows over `Settings`, never a raw mpv option
//! editor.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Align, Color32, Layout, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

use super::theme;
use crate::settings::{
    FrameRate, Hwdec, ScreenshotFormat, Settings, SubtitleAuto, SubtitleSettings, Theme,
    VolumeLimit,
};
use crate::state::AssOverride;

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
}

impl Section {
    const ALL: [Section; 10] = [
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
}

pub struct SettingsEditor {
    open: bool,
    section: Section,
    level: Level,
    search: String,
    changed_at: Option<Instant>,
    restart_pending: bool,
    confirm_reset: bool,
    shortcuts_requested: bool,
}

impl Default for SettingsEditor {
    fn default() -> Self {
        Self {
            open: false,
            section: Section::Playback,
            level: Level::Standard,
            search: String::new(),
            changed_at: None,
            restart_pending: false,
            confirm_reset: false,
            shortcuts_requested: false,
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
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Draw the page into `ui`; the host owns the window chrome.
    pub fn page(&mut self, ui: &mut Ui, settings: &mut Settings) -> SettingsResponse {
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
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Settings")
                    .font(theme::semibold(20.0))
                    .color(theme::foreground()),
            );
            ui.add_space(16.0);
            for level in Level::ALL {
                if ui
                    .selectable_label(self.level == level, level.label())
                    .clicked()
                {
                    self.level = level;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Back to player").clicked() {
                    self.open = false;
                }
                if let Some(at) = self.changed_at {
                    if at.elapsed() < Duration::from_secs(1) {
                        ui.label(
                            RichText::new("Saved")
                                .font(theme::sans(11.0))
                                .color(theme::tertiary()),
                        );
                    }
                }
            });
        });
        ui.add_space(6.0);
        let search = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Search settings")
                .desired_width(f32::INFINITY),
        );
        if search.changed() {
            self.confirm_reset = false;
        }
        ui.add_space(8.0);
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
            ui.allocate_ui_with_layout(
                Vec2::new(160.0, 470.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(160.0);
                    for section in Section::ALL {
                        let selected = self.section == section;
                        let text = RichText::new(section.label())
                            .font(theme::sans(13.0))
                            .color(if selected {
                                theme::accent()
                            } else {
                                theme::secondary()
                            });
                        let response = ui.add_sized(
                            [152.0, 28.0],
                            egui::Button::new(text).selected(selected).frame(false),
                        );
                        if response.clicked() {
                            self.section = section;
                            self.search.clear();
                        }
                        if selected {
                            let rect = response.rect;
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    egui::pos2(rect.left(), rect.top() + 6.0),
                                    Vec2::new(2.0, rect.height() - 12.0),
                                ),
                                1.0,
                                theme::accent(),
                            );
                        }
                    }
                    ui.add_space(12.0);
                    let reset_label = if self.confirm_reset {
                        "Click again to reset"
                    } else {
                        "Reset all settings"
                    };
                    if ui
                        .add_sized(
                            [152.0, 28.0],
                            egui::Button::new(
                                RichText::new(reset_label)
                                    .font(theme::sans(11.5))
                                    .color(theme::tertiary()),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        if self.confirm_reset {
                            let restart = settings.playlist.restore != defaults.playlist.restore;
                            *settings = defaults.clone();
                            changed = true;
                            self.restart_pending |= restart;
                            self.confirm_reset = false;
                        } else {
                            self.confirm_reset = true;
                        }
                    }
                },
            );
            ui.separator();
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 470.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    if !filter.searching() && self.section == Section::Subtitles {
                        subtitle_preview(ui, &settings.subtitles);
                        ui.add_space(8.0);
                    }
                    egui::ScrollArea::vertical()
                        .max_height(470.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            changed |= self.content(ui, settings, &defaults, &filter);
                        });
                },
            );
        });
        if changed {
            self.changed_at = Some(Instant::now());
        }
        response.open_shortcuts = self.shortcuts_requested;
        self.shortcuts_requested = false;
        response
    }

    fn content(
        &mut self,
        ui: &mut Ui,
        settings: &mut Settings,
        defaults: &Settings,
        filter: &Filter,
    ) -> bool {
        let mut changed = false;
        let sections = if filter.searching() {
            Section::ALL.as_slice()
        } else {
            std::slice::from_ref(&self.section)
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
                }
                Section::Video => {
                    if !filter.searching() {
                        ui.label(section_heading("Video"));
                    }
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
                    if !filter.searching() {
                        ui.label(section_heading("Subtitles"));
                    }
                    section_changed |= row(
                        ui,
                        filter,
                        "Automatic subtitles",
                        "How mpv picks subtitle files next to the video.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.subtitles.auto != defaults.subtitles.auto;
                            let mut changed = enum_combo(
                                ui,
                                &mut settings.subtitles.auto,
                                &[
                                    (SubtitleAuto::No, "Off"),
                                    (SubtitleAuto::Exact, "Exact name"),
                                    (SubtitleAuto::Fuzzy, "Fuzzy name"),
                                    (SubtitleAuto::All, "All matching"),
                                ],
                            );
                            if reset(ui, was) {
                                settings.subtitles.auto = defaults.subtitles.auto;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Subtitle size",
                        "Live on the current file.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.subtitles.scale != defaults.subtitles.scale;
                            let mut changed = ui
                                .add(
                                    egui::DragValue::new(&mut settings.subtitles.scale)
                                        .range(0.5..=2.0)
                                        .speed(0.05)
                                        .fixed_decimals(2)
                                        .suffix("×"),
                                )
                                .changed();
                            if reset(ui, was) {
                                settings.subtitles.scale = defaults.subtitles.scale;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Subtitle position",
                        "Live on the current file.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.subtitles.position != defaults.subtitles.position;
                            let mut changed =
                                number(ui, &mut settings.subtitles.position, 0..=100, " %");
                            if reset(ui, was) {
                                settings.subtitles.position = defaults.subtitles.position;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Subtitle background",
                        "Live on the current file.",
                        Level::Standard,
                        None,
                        |ui| {
                            let was = settings.subtitles.background_opacity
                                != defaults.subtitles.background_opacity;
                            let mut changed = number(
                                ui,
                                &mut settings.subtitles.background_opacity,
                                0..=100,
                                " %",
                            );
                            if reset(ui, was) {
                                settings.subtitles.background_opacity =
                                    defaults.subtitles.background_opacity;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Subtitle font",
                        "Fontconfig family name, e.g. Inter or Noto Sans.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.subtitles.font != defaults.subtitles.font;
                            let mut changed = ui
                                .add(
                                    egui::TextEdit::singleline(&mut settings.subtitles.font)
                                        .desired_width(240.0)
                                        .hint_text("sans-serif")
                                        .char_limit(80),
                                )
                                .changed();
                            if reset(ui, was) {
                                settings.subtitles.font = defaults.subtitles.font.clone();
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Outline size",
                        "Text outline in scaled pixels; 0 disables it.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was =
                                settings.subtitles.border_size != defaults.subtitles.border_size;
                            let mut changed = ui
                                .add(
                                    egui::DragValue::new(&mut settings.subtitles.border_size)
                                        .range(0.0..=10.0)
                                        .speed(0.05)
                                        .fixed_decimals(2)
                                        .suffix(" px"),
                                )
                                .changed();
                            if reset(ui, was) {
                                settings.subtitles.border_size = defaults.subtitles.border_size;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Box padding",
                        "Space between the text and its background box.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.subtitles.shadow_offset
                                != defaults.subtitles.shadow_offset;
                            let mut changed = ui
                                .add(
                                    egui::DragValue::new(&mut settings.subtitles.shadow_offset)
                                        .range(0.0..=10.0)
                                        .speed(0.05)
                                        .fixed_decimals(2)
                                        .suffix(" px"),
                                )
                                .changed();
                            if reset(ui, was) {
                                settings.subtitles.shadow_offset = defaults.subtitles.shadow_offset;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Horizontal margin",
                        "Minimum side margin in pixels.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.subtitles.margin_x != defaults.subtitles.margin_x;
                            let mut changed =
                                number(ui, &mut settings.subtitles.margin_x, 0..=500, " px");
                            if reset(ui, was) {
                                settings.subtitles.margin_x = defaults.subtitles.margin_x;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "Vertical margin",
                        "Distance from the bottom edge in pixels.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was = settings.subtitles.margin_y != defaults.subtitles.margin_y;
                            let mut changed =
                                number(ui, &mut settings.subtitles.margin_y, 0..=500, " px");
                            if reset(ui, was) {
                                settings.subtitles.margin_y = defaults.subtitles.margin_y;
                                changed = true;
                            }
                            changed
                        },
                    );
                    section_changed |= row(
                        ui,
                        filter,
                        "ASS styling",
                        "How much of an ASS subtitle's own styling mpv keeps.",
                        Level::Expert,
                        None,
                        |ui| {
                            let was =
                                settings.subtitles.ass_override != defaults.subtitles.ass_override;
                            let mut changed = enum_combo(
                                ui,
                                &mut settings.subtitles.ass_override,
                                &[
                                    (AssOverride::No, "Keep ASS styling"),
                                    (AssOverride::Yes, "Apply my style"),
                                    (AssOverride::Scale, "Scale ASS styling"),
                                    (AssOverride::Force, "Force my style"),
                                    (AssOverride::Strip, "Strip ASS styling"),
                                ],
                            );
                            if reset(ui, was) {
                                settings.subtitles.ass_override = defaults.subtitles.ass_override;
                                changed = true;
                            }
                            changed
                        },
                    );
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
                        "Cerium redraws at least this often while playing. The display and the video can still cap it.",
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
            }
            changed |= section_changed;
        }
        changed
    }
}

fn section_heading(title: &str) -> RichText {
    RichText::new(title)
        .font(theme::semibold(15.0))
        .color(theme::foreground())
}

/// A pinned preview for the Subtitles section. The real font and ASS overrides
/// are applied by mpv; this shows the layout the settings describe.
fn subtitle_preview(ui: &mut Ui, subtitles: &SubtitleSettings) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Preview")
                .font(theme::sans(12.0))
                .color(theme::secondary()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new("Approximate: mpv applies the chosen font and ASS overrides.")
                    .font(theme::sans(10.5))
                    .color(theme::tertiary()),
            );
        });
    });
    ui.add_space(4.0);
    let width = ui.available_width().max(240.0);
    let height = 150.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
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

    let size = (13.0_f32 * subtitles.scale as f32).clamp(9.0, 26.0);
    let font = theme::sans(size);
    let color = Color32::from_rgb(245, 245, 245);
    let line1 = painter.layout_no_wrap("Subtitle preview".to_string(), font.clone(), color);
    let line2 = painter.layout_no_wrap("Background and outline".to_string(), font.clone(), color);
    let gap = size * 0.8;
    let line_height = size * 1.4;
    let block = Vec2::new(line1.size().x.max(line2.size().x), line_height * 2.0 + gap);
    let (origin, background) = preview_layout(rect, subtitles, block);
    let outline = (subtitles.border_size as f32 * size / 38.0).clamp(0.0, 4.0);
    let alpha = (subtitles.background_opacity as f32 / 100.0 * 255.0).round() as u8;
    if alpha > 0 {
        painter.rect_filled(background, 3.0, Color32::from_black_alpha(alpha));
    }
    if outline > 0.2 {
        // egui text has no stroke, so dilate the glyphs with a small disc of
        // offset copies. A ring of eight is not enough at large outline sizes.
        let steps = outline.ceil() as i32;
        let step = outline / steps as f32;
        for ix in -steps..=steps {
            for iy in -steps..=steps {
                if ix * ix + iy * iy > steps * steps {
                    continue;
                }
                let offset = Vec2::new(ix as f32 * step, iy as f32 * step);
                painter.galley(origin + offset, line1.clone(), Color32::BLACK);
                painter.galley(
                    origin + offset + Vec2::new(0.0, line_height + gap),
                    line2.clone(),
                    Color32::BLACK,
                );
            }
        }
    }
    painter.galley(origin, line1, color);
    painter.galley(origin + Vec2::new(0.0, line_height + gap), line2, color);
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
    let x = (rect.center().x - block.x / 2.0)
        .max(rect.left() + inset + margin_x)
        .min(rect.right() - inset - margin_x - block.x);
    let pad = (subtitles.shadow_offset as f32 * rect.width() / 1280.0).clamp(0.0, 12.0);
    let background =
        egui::Rect::from_min_size(egui::pos2(x - pad, y - pad), block + Vec2::splat(pad * 2.0));
    (egui::pos2(x, y), background)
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
        let control_width = 280.0;
        let gap = ui.spacing().item_spacing.x;
        let label_width = (ui.available_width() - control_width - gap).max(160.0);
        ui.allocate_ui_with_layout(
            Vec2::new(label_width, 48.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(label_width);
                ui.horizontal(|ui| {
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
    let on = *value;
    ui.painter().rect_filled(
        rect,
        10.0,
        if on {
            theme::accent()
        } else {
            theme::hairline_strong()
        },
    );
    let x = if on {
        rect.right() - 10.0
    } else {
        rect.left() + 10.0
    };
    ui.painter().circle_filled(
        egui::pos2(x, rect.center().y),
        7.0,
        if on {
            theme::background()
        } else {
            theme::foreground()
        },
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
            .desired_width(240.0)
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
        .width(200.0)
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
    fn search_ignores_the_level_filter() {
        let filter = Filter {
            query: "hardware".to_string(),
            level: Level::Standard,
        };
        assert!(filter.matches("Hardware decoding", "", Level::Advanced));
        assert!(!filter.matches("Volume", "", Level::Standard));
    }
}
