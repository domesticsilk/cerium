use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;

use egui::{
    pos2, Color32, FontData, FontDefinitions, FontFamily, FontId, Margin, Painter, Rect, Shadow,
    Shape, Stroke, TextStyle, Visuals,
};

use crate::settings::{Appearance, PlayerLayout, Theme};

/// Every colour a theme can change. Kept as plain data so palettes can be
/// contrast-tested in parallel without touching global state.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub theme: Theme,
    pub name: &'static str,
    pub light: bool,
    pub background: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub sunken: Color32,
    pub foreground: Color32,
    pub secondary: Color32,
    pub tertiary: Color32,
    pub hairline: Color32,
    pub hairline_strong: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_pressed: Color32,
    pub accent_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const PALETTES: [Palette; 30] = [
    Palette {
        theme: Theme::Cerium,
        name: "Cerium",
        light: false,
        background: rgb(10, 11, 12),
        surface: rgb(20, 21, 23),
        raised: rgb(27, 28, 30),
        sunken: rgb(7, 8, 9),
        foreground: rgb(242, 240, 234),
        secondary: rgb(168, 166, 160),
        tertiary: rgb(138, 137, 131),
        hairline: rgb(42, 43, 46),
        hairline_strong: rgb(58, 59, 63),
        accent: rgb(217, 164, 65),
        accent_hover: rgb(228, 180, 92),
        accent_pressed: rgb(196, 145, 50),
        accent_soft: rgb(42, 33, 19),
        danger: rgb(224, 108, 90),
        danger_soft: rgb(43, 23, 20),
    },
    Palette {
        theme: Theme::Gruvbox,
        name: "Gruvbox",
        light: false,
        background: rgb(40, 40, 40),
        surface: rgb(50, 48, 47),
        raised: rgb(60, 56, 54),
        sunken: rgb(29, 32, 33),
        foreground: rgb(235, 219, 178),
        secondary: rgb(189, 174, 147),
        tertiary: rgb(168, 153, 132),
        hairline: rgb(74, 70, 66),
        hairline_strong: rgb(90, 84, 80),
        accent: rgb(250, 189, 47),
        accent_hover: rgb(255, 201, 74),
        accent_pressed: rgb(224, 165, 38),
        accent_soft: rgb(58, 49, 22),
        danger: rgb(255, 123, 107),
        danger_soft: rgb(58, 31, 28),
    },
    Palette {
        theme: Theme::Nord,
        name: "Nord",
        light: false,
        background: rgb(46, 52, 64),
        surface: rgb(59, 66, 82),
        raised: rgb(67, 76, 94),
        sunken: rgb(35, 40, 49),
        foreground: rgb(236, 239, 244),
        secondary: rgb(216, 222, 233),
        tertiary: rgb(170, 180, 196),
        hairline: rgb(67, 76, 94),
        hairline_strong: rgb(76, 86, 106),
        accent: rgb(136, 192, 208),
        accent_hover: rgb(154, 203, 217),
        accent_pressed: rgb(118, 170, 185),
        accent_soft: rgb(44, 62, 72),
        danger: rgb(255, 154, 138),
        danger_soft: rgb(64, 42, 48),
    },
    Palette {
        theme: Theme::CatppuccinMocha,
        name: "Catppuccin Mocha",
        light: false,
        background: rgb(30, 30, 46),
        surface: rgb(49, 50, 68),
        raised: rgb(69, 71, 90),
        sunken: rgb(24, 24, 37),
        foreground: rgb(205, 214, 244),
        secondary: rgb(186, 194, 222),
        tertiary: rgb(166, 173, 200),
        hairline: rgb(69, 71, 90),
        hairline_strong: rgb(88, 91, 112),
        accent: rgb(203, 166, 247),
        accent_hover: rgb(215, 184, 249),
        accent_pressed: rgb(185, 143, 232),
        accent_soft: rgb(56, 46, 74),
        danger: rgb(243, 139, 168),
        danger_soft: rgb(62, 38, 51),
    },
    Palette {
        theme: Theme::TokyoNight,
        name: "Tokyo Night",
        light: false,
        background: rgb(26, 27, 38),
        surface: rgb(36, 40, 59),
        raised: rgb(47, 51, 77),
        sunken: rgb(22, 22, 30),
        foreground: rgb(192, 202, 245),
        secondary: rgb(169, 177, 214),
        tertiary: rgb(148, 157, 196),
        hairline: rgb(47, 51, 77),
        hairline_strong: rgb(62, 68, 99),
        accent: rgb(122, 162, 247),
        accent_hover: rgb(143, 178, 249),
        accent_pressed: rgb(107, 144, 224),
        accent_soft: rgb(39, 48, 74),
        danger: rgb(247, 118, 142),
        danger_soft: rgb(59, 36, 48),
    },
    Palette {
        theme: Theme::Dracula,
        name: "Dracula",
        light: false,
        background: rgb(40, 42, 54),
        surface: rgb(52, 55, 70),
        raised: rgb(66, 70, 87),
        sunken: rgb(33, 34, 44),
        foreground: rgb(248, 248, 242),
        secondary: rgb(191, 191, 191),
        tertiary: rgb(168, 174, 196),
        hairline: rgb(68, 71, 90),
        hairline_strong: rgb(85, 90, 110),
        accent: rgb(189, 147, 249),
        accent_hover: rgb(203, 166, 250),
        accent_pressed: rgb(168, 127, 224),
        accent_soft: rgb(58, 53, 80),
        danger: rgb(255, 122, 122),
        danger_soft: rgb(69, 36, 42),
    },
    Palette {
        theme: Theme::Material,
        name: "Material",
        light: false,
        background: rgb(20, 18, 24),
        surface: rgb(33, 31, 38),
        raised: rgb(43, 41, 48),
        sunken: rgb(15, 13, 19),
        foreground: rgb(230, 224, 233),
        secondary: rgb(202, 196, 208),
        tertiary: rgb(171, 164, 184),
        hairline: rgb(73, 69, 79),
        hairline_strong: rgb(95, 90, 104),
        accent: rgb(208, 188, 255),
        accent_hover: rgb(221, 205, 255),
        accent_pressed: rgb(188, 163, 242),
        accent_soft: rgb(56, 42, 84),
        danger: rgb(255, 180, 171),
        danger_soft: rgb(72, 36, 34),
    },
    Palette {
        theme: Theme::Cerium,
        name: "Cerium Light",
        light: true,
        background: rgb(250, 248, 243),
        surface: rgb(255, 254, 250),
        raised: rgb(242, 239, 231),
        sunken: rgb(238, 235, 227),
        foreground: rgb(32, 30, 26),
        secondary: rgb(92, 89, 80),
        tertiary: rgb(110, 106, 96),
        hairline: rgb(222, 218, 207),
        hairline_strong: rgb(198, 193, 179),
        accent: rgb(146, 102, 12),
        accent_hover: rgb(128, 88, 8),
        accent_pressed: rgb(112, 76, 6),
        accent_soft: rgb(252, 244, 222),
        danger: rgb(176, 52, 36),
        danger_soft: rgb(250, 226, 219),
    },
    Palette {
        theme: Theme::Gruvbox,
        name: "Gruvbox Light",
        light: true,
        background: rgb(251, 241, 199),
        surface: rgb(249, 245, 215),
        raised: rgb(242, 229, 188),
        sunken: rgb(235, 219, 178),
        foreground: rgb(60, 56, 54),
        secondary: rgb(102, 92, 84),
        tertiary: rgb(112, 100, 88),
        hairline: rgb(213, 196, 161),
        hairline_strong: rgb(189, 174, 147),
        accent: rgb(157, 92, 0),
        accent_hover: rgb(140, 80, 0),
        accent_pressed: rgb(120, 66, 0),
        accent_soft: rgb(250, 240, 210),
        danger: rgb(175, 38, 28),
        danger_soft: rgb(242, 210, 196),
    },
    Palette {
        theme: Theme::Nord,
        name: "Nord Light",
        light: true,
        background: rgb(236, 239, 244),
        surface: rgb(255, 255, 255),
        raised: rgb(229, 233, 240),
        sunken: rgb(216, 222, 233),
        foreground: rgb(46, 52, 64),
        secondary: rgb(76, 86, 106),
        tertiary: rgb(94, 105, 126),
        hairline: rgb(203, 211, 224),
        hairline_strong: rgb(170, 180, 196),
        accent: rgb(40, 102, 124),
        accent_hover: rgb(34, 90, 110),
        accent_pressed: rgb(28, 76, 94),
        accent_soft: rgb(208, 228, 236),
        danger: rgb(172, 44, 52),
        danger_soft: rgb(244, 214, 216),
    },
    Palette {
        theme: Theme::CatppuccinMocha,
        name: "Catppuccin Latte",
        light: true,
        background: rgb(239, 241, 245),
        surface: rgb(255, 255, 255),
        raised: rgb(230, 233, 239),
        sunken: rgb(220, 224, 232),
        foreground: rgb(76, 79, 105),
        secondary: rgb(92, 95, 119),
        tertiary: rgb(98, 101, 122),
        hairline: rgb(204, 208, 218),
        hairline_strong: rgb(172, 176, 190),
        accent: rgb(114, 60, 196),
        accent_hover: rgb(100, 48, 176),
        accent_pressed: rgb(86, 40, 154),
        accent_soft: rgb(226, 214, 248),
        danger: rgb(196, 28, 72),
        danger_soft: rgb(248, 214, 226),
    },
    Palette {
        theme: Theme::TokyoNight,
        name: "Tokyo Night Day",
        light: true,
        background: rgb(225, 226, 231),
        surface: rgb(238, 239, 244),
        raised: rgb(214, 216, 226),
        sunken: rgb(200, 203, 216),
        foreground: rgb(52, 59, 88),
        secondary: rgb(80, 88, 122),
        tertiary: rgb(84, 92, 124),
        hairline: rgb(190, 194, 210),
        hairline_strong: rgb(160, 165, 190),
        accent: rgb(52, 92, 196),
        accent_hover: rgb(44, 80, 174),
        accent_pressed: rgb(36, 68, 150),
        accent_soft: rgb(222, 230, 250),
        danger: rgb(180, 32, 62),
        danger_soft: rgb(244, 208, 218),
    },
    Palette {
        theme: Theme::Dracula,
        name: "Alucard",
        light: true,
        background: rgb(255, 251, 235),
        surface: rgb(255, 255, 248),
        raised: rgb(244, 238, 218),
        sunken: rgb(238, 230, 206),
        foreground: rgb(31, 31, 31),
        secondary: rgb(92, 86, 74),
        tertiary: rgb(110, 103, 88),
        hairline: rgb(224, 216, 192),
        hairline_strong: rgb(196, 186, 158),
        accent: rgb(104, 62, 186),
        accent_hover: rgb(90, 50, 166),
        accent_pressed: rgb(76, 40, 144),
        accent_soft: rgb(230, 218, 248),
        danger: rgb(186, 32, 48),
        danger_soft: rgb(248, 218, 220),
    },
    Palette {
        theme: Theme::Material,
        name: "Material Light",
        light: true,
        background: rgb(254, 247, 255),
        surface: rgb(243, 237, 247),
        raised: rgb(236, 230, 240),
        sunken: rgb(228, 220, 234),
        foreground: rgb(29, 25, 43),
        secondary: rgb(73, 69, 79),
        tertiary: rgb(96, 91, 105),
        hairline: rgb(202, 196, 208),
        hairline_strong: rgb(171, 164, 184),
        accent: rgb(103, 80, 164),
        accent_hover: rgb(90, 68, 146),
        accent_pressed: rgb(77, 57, 128),
        accent_soft: rgb(234, 221, 255),
        danger: rgb(186, 26, 26),
        danger_soft: rgb(255, 218, 214),
    },
    Palette {
        theme: Theme::RosePine,
        name: "Rosé Pine",
        light: false,
        background: rgb(25, 23, 36),
        surface: rgb(31, 29, 46),
        raised: rgb(38, 35, 58),
        sunken: rgb(18, 16, 29),
        foreground: rgb(224, 222, 244),
        secondary: rgb(184, 181, 214),
        tertiary: rgb(168, 163, 199),
        hairline: rgb(42, 40, 62),
        hairline_strong: rgb(64, 61, 82),
        accent: rgb(196, 167, 231),
        accent_hover: rgb(203, 178, 234),
        accent_pressed: rgb(172, 147, 203),
        accent_soft: rgb(56, 49, 71),
        danger: rgb(235, 111, 146),
        danger_soft: rgb(63, 39, 56),
    },
    Palette {
        theme: Theme::RosePine,
        name: "Rosé Pine Dawn",
        light: true,
        background: rgb(250, 244, 237),
        surface: rgb(255, 250, 243),
        raised: rgb(242, 233, 225),
        sunken: rgb(239, 230, 218),
        foreground: rgb(83, 78, 117),
        secondary: rgb(111, 106, 138),
        tertiary: rgb(110, 105, 136),
        hairline: rgb(228, 217, 210),
        hairline_strong: rgb(205, 195, 187),
        accent: rgb(108, 86, 133),
        accent_hover: rgb(95, 76, 117),
        accent_pressed: rgb(126, 106, 148),
        accent_soft: rgb(227, 218, 221),
        danger: rgb(168, 87, 110),
        danger_soft: rgb(235, 216, 214),
    },
    Palette {
        theme: Theme::Everforest,
        name: "Everforest",
        light: false,
        background: rgb(30, 36, 39),
        surface: rgb(39, 46, 51),
        raised: rgb(45, 53, 59),
        sunken: rgb(22, 27, 29),
        foreground: rgb(232, 220, 192),
        secondary: rgb(188, 192, 171),
        tertiary: rgb(167, 176, 160),
        hairline: rgb(69, 79, 85),
        hairline_strong: rgb(86, 99, 95),
        accent: rgb(171, 196, 132),
        accent_hover: rgb(181, 203, 147),
        accent_pressed: rgb(150, 172, 116),
        accent_soft: rgb(67, 78, 71),
        danger: rgb(242, 138, 140),
        danger_soft: rgb(80, 68, 74),
    },
    Palette {
        theme: Theme::Everforest,
        name: "Everforest Light",
        light: true,
        background: rgb(242, 239, 223),
        surface: rgb(250, 245, 228),
        raised: rgb(234, 228, 204),
        sunken: rgb(230, 223, 196),
        foreground: rgb(67, 79, 76),
        secondary: rgb(92, 106, 114),
        tertiary: rgb(96, 110, 98),
        hairline: rgb(216, 211, 186),
        hairline_strong: rgb(185, 189, 169),
        accent: rgb(72, 98, 34),
        accent_hover: rgb(63, 86, 30),
        accent_pressed: rgb(94, 117, 61),
        accent_soft: rgb(214, 216, 192),
        danger: rgb(184, 69, 61),
        danger_soft: rgb(232, 208, 194),
    },
    Palette {
        theme: Theme::Kanagawa,
        name: "Kanagawa",
        light: false,
        background: rgb(31, 31, 40),
        surface: rgb(42, 42, 55),
        raised: rgb(54, 54, 70),
        sunken: rgb(22, 22, 29),
        foreground: rgb(220, 215, 186),
        secondary: rgb(200, 192, 147),
        tertiary: rgb(166, 166, 156),
        hairline: rgb(54, 54, 70),
        hairline_strong: rgb(84, 84, 109),
        accent: rgb(130, 160, 220),
        accent_hover: rgb(145, 171, 224),
        accent_pressed: rgb(114, 141, 194),
        accent_soft: rgb(48, 54, 72),
        danger: rgb(232, 108, 122),
        danger_soft: rgb(67, 45, 55),
    },
    Palette {
        theme: Theme::Kanagawa,
        name: "Kanagawa Lotus",
        light: true,
        background: rgb(242, 236, 188),
        surface: rgb(247, 242, 213),
        raised: rgb(231, 219, 160),
        sunken: rgb(229, 221, 176),
        foreground: rgb(76, 76, 92),
        secondary: rgb(93, 93, 109),
        tertiary: rgb(102, 102, 113),
        hairline: rgb(213, 206, 163),
        hairline_strong: rgb(183, 181, 168),
        accent: rgb(61, 89, 139),
        accent_hover: rgb(54, 78, 122),
        accent_pressed: rgb(84, 109, 153),
        accent_soft: rgb(212, 212, 182),
        danger: rgb(188, 52, 71),
        danger_soft: rgb(232, 203, 167),
    },
    Palette {
        theme: Theme::One,
        name: "One Dark",
        light: false,
        background: rgb(40, 44, 52),
        surface: rgb(44, 49, 58),
        raised: rgb(53, 59, 69),
        sunken: rgb(33, 37, 43),
        foreground: rgb(200, 204, 212),
        secondary: rgb(174, 182, 194),
        tertiary: rgb(154, 163, 178),
        hairline: rgb(62, 68, 81),
        hairline_strong: rgb(75, 82, 99),
        accent: rgb(105, 183, 247),
        accent_hover: rgb(123, 192, 248),
        accent_pressed: rgb(92, 161, 217),
        accent_soft: rgb(50, 68, 86),
        danger: rgb(236, 120, 129),
        danger_soft: rgb(75, 58, 66),
    },
    Palette {
        theme: Theme::One,
        name: "One Light",
        light: true,
        background: rgb(250, 250, 250),
        surface: rgb(255, 255, 255),
        raised: rgb(240, 240, 241),
        sunken: rgb(234, 234, 235),
        foreground: rgb(56, 58, 66),
        secondary: rgb(79, 82, 94),
        tertiary: rgb(97, 101, 111),
        hairline: rgb(212, 212, 213),
        hairline_strong: rgb(185, 187, 192),
        accent: rgb(32, 88, 210),
        accent_hover: rgb(28, 77, 185),
        accent_pressed: rgb(59, 108, 215),
        accent_soft: rgb(214, 224, 246),
        danger: rgb(208, 52, 44),
        danger_soft: rgb(242, 214, 213),
    },
    Palette {
        theme: Theme::Solarized,
        name: "Solarized Dark",
        light: false,
        background: rgb(0, 43, 54),
        surface: rgb(7, 54, 66),
        raised: rgb(10, 68, 83),
        sunken: rgb(0, 33, 43),
        foreground: rgb(180, 196, 196),
        secondary: rgb(147, 161, 161),
        tertiary: rgb(138, 158, 162),
        hairline: rgb(15, 74, 90),
        hairline_strong: rgb(29, 90, 107),
        accent: rgb(77, 176, 240),
        accent_hover: rgb(98, 185, 242),
        accent_pressed: rgb(68, 155, 211),
        accent_soft: rgb(12, 66, 86),
        danger: rgb(254, 108, 89),
        danger_soft: rgb(46, 55, 60),
    },
    Palette {
        theme: Theme::Solarized,
        name: "Solarized Light",
        light: true,
        background: rgb(253, 246, 227),
        surface: rgb(255, 253, 240),
        raised: rgb(238, 232, 213),
        sunken: rgb(232, 224, 200),
        foreground: rgb(67, 86, 94),
        secondary: rgb(88, 110, 117),
        tertiary: rgb(93, 115, 123),
        hairline: rgb(221, 214, 191),
        hairline_strong: rgb(184, 176, 154),
        accent: rgb(18, 100, 156),
        accent_hover: rgb(16, 88, 137),
        accent_pressed: rgb(46, 119, 168),
        accent_soft: rgb(211, 220, 215),
        danger: rgb(192, 42, 38),
        danger_soft: rgb(242, 209, 193),
    },
    Palette {
        theme: Theme::Ayu,
        name: "Ayu Dark",
        light: false,
        background: rgb(11, 14, 20),
        surface: rgb(17, 21, 28),
        raised: rgb(26, 31, 41),
        sunken: rgb(8, 10, 15),
        foreground: rgb(208, 206, 197),
        secondary: rgb(176, 174, 166),
        tertiary: rgb(157, 155, 147),
        hairline: rgb(35, 41, 52),
        hairline_strong: rgb(51, 58, 71),
        accent: rgb(230, 180, 80),
        accent_hover: rgb(233, 189, 101),
        accent_pressed: rgb(202, 158, 70),
        accent_soft: rgb(50, 44, 31),
        danger: rgb(240, 113, 120),
        danger_soft: rgb(52, 32, 38),
    },
    Palette {
        theme: Theme::Ayu,
        name: "Ayu Light",
        light: true,
        background: rgb(250, 250, 250),
        surface: rgb(255, 255, 255),
        raised: rgb(243, 243, 243),
        sunken: rgb(236, 236, 236),
        foreground: rgb(74, 79, 85),
        secondary: rgb(92, 97, 102),
        tertiary: rgb(109, 113, 120),
        hairline: rgb(220, 220, 220),
        hairline_strong: rgb(188, 188, 188),
        accent: rgb(152, 78, 0),
        accent_hover: rgb(134, 69, 0),
        accent_pressed: rgb(164, 99, 31),
        accent_soft: rgb(235, 222, 205),
        danger: rgb(201, 58, 66),
        danger_soft: rgb(241, 215, 217),
    },
    Palette {
        theme: Theme::Nightfox,
        name: "Nightfox",
        light: false,
        background: rgb(25, 35, 48),
        surface: rgb(33, 46, 63),
        raised: rgb(41, 57, 79),
        sunken: rgb(19, 26, 36),
        foreground: rgb(205, 206, 207),
        secondary: rgb(180, 181, 182),
        tertiary: rgb(161, 162, 163),
        hairline: rgb(43, 59, 81),
        hairline_strong: rgb(60, 79, 104),
        accent: rgb(130, 174, 224),
        accent_hover: rgb(145, 184, 228),
        accent_pressed: rgb(114, 153, 197),
        accent_soft: rgb(44, 60, 80),
        danger: rgb(228, 110, 138),
        danger_soft: rgb(62, 49, 64),
    },
    Palette {
        theme: Theme::Nightfox,
        name: "Dayfox",
        light: true,
        background: rgb(246, 242, 238),
        surface: rgb(255, 250, 245),
        raised: rgb(237, 230, 222),
        sunken: rgb(230, 221, 210),
        foreground: rgb(61, 43, 90),
        secondary: rgb(83, 69, 107),
        tertiary: rgb(99, 87, 122),
        hairline: rgb(221, 210, 200),
        hairline_strong: rgb(191, 178, 164),
        accent: rgb(40, 72, 169),
        accent_hover: rgb(35, 63, 149),
        accent_pressed: rgb(66, 94, 179),
        accent_soft: rgb(209, 211, 226),
        danger: rgb(165, 34, 47),
        danger_soft: rgb(231, 205, 204),
    },
    Palette {
        theme: Theme::GitHub,
        name: "GitHub Dark",
        light: false,
        background: rgb(13, 17, 23),
        surface: rgb(22, 27, 34),
        raised: rgb(33, 38, 45),
        sunken: rgb(1, 4, 9),
        foreground: rgb(230, 237, 243),
        secondary: rgb(177, 186, 196),
        tertiary: rgb(154, 164, 178),
        hairline: rgb(33, 38, 45),
        hairline_strong: rgb(48, 54, 61),
        accent: rgb(88, 166, 255),
        accent_hover: rgb(108, 177, 255),
        accent_pressed: rgb(77, 146, 224),
        accent_soft: rgb(27, 44, 65),
        danger: rgb(255, 123, 114),
        danger_soft: rgb(57, 36, 39),
    },
    Palette {
        theme: Theme::GitHub,
        name: "GitHub Light",
        light: true,
        background: rgb(255, 255, 255),
        surface: rgb(246, 248, 250),
        raised: rgb(234, 238, 242),
        sunken: rgb(225, 231, 236),
        foreground: rgb(31, 35, 40),
        secondary: rgb(69, 76, 86),
        tertiary: rgb(89, 99, 110),
        hairline: rgb(209, 217, 224),
        hairline_strong: rgb(183, 191, 201),
        accent: rgb(0, 93, 206),
        accent_hover: rgb(0, 82, 181),
        accent_pressed: rgb(31, 112, 212),
        accent_soft: rgb(211, 228, 248),
        danger: rgb(207, 34, 46),
        danger_soft: rgb(246, 215, 217),
    },
];

static ACTIVE: AtomicUsize = AtomicUsize::new(0);

/// The resolved accent colours, packed as RGB. A custom accent is lightened
/// until readable in `set_theme` (an iterative contrast search), so the
/// per-frame getters below only unpack; they must never recompute it.
/// Initialised to the Cerium palette so the getters are correct before the
/// first `set_theme` call.
static ACCENT: AtomicU32 = AtomicU32::new(0xD9_A4_41);
static ACCENT_HOVER: AtomicU32 = AtomicU32::new(0xE4_B4_5C);
static ACCENT_PRESSED: AtomicU32 = AtomicU32::new(0x00C4_9132);
static ACCENT_SOFT: AtomicU32 = AtomicU32::new(0x2A_21_13);

fn pack(color: Color32) -> u32 {
    (color.r() as u32) << 16 | (color.g() as u32) << 8 | color.b() as u32
}

fn unpack(packed: u32) -> Color32 {
    Color32::from_rgb((packed >> 16) as u8, (packed >> 8) as u8, packed as u8)
}

fn active() -> &'static Palette {
    &PALETTES[ACTIVE.load(Ordering::Relaxed).min(PALETTES.len() - 1)]
}

/// The active player layout is a skin for the whole ecosystem, not just
/// the bar: menus, popups, panels, OSDs, modals and the gallery follow
/// its design language. Settings is the one exception — while it is open
/// `PLAIN` is set and every getter below returns the plain theme values,
/// so the settings window (and its layout cards) never restyles itself.
static LAYOUT: AtomicUsize = AtomicUsize::new(0);
static PLAIN: AtomicBool = AtomicBool::new(false);

pub fn set_layout(layout: PlayerLayout) {
    let index = PlayerLayout::ALL
        .iter()
        .position(|candidate| *candidate == layout)
        .unwrap_or(0);
    LAYOUT.store(index, Ordering::Relaxed);
}

pub fn set_plain(plain: bool) {
    PLAIN.store(plain, Ordering::Relaxed);
}

fn plain() -> bool {
    PLAIN.load(Ordering::Relaxed)
}

fn layout() -> PlayerLayout {
    PlayerLayout::ALL[LAYOUT
        .load(Ordering::Relaxed)
        .min(PlayerLayout::ALL.len() - 1)]
}

/// Design tokens one layout family imposes on shared surfaces.
#[derive(Clone, Copy)]
pub struct Skin {
    /// Corner radius for menus, panels and modals.
    pub radius: f32,
    /// Cap on translucent panel fills (Glass stays translucent).
    pub panel_cap: u8,
    /// Fill alpha for popup/menu frames.
    pub menu_alpha: u8,
    /// Monospace everywhere (Omarchy).
    pub mono: bool,
    pub font_scale: f32,
    pub border_width: f32,
    pub shadow_alpha: u8,
    pub shadow_blur: u8,
    pub menu_margin: i8,
    /// Palette-locked Tokyo Night colours (Omarchy).
    pub omarchy: bool,
    /// Real backdrop blur (frosted glass) on panels and menus.
    pub frost: bool,
}

const CLASSIC_SKIN: Skin = Skin {
    radius: 10.0,
    panel_cap: 255,
    menu_alpha: 255,
    mono: false,
    font_scale: 1.0,
    border_width: 1.0,
    shadow_alpha: 170,
    shadow_blur: 28,
    menu_margin: 6,
    omarchy: false,
    frost: false,
};

pub fn skin() -> Skin {
    if plain() {
        return CLASSIC_SKIN;
    }
    match layout() {
        PlayerLayout::Classic | PlayerLayout::Chapters | PlayerLayout::TopDeck => CLASSIC_SKIN,
        PlayerLayout::Island | PlayerLayout::CenterCluster | PlayerLayout::Ambient => Skin {
            radius: 18.0,
            panel_cap: 238,
            menu_alpha: 242,
            ..CLASSIC_SKIN
        },
        PlayerLayout::Cinema => Skin {
            panel_cap: 225,
            menu_alpha: 238,
            ..CLASSIC_SKIN
        },
        PlayerLayout::Rail | PlayerLayout::Vertical => Skin {
            radius: 12.0,
            panel_cap: 242,
            menu_alpha: 246,
            ..CLASSIC_SKIN
        },
        PlayerLayout::MiniCard => Skin {
            radius: 16.0,
            panel_cap: 242,
            menu_alpha: 242,
            ..CLASSIC_SKIN
        },
        PlayerLayout::Glass => Skin {
            radius: 16.0,
            panel_cap: 185,
            menu_alpha: 208,
            shadow_alpha: 120,
            shadow_blur: 36,
            frost: true,
            ..CLASSIC_SKIN
        },
        PlayerLayout::Macos => Skin {
            radius: 12.0,
            panel_cap: 210,
            menu_alpha: 225,
            frost: true,
            ..CLASSIC_SKIN
        },
        PlayerLayout::Fluent => Skin {
            radius: 8.0,
            panel_cap: 242,
            menu_alpha: 246,
            ..CLASSIC_SKIN
        },
        PlayerLayout::Tv => Skin {
            radius: 16.0,
            font_scale: 1.18,
            menu_margin: 10,
            ..CLASSIC_SKIN
        },
        PlayerLayout::Omarchy => Skin {
            radius: 0.0,
            mono: true,
            shadow_alpha: 90,
            shadow_blur: 8,
            menu_margin: 4,
            omarchy: true,
            ..CLASSIC_SKIN
        },
    }
}

/// Tokyo Night (Day in light) colour for one palette slot, Omarchy only.
/// Tertiary/danger/accent are darkened/lightened from stock Tokyo Night
/// where the stock values fall under 4.5:1 for small text on the panel.
fn omarchy_color(slot: &str) -> Color32 {
    omarchy_color_for(active().light, slot)
}

fn omarchy_color_for(light: bool, slot: &str) -> Color32 {
    if light {
        match slot {
            "background" | "surface" => rgb(225, 226, 231),
            "raised" => rgb(213, 214, 219),
            "sunken" => rgb(208, 213, 227),
            "foreground" => rgb(52, 59, 88),
            "secondary" => rgb(76, 80, 94),
            "tertiary" => rgb(80, 88, 120),
            "hairline" => rgb(168, 174, 203),
            "hairline_strong" => rgb(140, 149, 184),
            "accent" => rgb(24, 88, 190),
            "accent_hover" => rgb(20, 76, 168),
            "accent_pressed" => rgb(16, 64, 142),
            "accent_soft" => rgb(210, 222, 246),
            "danger" => rgb(170, 20, 60),
            "danger_soft" => rgb(250, 220, 230),
            _ => rgb(52, 59, 88),
        }
    } else {
        match slot {
            "background" | "surface" => rgb(26, 27, 38),
            "raised" => rgb(36, 40, 59),
            "sunken" => rgb(22, 22, 30),
            "foreground" => rgb(169, 177, 214),
            "secondary" => rgb(148, 157, 196),
            "tertiary" => rgb(140, 149, 182),
            "hairline" => rgb(65, 72, 104),
            "hairline_strong" => rgb(86, 95, 137),
            "accent" => rgb(122, 162, 247),
            "accent_hover" => rgb(143, 178, 249),
            "accent_pressed" => rgb(107, 144, 224),
            "accent_soft" => rgb(36, 40, 59),
            "danger" => rgb(247, 118, 142),
            "danger_soft" => rgb(59, 36, 48),
            _ => rgb(169, 177, 214),
        }
    }
}

fn slot(name: &str, palette_value: Color32) -> Color32 {
    if skin().omarchy {
        omarchy_color(name)
    } else {
        palette_value
    }
}

/// Corner radius for shared surfaces under the active skin.
pub fn radius() -> f32 {
    skin().radius
}

pub fn radius_sm() -> f32 {
    skin().radius * 0.6
}

pub fn radius_lg() -> f32 {
    skin().radius * 1.4
}

/// Select the palette and optional custom accent; `apply` must follow.
pub fn set_theme(theme: Theme, appearance: Appearance, custom_accent: Option<&str>) {
    let index = PALETTES
        .iter()
        .position(|palette| palette.theme == theme && palette.light == appearance.is_light())
        .unwrap_or(0);
    let palette = &PALETTES[index];
    let (accent, hover, pressed, soft) =
        resolve_accents(palette, custom_accent.and_then(parse_hex));
    ACCENT.store(pack(accent), Ordering::Relaxed);
    ACCENT_HOVER.store(pack(hover), Ordering::Relaxed);
    ACCENT_PRESSED.store(pack(pressed), Ordering::Relaxed);
    ACCENT_SOFT.store(pack(soft), Ordering::Relaxed);
    ACTIVE.store(index, Ordering::Relaxed);
}

/// The palette a theme family uses in one appearance, for previews.
pub fn palette_for(theme: Theme, appearance: Appearance) -> &'static Palette {
    PALETTES
        .iter()
        .find(|palette| palette.theme == theme && palette.light == appearance.is_light())
        .unwrap_or(&PALETTES[0])
}

pub fn parse_hex(value: &str) -> Option<Color32> {
    Color32::from_hex(value.trim()).ok()
}

pub(crate) fn mix(from: Color32, to: Color32, amount: f32) -> Color32 {
    let blend = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
    Color32::from_rgb(
        blend(from.r(), to.r()),
        blend(from.g(), to.g()),
        blend(from.b(), to.b()),
    )
}

/// A custom accent must stay readable on both the window and raised surfaces.
fn readable_on(palette: &Palette, color: Color32) -> Color32 {
    let mut color = color;
    for _ in 0..=32 {
        if contrast(color, palette.background) >= 4.5 && contrast(color, palette.surface) >= 4.5 {
            break;
        }
        let toward = if palette.light {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        color = mix(color, toward, 0.08);
    }
    color
}

/// Accent, hover, pressed and soft for a palette, deriving all four from a
/// custom accent when one is set. Pure, so it is testable without the
/// global theme state the getters read.
fn resolve_accents(
    palette: &Palette,
    custom: Option<Color32>,
) -> (Color32, Color32, Color32, Color32) {
    match custom {
        Some(color) => {
            let accent = readable_on(palette, color);
            let (hover_toward, pressed_toward) = if palette.light {
                (Color32::BLACK, Color32::WHITE)
            } else {
                (Color32::WHITE, Color32::BLACK)
            };
            (
                accent,
                mix(accent, hover_toward, 0.12),
                mix(accent, pressed_toward, 0.12),
                mix(accent, palette.background, 0.85),
            )
        }
        None => (
            palette.accent,
            palette.accent_hover,
            palette.accent_pressed,
            palette.accent_soft,
        ),
    }
}

/// Window background and default letterbox.
pub fn background() -> Color32 {
    slot("background", active().background)
}

/// Surfaces that sit above the video: menus, tooltips, panels.
pub fn surface() -> Color32 {
    slot("surface", active().surface)
}

pub fn raised() -> Color32 {
    slot("raised", active().raised)
}

pub fn sunken() -> Color32 {
    slot("sunken", active().sunken)
}

pub fn foreground() -> Color32 {
    slot("foreground", active().foreground)
}

pub fn secondary() -> Color32 {
    slot("secondary", active().secondary)
}

pub fn tertiary() -> Color32 {
    slot("tertiary", active().tertiary)
}

pub fn hairline() -> Color32 {
    slot("hairline", active().hairline)
}

pub fn hairline_strong() -> Color32 {
    slot("hairline_strong", active().hairline_strong)
}

/// The only chromatic colour in the interface: state, playhead, focus.
/// Resolved (including custom-accent lightening) in `set_theme`.
pub fn accent() -> Color32 {
    slot("accent", unpack(ACCENT.load(Ordering::Relaxed)))
}

pub fn accent_hover() -> Color32 {
    slot("accent_hover", unpack(ACCENT_HOVER.load(Ordering::Relaxed)))
}

pub fn accent_pressed() -> Color32 {
    slot(
        "accent_pressed",
        unpack(ACCENT_PRESSED.load(Ordering::Relaxed)),
    )
}

pub fn accent_soft() -> Color32 {
    slot("accent_soft", unpack(ACCENT_SOFT.load(Ordering::Relaxed)))
}

/// Errors and destructive actions only.
pub fn danger() -> Color32 {
    slot("danger", active().danger)
}

pub fn danger_soft() -> Color32 {
    slot("danger_soft", active().danger_soft)
}

pub fn is_light() -> bool {
    active().light
}

/// Text/icon colour for chrome painted directly over the picture (no panel
/// behind it). The scrim under it is dark in dark mode and light in light
/// mode, so this follows the palette foreground either way.
pub fn on_video() -> Color32 {
    foreground()
}

/// Text painted over the picture where the scrim is too weak at that
/// height to carry dark glyphs in light appearance (TV title/meta):
/// always near-white, leanback-style.
pub fn on_scrim() -> Color32 {
    if active().light && !skin().omarchy {
        Color32::from_rgb(245, 247, 250)
    } else {
        foreground()
    }
}

/// Translucent panel fill for floating chrome (island, glass, macOS,
/// fluent, mini, ambient): surface with alpha so the picture
/// stays present underneath without a backdrop blur egui cannot do.
pub fn panel_alpha(alpha: u8) -> Color32 {
    let c = surface();
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha.min(skin().panel_cap))
}

/// Whether the active skin frosts its surfaces with real backdrop blur.
pub fn frosted() -> bool {
    skin().frost
}

/// Paint real backdrop blur over `rect` when the skin frosts and a video
/// session is sampling. Returns false when the caller should rely on its
/// translucent fill alone (other skins, no video, GL failure). The fill
/// stays underneath either way as the fallback.
pub fn frost(painter: &Painter, rect: Rect, radius: f32, opacity: f32, feather_top: f32) -> bool {
    match frost_shape(rect, radius, opacity, feather_top) {
        Some(callback) => {
            painter.add(callback);
            true
        }
        None => false,
    }
}

/// The frost callback for one surface, for callers that must reserve a
/// paint slot before the surface rect is known (popup contents).
pub fn frost_shape(
    rect: Rect,
    radius: f32,
    opacity: f32,
    feather_top: f32,
) -> Option<egui::PaintCallback> {
    if !frosted() || opacity <= 0.01 {
        return None;
    }
    let c = surface();
    // Tint strength: enough surface colour for text contrast in both
    // appearances, light enough that the picture stays present.
    let tint_mix = frost_tint_mix(active().light);
    crate::render::frost_callback(
        rect,
        radius,
        [c.r(), c.g(), c.b()],
        tint_mix,
        opacity,
        feather_top,
    )
}

/// Tint strength over blurred video. Sized for the worst frame (pure
/// white behind a dark panel, pure black behind a light one) so
/// foreground text keeps 4.5:1 and secondary stays legible; the old
/// 0.68/0.80 mixes washed menu rows out over bright scenes.
fn frost_tint_mix(_light: bool) -> f32 {
    0.92
}

/// Hover wash that works on both appearances (white on dark, black on light).
pub fn hover_wash() -> Color32 {
    if skin().omarchy {
        let c = omarchy_color("accent");
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 28)
    } else if active().light {
        Color32::from_black_alpha(18)
    } else {
        Color32::from_white_alpha(24)
    }
}

/// Hairline over the picture / on translucent panels.
pub fn edge() -> Color32 {
    if skin().omarchy {
        omarchy_color("hairline")
    } else if active().light {
        Color32::from_black_alpha(44)
    } else {
        Color32::from_white_alpha(40)
    }
}

/// Shadow colour for chrome floating over the picture. Always black (a
/// light panel over video still casts a dark shadow), softer in light
/// appearance where the panel itself is bright. `strength` scales the
/// base alpha: 1.0 for a floating panel, less for a flush band's edge.
pub fn shadow_color(opacity: f32, strength: f32) -> Color32 {
    let base = if is_light() { 64.0 } else { 128.0 };
    let alpha = base * strength.clamp(0.0, 1.0) * opacity.clamp(0.0, 1.0);
    Color32::from_black_alpha(alpha.round() as u8)
}

/// Soft drop shadow under a floating panel, matching its corner radius.
/// egui tessellates a real blurred penumbra (`RectShape::blur_width`), so
/// this is one shape with a smooth falloff — never stack translucent
/// rects to fake it, their edges band visibly over video. Draw before
/// the panel fill; the opaque centre hides under the panel.
pub fn soft_shadow(painter: &Painter, rect: Rect, radius: f32, opacity: f32) {
    if opacity <= 0.01 {
        return;
    }
    let skin = skin();
    let alpha = f32::from(skin.shadow_alpha)
        * if is_light() && !skin.omarchy {
            0.45
        } else {
            1.0
        }
        * opacity.clamp(0.0, 1.0);
    let shadow = Shadow {
        offset: [0, if skin.omarchy { 2 } else { 7 }],
        blur: skin.shadow_blur,
        spread: 0,
        color: Color32::from_black_alpha(alpha.round() as u8),
    };
    painter.add(shadow.as_shape(rect, radius));
}

/// Vertex-colour gradient strip: the smooth way to feather an edge or
/// glow along one. `stops` are `(position 0..=1, colour)` ordered
/// top-to-bottom when `vertical`, left-to-right otherwise; colours are
/// used as given, so callers apply their own opacity fade. Interpolating
/// premultiplied vertex colours gives a true gradient with no banding,
/// unlike layered translucent rects.
pub fn fade_strip(painter: &Painter, rect: Rect, vertical: bool, stops: &[(f32, Color32)]) {
    if stops.len() < 2 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    painter.add(Shape::mesh(fade_mesh(rect, vertical, stops)));
}

fn fade_mesh(rect: Rect, vertical: bool, stops: &[(f32, Color32)]) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    for &(t, color) in stops {
        let t = t.clamp(0.0, 1.0);
        let (a, b) = if vertical {
            let y = rect.top() + rect.height() * t;
            (pos2(rect.left(), y), pos2(rect.right(), y))
        } else {
            let x = rect.left() + rect.width() * t;
            (pos2(x, rect.top()), pos2(x, rect.bottom()))
        };
        for pos in [a, b] {
            mesh.vertices.push(egui::epaint::Vertex {
                pos,
                uv: egui::epaint::WHITE_UV,
                color,
            });
        }
    }
    for row in 0..stops.len() - 1 {
        let i = (row * 2) as u32;
        mesh.indices
            .extend_from_slice(&[i, i + 1, i + 2, i + 1, i + 3, i + 2]);
    }
    mesh
}

pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_5: f32 = 24.0;
pub const SPACE_6: f32 = 32.0;

pub const RADIUS_SM: u8 = 6;
pub const RADIUS_MD: u8 = 8;
pub const RADIUS_LG: u8 = 10;
pub const RADIUS_XL: u8 = 12;

/// The mark keeps the Cerium identity on every theme.
pub const BRAND_PAPER: Color32 = rgb(242, 240, 234);
pub const BRAND_AMBER: Color32 = rgb(217, 164, 65);

/// Brand mark colours for the current appearance: the paper arc and
/// amber tick are near-invisible on a light background, so light mode
/// uses the foreground/accent pair instead.
pub fn brand_arc() -> Color32 {
    brand_arc_for(is_light())
}

pub fn brand_tick() -> Color32 {
    if is_light() {
        accent()
    } else {
        BRAND_AMBER
    }
}

fn brand_arc_for(light: bool) -> Color32 {
    if light {
        // Foreground of the active palette; the caller is never in the
        // Omarchy skin on the welcome/About surfaces that draw the mark,
        // and foreground() already resolves that slot when it is.
        foreground()
    } else {
        BRAND_PAPER
    }
}

/// Seconds. Fast is hover/press feedback; base is a panel or toast.
pub const MOTION_FAST: f32 = 0.1;
pub const MOTION_BASE: f32 = 0.18;

const SANS: &str = "cerium-sans";
const SEMIBOLD: &str = "cerium-semibold";
const DISPLAY: &str = "cerium-display";
const MONO: &str = "cerium-mono";
const PERSIAN: &str = "cerium-persian";
const PERSIAN_SEMIBOLD: &str = "cerium-persian-semibold";

pub fn sans(size: f32) -> FontId {
    let skin = skin();
    if skin.mono {
        FontId::new(size * 0.96 * skin.font_scale, FontFamily::Name(MONO.into()))
    } else {
        FontId::new(size * skin.font_scale, FontFamily::Proportional)
    }
}

pub fn semibold(size: f32) -> FontId {
    let skin = skin();
    if skin.mono {
        FontId::new(size * 0.96 * skin.font_scale, FontFamily::Name(MONO.into()))
    } else {
        FontId::new(size * skin.font_scale, FontFamily::Name(SEMIBOLD.into()))
    }
}

pub fn display(size: f32) -> FontId {
    FontId::new(size * skin().font_scale, FontFamily::Name(DISPLAY.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size * skin().font_scale, FontFamily::Name(MONO.into()))
}

const SANS_REGULAR: &[u8] = include_bytes!("../../assets/fonts/InstrumentSans-Regular.otf");
const SANS_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/InstrumentSans-SemiBold.otf");
const PERSIAN_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Vazirmatn-Regular.ttf");
const PERSIAN_SEMIBOLD_BYTES: &[u8] = include_bytes!("../../assets/fonts/Vazirmatn-SemiBold.ttf");
const MONO_REGULAR: &[u8] = include_bytes!("../../assets/fonts/IBMPlexMono-Regular.ttf");

fn font(bytes: &'static [u8]) -> Arc<FontData> {
    Arc::new(FontData::from_static(bytes))
}

/// Bundled Instrument Sans, Vazirmatn for Persian and IBM Plex Mono. Missing
/// glyphs fall back to egui's bundled Noto/Ubuntu faces.
fn font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(SANS.into(), font(SANS_REGULAR));
    fonts
        .font_data
        .insert("cerium-sans-semibold".into(), font(SANS_SEMIBOLD));
    fonts
        .font_data
        .insert(PERSIAN.into(), font(PERSIAN_REGULAR));
    fonts
        .font_data
        .insert(PERSIAN_SEMIBOLD.into(), font(PERSIAN_SEMIBOLD_BYTES));
    fonts.font_data.insert(MONO.into(), font(MONO_REGULAR));

    // egui's bundled faces stay as the tail fallback for missing glyphs;
    // every family is built explicitly rather than by index assignment, so
    // a change in egui's defaults cannot panic or silently reorder ours.
    let bundled = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let chain = |head: &[&str]| -> Vec<String> {
        head.iter()
            .map(|name| name.to_string())
            .chain(bundled.iter().cloned())
            .collect()
    };
    fonts
        .families
        .insert(FontFamily::Proportional, chain(&[SANS, PERSIAN]));
    for family in [SEMIBOLD, DISPLAY] {
        fonts.families.insert(
            FontFamily::Name(family.into()),
            chain(&["cerium-sans-semibold", PERSIAN_SEMIBOLD, SANS, PERSIAN]),
        );
    }
    fonts
        .families
        .insert(FontFamily::Name(MONO.into()), chain(&[MONO, SANS, PERSIAN]));
    fonts
        .families
        .insert(FontFamily::Monospace, chain(&[MONO, PERSIAN]));
    fonts
}

/// Called once, before the first frame.
pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(font_definitions());
}

pub fn apply(ctx: &egui::Context) {
    let mut visuals = if is_light() {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    let skin = skin();
    visuals.window_fill = if skin.menu_alpha < 255 {
        panel_alpha(skin.menu_alpha)
    } else {
        surface()
    };
    visuals.panel_fill = background();
    visuals.extreme_bg_color = sunken();
    visuals.override_text_color = Some(foreground());
    visuals.weak_text_color = Some(secondary());
    visuals.selection.bg_fill = accent_soft();
    visuals.selection.stroke = Stroke::new(1.0, accent());
    visuals.window_stroke = Stroke::new(skin.border_width, hairline());
    visuals.menu_corner_radius = egui::CornerRadius::same(skin.radius.round() as u8);
    visuals.window_corner_radius = egui::CornerRadius::same(skin.radius.round() as u8);
    visuals.popup_shadow = Shadow {
        offset: [0, if skin.omarchy { 2 } else { 10 }],
        blur: skin.shadow_blur,
        spread: 0,
        color: Color32::from_black_alpha(if is_light() && !skin.omarchy {
            70
        } else {
            skin.shadow_alpha
        }),
    };
    let widget_radius = egui::CornerRadius::same(radius_sm().round() as u8);
    visuals.widgets.inactive.corner_radius = widget_radius;
    visuals.widgets.hovered.corner_radius = widget_radius;
    visuals.widgets.active.corner_radius = widget_radius;
    visuals.widgets.open.corner_radius = widget_radius;
    visuals.widgets.noninteractive.corner_radius = widget_radius;
    visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.bg_fill = raised();
    visuals.widgets.hovered.weak_bg_fill = raised();
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.active.bg_fill = accent_soft();
    visuals.widgets.active.weak_bg_fill = accent_soft();
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, accent());
    visuals.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    // Everything egui would otherwise paint in its stock blue/grey:
    // open combo boxes, hyperlinks, code, warnings, the text cursor.
    visuals.widgets.open.bg_fill = accent_soft();
    visuals.widgets.open.weak_bg_fill = accent_soft();
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, accent());
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
        &mut visuals.widgets.noninteractive,
    ] {
        widget.fg_stroke = Stroke::new(1.0, foreground());
    }
    visuals.hyperlink_color = accent();
    visuals.faint_bg_color = raised();
    visuals.code_bg_color = sunken();
    visuals.text_edit_bg_color = Some(sunken());
    visuals.warn_fg_color = accent();
    visuals.error_fg_color = danger();
    visuals.text_cursor.stroke = Stroke::new(1.5, accent());
    visuals.window_shadow = visuals.popup_shadow;
    visuals.disabled_alpha = 0.55;

    ctx.set_theme(if is_light() {
        egui::ThemePreference::Light
    } else {
        egui::ThemePreference::Dark
    });
    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.spacing.item_spacing = egui::vec2(SPACE_2, SPACE_1 + 2.0);
        style.spacing.menu_margin = Margin::same(skin.menu_margin);
        style.spacing.button_padding = egui::vec2(SPACE_2, SPACE_1);
        // Reserve room for the floating scrollbar so it never paints
        // over right-aligned controls (settings toggles, Reset, combos).
        style.spacing.scroll.floating_allocated_width = 10.0;
        style.spacing.scroll.bar_width = 8.0;
        style.interaction.tooltip_delay = 0.35;
        style.text_styles.insert(TextStyle::Body, sans(13.0));
        style.text_styles.insert(TextStyle::Button, sans(12.5));
        style.text_styles.insert(TextStyle::Small, sans(11.0));
        style.text_styles.insert(TextStyle::Heading, semibold(16.0));
        style.text_styles.insert(TextStyle::Monospace, mono(12.0));
    });
}

fn luminance(color: Color32) -> f32 {
    fn channel(value: u8) -> f32 {
        let value = value as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_palette_is_the_current_cerium_identity() {
        assert_eq!(accent(), Color32::from_hex("#D9A441").unwrap());
        assert_eq!(background(), Color32::from_hex("#0A0B0C").unwrap());
        assert_eq!(foreground(), Color32::from_hex("#F2F0EA").unwrap());
        assert_eq!(surface(), Color32::from_hex("#141517").unwrap());
    }

    #[test]
    fn every_palette_meets_contrast_on_background_and_surface() {
        for palette in PALETTES {
            for (name, color) in [
                ("foreground", palette.foreground),
                ("secondary", palette.secondary),
                ("tertiary", palette.tertiary),
                ("accent", palette.accent),
                ("danger", palette.danger),
            ] {
                assert!(
                    contrast(color, palette.background) >= 4.5,
                    "{} {name} on background is {:.2}",
                    palette.name,
                    contrast(color, palette.background)
                );
                assert!(
                    contrast(color, palette.surface) >= 4.5,
                    "{} {name} on surface is {:.2}",
                    palette.name,
                    contrast(color, palette.surface)
                );
            }
            assert!(contrast(palette.foreground, palette.background) >= 7.0);
            assert!(contrast(palette.foreground, palette.surface) >= 7.0);
            assert!(contrast(palette.accent, palette.accent_soft) >= 4.5);
        }
    }

    #[test]
    fn custom_accent_is_lightened_until_readable() {
        for palette in PALETTES {
            let adjusted = readable_on(&palette, Color32::from_rgb(0, 0, 0));
            assert!(
                contrast(adjusted, palette.background) >= 4.5,
                "{} custom accent on background is {:.2}",
                palette.name,
                contrast(adjusted, palette.background)
            );
            assert!(
                contrast(adjusted, palette.surface) >= 4.5,
                "{} custom accent on surface is {:.2}",
                palette.name,
                contrast(adjusted, palette.surface)
            );
        }
    }

    #[test]
    fn accent_packing_round_trips() {
        for color in [
            Color32::from_rgb(0, 0, 0),
            Color32::from_rgb(255, 255, 255),
            Color32::from_rgb(217, 164, 65),
        ] {
            assert_eq!(unpack(pack(color)), color);
        }
    }

    #[test]
    fn resolved_accents_match_the_palette_without_a_custom_accent() {
        for palette in PALETTES {
            assert_eq!(
                resolve_accents(&palette, None),
                (
                    palette.accent,
                    palette.accent_hover,
                    palette.accent_pressed,
                    palette.accent_soft
                ),
                "{}",
                palette.name
            );
        }
    }

    #[test]
    fn resolved_custom_accent_is_readable_and_derives_its_states() {
        for palette in PALETTES {
            let (accent, hover, pressed, soft) =
                resolve_accents(&palette, Some(Color32::from_rgb(20, 20, 120)));
            assert!(
                contrast(accent, palette.background) >= 4.5,
                "{}",
                palette.name
            );
            assert!(contrast(accent, palette.surface) >= 4.5, "{}", palette.name);
            assert_ne!(hover, accent, "{}", palette.name);
            assert_ne!(pressed, accent, "{}", palette.name);
            assert_ne!(soft, accent, "{}", palette.name);
        }
    }

    #[test]
    fn foreground_on_accent_is_not_used_for_text() {
        assert!(contrast(foreground(), accent()) < 4.5);
        assert!(contrast(background(), accent()) >= 4.5);
    }

    #[test]
    fn every_theme_family_has_dark_and_light_palettes() {
        for theme in Theme::ALL {
            assert!(
                PALETTES.iter().any(|p| p.theme == theme && !p.light),
                "{} dark",
                theme.label()
            );
            assert!(
                PALETTES.iter().any(|p| p.theme == theme && p.light),
                "{} light",
                theme.label()
            );
        }
    }

    #[test]
    fn fade_mesh_spans_the_rect_with_one_quad_per_stop_pair() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), egui::vec2(100.0, 40.0));
        let stops = [
            (0.0, Color32::TRANSPARENT),
            (0.5, Color32::from_black_alpha(60)),
            (1.0, Color32::from_black_alpha(120)),
        ];
        let mesh = fade_mesh(rect, true, &stops);
        assert_eq!(mesh.vertices.len(), 6);
        assert_eq!(mesh.indices.len(), 12);
        assert_eq!(mesh.vertices[0].pos, pos2(10.0, 20.0));
        assert_eq!(mesh.vertices[5].pos, pos2(110.0, 60.0));
        let sideways = fade_mesh(rect, false, &stops);
        assert_eq!(sideways.vertices[0].pos, pos2(10.0, 20.0));
        assert_eq!(sideways.vertices[5].pos, pos2(110.0, 60.0));
    }

    #[test]
    fn shadow_colour_scales_with_opacity_and_strength() {
        assert_eq!(shadow_color(0.0, 1.0).a(), 0);
        assert!(shadow_color(1.0, 1.0).a() > shadow_color(1.0, 0.5).a());
        assert!(shadow_color(1.0, 0.5).a() > shadow_color(0.5, 0.5).a());
    }

    #[test]
    fn omarchy_slots_meet_contrast_in_both_appearances() {
        for light in [false, true] {
            for background in ["background", "surface", "raised"] {
                for slot in ["foreground", "secondary", "tertiary", "accent", "danger"] {
                    let ratio = contrast(
                        omarchy_color_for(light, slot),
                        omarchy_color_for(light, background),
                    );
                    assert!(
                        ratio >= 4.5,
                        "omarchy light={light} {slot} on {background} is {ratio:.2}"
                    );
                }
            }
        }
    }

    #[test]
    fn frost_tint_keeps_secondary_readable_over_worst_case_video() {
        for palette in PALETTES {
            // Blurred pure white behind dark glass, pure black behind light.
            let behind = if palette.light {
                Color32::BLACK
            } else {
                Color32::WHITE
            };
            let tinted = mix(behind, palette.surface, frost_tint_mix(palette.light));
            assert!(
                contrast(palette.secondary, tinted) >= 3.5,
                "{} secondary over frost is {:.2}",
                palette.name,
                contrast(palette.secondary, tinted)
            );
            assert!(
                contrast(palette.foreground, tinted) >= 4.5,
                "{}",
                palette.name
            );
        }
    }

    #[test]
    fn persian_uses_vazirmatn_after_the_latin_face() {
        let fonts = font_definitions();
        assert!(fonts.font_data.contains_key(PERSIAN));
        assert!(fonts.font_data.contains_key(PERSIAN_SEMIBOLD));
        let first = |family: FontFamily| fonts.families.get(&family).unwrap()[..2].to_vec();
        assert_eq!(first(FontFamily::Proportional), [SANS, PERSIAN]);
        assert_eq!(
            first(FontFamily::Name(SEMIBOLD.into())),
            ["cerium-sans-semibold", PERSIAN_SEMIBOLD]
        );
        assert_eq!(
            first(FontFamily::Name(DISPLAY.into())),
            ["cerium-sans-semibold", PERSIAN_SEMIBOLD]
        );
        assert_eq!(first(FontFamily::Monospace), [MONO, PERSIAN]);
        assert_eq!(
            fonts.families.get(&FontFamily::Name(MONO.into())).unwrap()[..3],
            [MONO, SANS, PERSIAN]
        );
    }
}
