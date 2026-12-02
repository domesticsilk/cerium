use std::path::{Path, PathBuf};

use crate::settings::ShaderPreset;

pub struct ShaderFile {
    pub name: &'static str,
    pub source: &'static str,
}

macro_rules! shader {
    ($name:literal) => {
        ShaderFile {
            name: $name,
            source: include_str!(concat!("../assets/shaders/", $name)),
        }
    };
}

pub const FILES: &[ShaderFile] = &[
    shader!("Anime4K_Clamp_Highlights.glsl"),
    shader!("Anime4K_Restore_CNN_L.glsl"),
    shader!("Anime4K_Upscale_CNN_x2_L.glsl"),
    shader!("Anime4K_AutoDownscalePre_x2.glsl"),
    shader!("Anime4K_AutoDownscalePre_x4.glsl"),
    shader!("Anime4K_Restore_CNN_VL.glsl"),
    shader!("Anime4K_Upscale_CNN_x2_VL.glsl"),
    shader!("Anime4K_Upscale_CNN_x2_M.glsl"),
    shader!("Anime4K-Ultra.glsl"),
    shader!("FSRCNNX_x2_16-0-4-1_anime_mild.glsl"),
    shader!("FSRCNNX_x2_8-0-4-1_LineArt.glsl"),
    shader!("KrigBilateral.glsl"),
    shader!("SSimSuperRes.glsl"),
    shader!("SSimDownscaler.glsl"),
    shader!("adaptive-sharpen-anime-SD.glsl"),
    shader!("adaptive-sharpen-anime-720p.glsl"),
    shader!("adaptive-sharpen-anime-1080p.glsl"),
    shader!("adaptive-sharpen-anime-4K.glsl"),
    shader!("Anime4K_Restore_CNN_Soft_S.glsl"),
    shader!("Anime-Line-Thinner-SD.glsl"),
    shader!("Anime-Line-Thinner-HD.glsl"),
    shader!("Anime-Line-Thinner-FHD.glsl"),
    shader!("Anime-Line-Thinner-4K.glsl"),
];

const ANIME4K_FAST: &[&str] = &[
    "Anime4K_Clamp_Highlights.glsl",
    "Anime4K_Restore_CNN_L.glsl",
    "Anime4K_Upscale_CNN_x2_L.glsl",
    "Anime4K_AutoDownscalePre_x2.glsl",
    "Anime4K_AutoDownscalePre_x4.glsl",
    "Anime4K_Upscale_CNN_x2_L.glsl",
];

const ANIME4K_HQ: &[&str] = &[
    "Anime4K_Clamp_Highlights.glsl",
    "Anime4K_Restore_CNN_VL.glsl",
    "Anime4K_Upscale_CNN_x2_VL.glsl",
    "Anime4K_AutoDownscalePre_x2.glsl",
    "Anime4K_AutoDownscalePre_x4.glsl",
    "Anime4K_Upscale_CNN_x2_M.glsl",
];

const ANIME4K_ULTRA: &[&str] = &["Anime4K-Ultra.glsl"];

const FSRCNNX_SD: &[&str] = &[
    "FSRCNNX_x2_16-0-4-1_anime_mild.glsl",
    "KrigBilateral.glsl",
    "SSimSuperRes.glsl",
    "SSimDownscaler.glsl",
    "adaptive-sharpen-anime-SD.glsl",
    "Anime4K_Restore_CNN_Soft_S.glsl",
    "Anime-Line-Thinner-SD.glsl",
];

const FSRCNNX_HD: &[&str] = &[
    "FSRCNNX_x2_8-0-4-1_LineArt.glsl",
    "KrigBilateral.glsl",
    "SSimSuperRes.glsl",
    "SSimDownscaler.glsl",
    "adaptive-sharpen-anime-720p.glsl",
    "Anime4K_Restore_CNN_Soft_S.glsl",
    "Anime-Line-Thinner-HD.glsl",
];

const FSRCNNX_FHD: &[&str] = &[
    "FSRCNNX_x2_8-0-4-1_LineArt.glsl",
    "KrigBilateral.glsl",
    "SSimSuperRes.glsl",
    "SSimDownscaler.glsl",
    "adaptive-sharpen-anime-1080p.glsl",
    "Anime4K_Restore_CNN_Soft_S.glsl",
    "Anime-Line-Thinner-FHD.glsl",
];

const FSRCNNX_UHD: &[&str] = &[
    "SSimDownscaler.glsl",
    "adaptive-sharpen-anime-4K.glsl",
    "Anime4K_Restore_CNN_Soft_S.glsl",
    "Anime-Line-Thinner-4K.glsl",
];

/// Shader files for a preset, in mpv order. A zero height means audio-only.
pub fn chain(preset: ShaderPreset, height: u32) -> &'static [&'static str] {
    if height == 0 {
        return &[];
    }
    match preset {
        ShaderPreset::Off => &[],
        ShaderPreset::Anime4kFast => ANIME4K_FAST,
        ShaderPreset::Anime4kHq => ANIME4K_HQ,
        ShaderPreset::Anime4kUltra => ANIME4K_ULTRA,
        ShaderPreset::Fsrcnnx => match height {
            0..=576 => FSRCNNX_SD,
            577..=720 => FSRCNNX_HD,
            721..=1080 => FSRCNNX_FHD,
            _ => FSRCNNX_UHD,
        },
    }
}

pub fn paths(preset: ShaderPreset, height: u32) -> Result<Vec<String>, String> {
    paths_in(&shader_dir(), preset, height)
}

fn shader_dir() -> PathBuf {
    crate::settings::store::state_home()
        .join("cerium")
        .join("shaders")
}

fn paths_in(dir: &Path, preset: ShaderPreset, height: u32) -> Result<Vec<String>, String> {
    let chain = chain(preset, height);
    if chain.is_empty() {
        return Ok(Vec::new());
    }
    materialize_in(dir)?;
    Ok(chain
        .iter()
        .map(|name| dir.join(name).to_string_lossy().into_owned())
        .collect())
}

fn materialize_in(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for file in FILES {
        let path = dir.join(file.name);
        if std::fs::read_to_string(&path).ok().as_deref() == Some(file.source) {
            continue;
        }
        std::fs::write(&path, file.source)
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_picks_the_height_tier() {
        assert!(chain(ShaderPreset::Off, 1080).is_empty());
        assert!(chain(ShaderPreset::Fsrcnnx, 0).is_empty());
        assert_eq!(
            chain(ShaderPreset::Fsrcnnx, 480).first(),
            Some(&"FSRCNNX_x2_16-0-4-1_anime_mild.glsl")
        );
        assert_eq!(
            chain(ShaderPreset::Fsrcnnx, 720).first(),
            Some(&"FSRCNNX_x2_8-0-4-1_LineArt.glsl")
        );
        assert_eq!(
            chain(ShaderPreset::Fsrcnnx, 1080).first(),
            Some(&"FSRCNNX_x2_8-0-4-1_LineArt.glsl")
        );
        assert_eq!(
            chain(ShaderPreset::Fsrcnnx, 2160).first(),
            Some(&"SSimDownscaler.glsl")
        );
    }

    #[test]
    fn every_chain_file_is_embedded() {
        for preset in ShaderPreset::ALL {
            for height in [480, 720, 1080, 2160] {
                for name in chain(preset, height) {
                    assert!(
                        FILES.iter().any(|file| file.name == *name),
                        "{name} is missing from FILES"
                    );
                }
            }
        }
    }

    #[test]
    fn materialize_writes_every_file() {
        let dir = tempfile::tempdir().unwrap();
        let shaders = dir.path().join("shaders");
        materialize_in(&shaders).unwrap();
        for file in FILES {
            let written = std::fs::read_to_string(shaders.join(file.name)).unwrap();
            assert_eq!(written, file.source, "{}", file.name);
        }
        materialize_in(&shaders).unwrap();
    }

    #[test]
    fn paths_are_absolute_and_ordered() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(&dir.path().join("shaders"), ShaderPreset::Anime4kFast, 1080).unwrap();
        assert_eq!(paths.len(), 6);
        assert!(paths[0].ends_with("Anime4K_Clamp_Highlights.glsl"));
        assert!(paths[1].ends_with("Anime4K_Restore_CNN_L.glsl"));
    }
}
