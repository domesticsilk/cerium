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
    shader!("cas.glsl"),
];

/// CAS sharpening, appended after the preset chain when enabled.
const CAS: &str = "cas.glsl";

const ANIME4K_FAST: &[&str] = &[
    "Anime4K_Clamp_Highlights.glsl",
    "Anime4K_Restore_CNN_L.glsl",
    "Anime4K_Upscale_CNN_x2_L.glsl",
    "Anime4K_AutoDownscalePre_x2.glsl",
    "Anime4K_AutoDownscalePre_x4.glsl",
    // The second upscale steps down a tier, as in the HQ chain; repeating
    // the heavy L pass here made "Fast" run it twice.
    "Anime4K_Upscale_CNN_x2_M.glsl",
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

/// Shader files for a preset, in mpv order. CAS sharpening appends after
/// the preset chain (it sharpens the upscaled result, at the MAIN hook),
/// and also stands alone when the preset is off. A zero height means
/// audio-only, so no chain at all.
pub fn chain(preset: ShaderPreset, height: u32, sharpen: bool) -> Vec<&'static str> {
    if height == 0 {
        return Vec::new();
    }
    let base: &[&str] = match preset {
        ShaderPreset::Off => &[],
        ShaderPreset::Anime4kFast => ANIME4K_FAST,
        ShaderPreset::Anime4kHq => ANIME4K_HQ,
        ShaderPreset::Anime4kUltra => ANIME4K_ULTRA,
        ShaderPreset::Fsrcnnx => match height {
            0..=576 => FSRCNNX_SD,
            577..=720 => FSRCNNX_HD,
            // 1440p still upscales towards a 4K display, so it keeps the
            // FHD upscaler chain instead of dropping to downscaler-only UHD.
            721..=1440 => FSRCNNX_FHD,
            _ => FSRCNNX_UHD,
        },
    };
    let mut chain = base.to_vec();
    if sharpen {
        chain.push(CAS);
    }
    chain
}

pub fn paths(preset: ShaderPreset, height: u32, sharpen: bool) -> Result<Vec<String>, String> {
    paths_in(&shader_dir(), preset, height, sharpen)
}

fn shader_dir() -> PathBuf {
    crate::settings::store::state_home()
        .join("cerium")
        .join("shaders")
}

fn paths_in(
    dir: &Path,
    preset: ShaderPreset,
    height: u32,
    sharpen: bool,
) -> Result<Vec<String>, String> {
    let chain = chain(preset, height, sharpen);
    if chain.is_empty() {
        return Ok(Vec::new());
    }
    // mpv takes shader paths as strings; a non-UTF-8 state directory would
    // be silently mangled by a lossy conversion, so fail loudly instead.
    if dir.to_str().is_none() {
        return Err(format!(
            "shader directory is not valid UTF-8: {}",
            dir.display()
        ));
    }
    materialize_in(dir, &chain)?;
    Ok(chain
        .iter()
        .map(|name| dir.join(name).to_string_lossy().into_owned())
        .collect())
}

/// Files already verified in this process, keyed by directory, name and
/// source length, so a file load does not re-read every shader from disk.
type MaterializedSet = std::sync::Mutex<std::collections::HashSet<(PathBuf, &'static str, usize)>>;

fn materialized() -> &'static MaterializedSet {
    static DONE: std::sync::OnceLock<MaterializedSet> = std::sync::OnceLock::new();
    DONE.get_or_init(Default::default)
}

fn materialize_in(dir: &Path, names: &[&str]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for name in names {
        let Some(file) = FILES.iter().find(|file| file.name == *name) else {
            continue;
        };
        let path = dir.join(file.name);
        let key = (dir.to_path_buf(), file.name, file.source.len());
        if materialized()
            .lock()
            .map(|done| done.contains(&key))
            .unwrap_or(false)
            && path.is_file()
        {
            continue;
        }
        if std::fs::read_to_string(&path).ok().as_deref() != Some(file.source) {
            write_atomically(&path, file.source)?;
        }
        if let Ok(mut done) = materialized().lock() {
            done.insert(key);
        }
    }
    Ok(())
}

/// Write via a unique sibling temp file and rename, so a concurrent Cerium
/// (or mpv mid-load) never reads a half-written shader.
fn write_atomically(path: &Path, source: &str) -> Result<(), String> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("shader");
    let temporary = parent.join(format!(
        ".{name}.{}-{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let result = std::fs::write(&temporary, source)
        .and_then(|()| std::fs::rename(&temporary, path))
        .map_err(|error| format!("{}: {error}", path.display()));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_picks_the_height_tier() {
        assert!(chain(ShaderPreset::Off, 1080, false).is_empty());
        assert!(chain(ShaderPreset::Fsrcnnx, 0, false).is_empty());
        assert_eq!(
            chain(ShaderPreset::Fsrcnnx, 480, false).first(),
            Some(&"FSRCNNX_x2_16-0-4-1_anime_mild.glsl")
        );
        assert_eq!(
            chain(ShaderPreset::Fsrcnnx, 720, false).first(),
            Some(&"FSRCNNX_x2_8-0-4-1_LineArt.glsl")
        );
        assert_eq!(
            chain(ShaderPreset::Fsrcnnx, 1080, false).first(),
            Some(&"FSRCNNX_x2_8-0-4-1_LineArt.glsl")
        );
        assert_eq!(
            chain(ShaderPreset::Fsrcnnx, 2160, false).first(),
            Some(&"SSimDownscaler.glsl")
        );
        // 1440p keeps the upscaler chain instead of downscaler-only UHD.
        assert_eq!(
            chain(ShaderPreset::Fsrcnnx, 1440, false).first(),
            Some(&"FSRCNNX_x2_8-0-4-1_LineArt.glsl")
        );
        // Fast steps down for the second upscale instead of repeating L.
        assert_eq!(
            chain(ShaderPreset::Anime4kFast, 1080, false).last(),
            Some(&"Anime4K_Upscale_CNN_x2_M.glsl")
        );
    }

    #[test]
    fn cas_appends_after_the_preset_and_stands_alone() {
        // Sharpening composes with a preset instead of replacing it.
        let plain = chain(ShaderPreset::Anime4kFast, 1080, false);
        let sharpened = chain(ShaderPreset::Anime4kFast, 1080, true);
        assert_eq!(sharpened.len(), plain.len() + 1);
        assert_eq!(&sharpened[..plain.len()], plain.as_slice());
        assert_eq!(sharpened.last(), Some(&"cas.glsl"));
        // With no preset it is the whole chain; audio-only gets nothing.
        assert_eq!(chain(ShaderPreset::Off, 1080, true), vec!["cas.glsl"]);
        assert!(chain(ShaderPreset::Off, 0, true).is_empty());
        assert!(chain(ShaderPreset::Anime4kHq, 0, true).is_empty());
    }

    #[test]
    fn every_chain_file_is_embedded() {
        for preset in ShaderPreset::ALL {
            for height in [480, 720, 1080, 2160] {
                for sharpen in [false, true] {
                    for name in chain(preset, height, sharpen) {
                        assert!(
                            FILES.iter().any(|file| file.name == name),
                            "{name} is missing from FILES"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn materialize_writes_every_file() {
        let dir = tempfile::tempdir().unwrap();
        let shaders = dir.path().join("shaders");
        let names: Vec<&str> = FILES.iter().map(|file| file.name).collect();
        materialize_in(&shaders, &names).unwrap();
        for file in FILES {
            let written = std::fs::read_to_string(shaders.join(file.name)).unwrap();
            assert_eq!(written, file.source, "{}", file.name);
        }
        materialize_in(&shaders, &names).unwrap();
        // No temp files are left behind by the atomic writes.
        assert!(std::fs::read_dir(&shaders)
            .unwrap()
            .flatten()
            .all(|entry| !entry.file_name().to_string_lossy().ends_with(".tmp")));
    }

    #[test]
    fn paths_are_absolute_and_ordered() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths_in(
            &dir.path().join("shaders"),
            ShaderPreset::Anime4kFast,
            1080,
            false,
        )
        .unwrap();
        assert_eq!(paths.len(), 6);
        assert!(Path::new(&paths[0]).is_absolute());
        assert!(paths[0].ends_with("Anime4K_Clamp_Highlights.glsl"));
        assert!(paths[1].ends_with("Anime4K_Restore_CNN_L.glsl"));
    }
}
