//! In-app update checks and installation from GitHub releases.

use std::fmt;
use std::io::Read;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const RELEASES_URL: &str = "https://api.github.com/repos/domesticsilk/cerium/releases?per_page=100";
const MAX_RELEASE_JSON_BYTES: u64 = 2 * 1024 * 1024;
const MAX_CHECKSUM_BYTES: u64 = 4096;
const MAX_ASSET_BYTES: u64 = 128 * 1024 * 1024;
/// Cap on the decompressed binary inside the Linux tarball, so a small
/// gzip bomb cannot expand without bound in memory.
#[cfg(target_os = "linux")]
const MAX_BINARY_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text
            .strip_prefix('v')
            .or_else(|| text.strip_prefix('V'))
            .unwrap_or(text);
        let mut parts = text.split('.');
        let major = version_number(parts.next()?)?;
        let minor = version_number(parts.next()?)?;
        let patch = version_number(parts.next()?)?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

fn version_number(part: &str) -> Option<u64> {
    if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

impl fmt::Display for Version {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Platform {
    WindowsX64,
    LinuxX64,
}

fn current_platform() -> Option<Platform> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some(Platform::WindowsX64)
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(Platform::LinuxX64)
    } else {
        None
    }
}

fn installable_asset_names(version: &str, platform: Platform) -> (String, String) {
    let asset = match platform {
        Platform::WindowsX64 => format!("cerium-{version}-windows-x64-setup.exe"),
        Platform::LinuxX64 => format!("cerium-{version}-x86_64-linux-gnu.tar.gz"),
    };
    let checksum = format!("{asset}.sha256");
    (asset, checksum)
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub asset_name: String,
    pub asset_url: String,
    pub checksum_url: String,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallAction {
    /// The executable was replaced in place; restart into the new binary.
    Restart,
    /// The platform installer was started; exit without relaunching the old binary.
    Handoff,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
    },
    Downloading {
        version: String,
        received: u64,
        total: Option<u64>,
    },
    Failed(String),
}

impl UpdateStatus {
    pub fn busy(&self) -> bool {
        matches!(self, Self::Checking | Self::Downloading { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateState {
    pub status: UpdateStatus,
    pub info: Option<UpdateInfo>,
}

impl UpdateState {
    pub fn installable_version(&self) -> Option<&str> {
        if self.status.busy() {
            return None;
        }
        self.info.as_ref().map(|info| info.version.as_str())
    }
}

fn parse_releases(json: &str) -> Result<Vec<Release>, String> {
    serde_json::from_str(json).map_err(|error| format!("Could not read the release list: {error}"))
}

fn select_update(releases: &[Release], current: Version, platform: Platform) -> Option<UpdateInfo> {
    let mut newer: Vec<(Version, &Release)> = releases
        .iter()
        .filter_map(|release| {
            if release.draft {
                return None;
            }
            let version = Version::parse(&release.tag_name)?;
            (version > current).then_some((version, release))
        })
        .collect();
    newer.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    for (version, release) in newer {
        let version = version.to_string();
        let (asset_name, checksum_name) = installable_asset_names(&version, platform);
        let Some(asset) = release.assets.iter().find(|asset| asset.name == asset_name) else {
            continue;
        };
        let Some(checksum) = release
            .assets
            .iter()
            .find(|asset| asset.name == checksum_name)
        else {
            continue;
        };
        return Some(UpdateInfo {
            version,
            asset_name,
            asset_url: asset.browser_download_url.clone(),
            checksum_url: checksum.browser_download_url.clone(),
            size: asset.size,
        });
    }
    None
}

fn sha256_hex(data: &[u8]) -> String {
    use std::fmt::Write as _;

    let digest = Sha256::digest(data);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn expected_sha256(checksum_text: &str) -> Option<String> {
    let token = checksum_text.split_whitespace().next()?;
    if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(token.to_ascii_lowercase())
}

fn verify_checksum(data: &[u8], checksum_text: &str, asset_name: &str) -> Result<(), String> {
    let expected = expected_sha256(checksum_text)
        .ok_or_else(|| "The update checksum file is invalid.".to_string())?;
    // `sha256sum` output names the file; when present it must be this asset,
    // not some other file whose hash happens to be in the release.
    if let Some(named) = checksum_text.split_whitespace().nth(1) {
        let named = named.trim_start_matches('*');
        let named = named.rsplit(['/', '\\']).next().unwrap_or(named);
        if named != asset_name {
            return Err("The update checksum file names a different file.".to_string());
        }
    }
    if sha256_hex(data) == expected {
        Ok(())
    } else {
        Err("The downloaded update did not match its checksum.".to_string())
    }
}

#[cfg(target_os = "linux")]
fn install_linux_archive(archive: &[u8], target: &std::path::Path) -> Result<(), String> {
    use flate2::read::GzDecoder;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;

    let parent = target
        .parent()
        .ok_or_else(|| "Cerium's install folder is unknown.".to_string())?;
    let mut tar = tar::Archive::new(GzDecoder::new(archive));
    let entries = tar
        .entries()
        .map_err(|error| format!("Could not read the update archive: {error}"))?;
    let mut binary = None;
    for entry in entries {
        let mut entry =
            entry.map_err(|error| format!("Could not read the update archive: {error}"))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .map_err(|error| format!("Could not read the update archive: {error}"))?
            .into_owned();
        // Expected layout is `cerium` or `<release-dir>/cerium`; anything
        // deeper, or escaping with `..`, is not the shipped archive.
        let components: Vec<_> = path.components().collect();
        let is_binary = path.file_name().and_then(|name| name.to_str()) == Some("cerium")
            && (1..=2).contains(&components.len())
            && components
                .iter()
                .all(|component| matches!(component, std::path::Component::Normal(_)));
        if !is_binary {
            continue;
        }
        if binary.is_some() {
            return Err("The update archive contains more than one Cerium binary.".to_string());
        }
        if entry.header().size().unwrap_or(u64::MAX) > MAX_BINARY_BYTES {
            return Err("The update archive expands larger than expected.".to_string());
        }
        let mut bytes = Vec::new();
        entry
            .by_ref()
            .take(MAX_BINARY_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("Could not read the update archive: {error}"))?;
        if bytes.len() as u64 > MAX_BINARY_BYTES {
            return Err("The update archive expands larger than expected.".to_string());
        }
        binary = Some(bytes);
    }
    let binary = binary.ok_or_else(|| "The update archive does not contain Cerium.".to_string())?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temp = parent.join(format!(".cerium-update-{}-{stamp}", std::process::id()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|error| format!("Could not write the update next to Cerium: {error}"))?;
        file.write_all(&binary)
            .map_err(|error| format!("Could not write the update: {error}"))?;
        file.sync_all()
            .map_err(|error| format!("Could not finish writing the update: {error}"))?;
        drop(file);
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o755))
            .map_err(|error| format!("Could not mark the update executable: {error}"))?;
        std::fs::rename(&temp, target)
            .map_err(|error| format!("Could not replace Cerium: {error}"))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn http_agent() -> ureq::Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .tls_config(tls)
        .user_agent(format!("Cerium/{}", env!("CARGO_PKG_VERSION")))
        .build();
    config.new_agent()
}

pub fn check_for_update() -> Result<Option<UpdateInfo>, String> {
    let Some(platform) = current_platform() else {
        return Ok(None);
    };
    let agent = http_agent();
    let mut response = agent
        .get(RELEASES_URL)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| format!("Could not reach GitHub: {error}"))?;
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_RELEASE_JSON_BYTES)
        .read_to_string()
        .map_err(|error| format!("Could not read the release list: {error}"))?;
    let releases = parse_releases(&body)?;
    let current = Version::parse(env!("CARGO_PKG_VERSION"))
        .ok_or_else(|| "The current version could not be read.".to_string())?;
    Ok(select_update(&releases, current, platform))
}

fn fetch_checksum(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let mut response = agent
        .get(url)
        .call()
        .map_err(|error| format!("Could not fetch the update checksum: {error}"))?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_CHECKSUM_BYTES)
        .read_to_string()
        .map_err(|error| format!("Could not read the update checksum: {error}"))
}

fn fetch_asset(
    agent: &ureq::Agent,
    info: &UpdateInfo,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<Vec<u8>, String> {
    let mut response = agent
        .get(&info.asset_url)
        .call()
        .map_err(|error| format!("Could not download the update: {error}"))?;
    let total = response.body().content_length().or(info.size);
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(MAX_ASSET_BYTES + 1)
        .reader();
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    let mut last_report = 0u64;
    loop {
        let read = reader
            .read(&mut chunk)
            .map_err(|error| format!("Could not download the update: {error}"))?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read]);
        if bytes.len() as u64 > MAX_ASSET_BYTES {
            return Err("The update is larger than expected.".to_string());
        }
        let received = bytes.len() as u64;
        if received - last_report >= 128 * 1024 {
            last_report = received;
            progress(received, total);
        }
    }
    progress(bytes.len() as u64, total.or(Some(bytes.len() as u64)));
    Ok(bytes)
}

pub fn download_and_install(
    info: &UpdateInfo,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<InstallAction, String> {
    check_install_writable()?;
    let agent = http_agent();
    let checksum_text = fetch_checksum(&agent, &info.checksum_url)?;
    let bytes = fetch_asset(&agent, info, progress)?;
    verify_checksum(&bytes, &checksum_text, &info.asset_name)?;
    install_downloaded(&bytes, info)
}

/// A package-managed or read-only install cannot replace itself; say so
/// before downloading instead of after.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn check_install_writable() -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let target = std::env::current_exe()
        .map_err(|error| format!("Could not find the Cerium executable: {error}"))?;
    let parent = target
        .parent()
        .ok_or_else(|| "Cerium's install folder is unknown.".to_string())?;
    let mode = std::fs::metadata(parent)
        .map(|metadata| metadata.permissions().mode())
        .unwrap_or(0);
    if mode & 0o200 == 0 {
        return Err(format!(
            "Cerium is installed in {}, which is not writable; update it through your package manager instead.",
            parent.display()
        ));
    }
    Ok(())
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
fn check_install_writable() -> Result<(), String> {
    Ok(())
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn install_downloaded(bytes: &[u8], _info: &UpdateInfo) -> Result<InstallAction, String> {
    let target = std::env::current_exe()
        .map_err(|error| format!("Could not find the Cerium executable: {error}"))?;
    install_linux_archive(bytes, &target)?;
    Ok(InstallAction::Restart)
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn install_downloaded(bytes: &[u8], info: &UpdateInfo) -> Result<InstallAction, String> {
    use std::io::Write;
    // A fresh private folder per attempt: a predictable shared temp path
    // could be pre-planted, and a leftover installer from an earlier update
    // must not be the file that runs.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("cerium-update-{}-{stamp}", std::process::id()));
    std::fs::create_dir(&dir).map_err(|error| format!("Could not save the installer: {error}"))?;
    let installer = dir.join(&info.asset_name);
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&installer)
            .map_err(|error| format!("Could not save the installer: {error}"))?;
        file.write_all(bytes)
            .map_err(|error| format!("Could not save the installer: {error}"))?;
        file.sync_all()
            .map_err(|error| format!("Could not save the installer: {error}"))?;
        drop(file);
        std::process::Command::new(&installer)
            .arg("/S")
            .arg("/LAUNCH")
            .arg(format!("/WAITPID={}", std::process::id()))
            .spawn()
            .map_err(|error| format!("Could not start the installer: {error}"))?;
        Ok(InstallAction::Handoff)
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    } else {
        // Best effort: clear folders from earlier updates. The running
        // installer's own folder stays until Windows cleans temp.
        if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if name.to_string_lossy().starts_with("cerium-update-") && entry.path() != dir {
                    let _ = std::fs::remove_dir_all(entry.path());
                }
            }
        }
    }
    result
}

#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "windows", target_arch = "x86_64")
)))]
fn install_downloaded(_bytes: &[u8], _info: &UpdateInfo) -> Result<InstallAction, String> {
    Err("In-app updates are not available on this platform.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    use std::fs;

    fn release(tag: &str, draft: bool, names: &[&str]) -> Release {
        Release {
            tag_name: tag.to_string(),
            draft,
            assets: names
                .iter()
                .map(|name| ReleaseAsset {
                    name: (*name).to_string(),
                    browser_download_url: format!("https://example.test/{name}"),
                    size: Some(10),
                })
                .collect(),
        }
    }

    fn names(version: &str) -> Vec<String> {
        vec![
            format!("cerium-{version}-windows-x64-setup.exe"),
            format!("cerium-{version}-windows-x64-setup.exe.sha256"),
            format!("cerium-{version}-x86_64-linux-gnu.tar.gz"),
            format!("cerium-{version}-x86_64-linux-gnu.tar.gz.sha256"),
        ]
    }

    fn release_for(tag: &str, version: &str, draft: bool) -> Release {
        let names = names(version);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        release(tag, draft, &names)
    }

    #[test]
    fn update_state_offers_install_only_when_idle() {
        let info = UpdateInfo {
            version: "0.4.0".to_string(),
            asset_name: "cerium-0.4.0-x86_64-linux-gnu.tar.gz".to_string(),
            asset_url: "https://example.test/a.tar.gz".to_string(),
            checksum_url: "https://example.test/a.sha256".to_string(),
            size: Some(42),
        };
        let mut state = UpdateState {
            status: UpdateStatus::Checking,
            info: Some(info.clone()),
        };
        assert_eq!(state.installable_version(), None);
        state.status = UpdateStatus::Available {
            version: "0.4.0".to_string(),
        };
        assert_eq!(state.installable_version(), Some("0.4.0"));
        state.status = UpdateStatus::Failed("network".to_string());
        assert_eq!(state.installable_version(), Some("0.4.0"));
        state.info = None;
        assert_eq!(state.installable_version(), None);
    }

    #[test]
    fn parses_and_orders_versions() {
        assert_eq!(
            Version::parse("v0.3.4"),
            Some(Version {
                major: 0,
                minor: 3,
                patch: 4
            })
        );
        assert_eq!(
            Version::parse("0.10.0"),
            Some(Version {
                major: 0,
                minor: 10,
                patch: 0
            })
        );
        assert!(Version::parse("v0.3").is_none());
        assert!(Version::parse("latest").is_none());
        assert!(Version::parse("v0.3.4-beta").is_none());
        assert!(Version::parse("v0.10.0") > Version::parse("v0.3.9"));
        assert_eq!(Version::parse("v0.3.4").unwrap().to_string(), "0.3.4");
    }

    #[test]
    fn picks_the_newest_installable_non_draft_release() {
        let releases = vec![
            release_for("v0.5.0", "0.5.0", true),
            release_for("v0.4.0", "0.4.0", false),
            release_for("v0.3.5", "0.3.5", false),
            release_for("v0.3.3", "0.3.3", false),
        ];
        let current = Version::parse("v0.3.3").unwrap();
        let windows = select_update(&releases, current, Platform::WindowsX64).unwrap();
        assert_eq!(windows.version, "0.4.0");
        assert_eq!(windows.asset_name, "cerium-0.4.0-windows-x64-setup.exe");
        assert!(windows
            .checksum_url
            .ends_with("cerium-0.4.0-windows-x64-setup.exe.sha256"));
        let linux = select_update(&releases, current, Platform::LinuxX64).unwrap();
        assert_eq!(linux.asset_name, "cerium-0.4.0-x86_64-linux-gnu.tar.gz");
        assert!(select_update(
            &releases,
            Version::parse("v0.4.0").unwrap(),
            Platform::LinuxX64
        )
        .is_none());
    }

    #[test]
    fn parses_releases_and_accepts_prereleases() {
        let json = r#"[
            {"tag_name":"v0.5.0","draft":true,"prerelease":true,"assets":[]},
            {"tag_name":"v0.4.0","draft":false,"prerelease":true,"assets":[
                {"name":"cerium-0.4.0-x86_64-linux-gnu.tar.gz","browser_download_url":"https://example.test/a.tar.gz","size":42},
                {"name":"cerium-0.4.0-x86_64-linux-gnu.tar.gz.sha256","browser_download_url":"https://example.test/a.sha256","size":1}
            ]}
        ]"#;
        let releases = parse_releases(json).unwrap();
        let info = select_update(
            &releases,
            Version::parse("0.3.3").unwrap(),
            Platform::LinuxX64,
        )
        .unwrap();
        assert_eq!(info.version, "0.4.0");
        assert_eq!(info.asset_url, "https://example.test/a.tar.gz");
        assert_eq!(info.checksum_url, "https://example.test/a.sha256");
        assert_eq!(info.size, Some(42));
    }

    #[test]
    fn skips_a_release_without_a_checksum() {
        let releases = vec![
            release(
                "v0.4.0",
                false,
                &[
                    "cerium-0.4.0-x86_64-linux-gnu.tar.gz",
                    "cerium-0.4.0-windows-x64-setup.exe",
                ],
            ),
            release_for("v0.3.4", "0.3.4", false),
        ];
        let info = select_update(
            &releases,
            Version::parse("0.3.3").unwrap(),
            Platform::LinuxX64,
        )
        .unwrap();
        assert_eq!(info.version, "0.3.4");
    }

    #[test]
    fn verifies_sha256_checksum_file() {
        let data = b"abc";
        let checksum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  cerium-0.3.4-x86_64-linux-gnu.tar.gz\n";
        assert_eq!(
            expected_sha256(checksum).as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(
            expected_sha256(&checksum.to_uppercase()).as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        verify_checksum(data, checksum, "cerium-0.3.4-x86_64-linux-gnu.tar.gz").unwrap();
        assert!(verify_checksum(b"abd", checksum, "cerium-0.3.4-x86_64-linux-gnu.tar.gz").is_err());
        assert!(verify_checksum(data, checksum, "other.tar.gz").is_err());
        assert!(verify_checksum(data, "not a checksum", "x").is_err());
        assert!(verify_checksum(data, "", "x").is_err());
    }

    #[cfg(target_os = "linux")]
    fn tar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use flate2::write::GzEncoder;
        use flate2::Compression;

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        {
            let mut builder = tar::Builder::new(&mut encoder);
            for (path, data) in entries {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(0o755);
                header.set_cksum();
                builder.append_data(&mut header, path, *data).unwrap();
            }
            builder.finish().unwrap();
        }
        encoder.finish().unwrap()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_archive_replaces_the_binary_and_sets_execute_bit() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("cerium");
        fs::write(&target, b"old").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
        let archive = tar_gz(&[
            ("cerium-0.4.0/LICENSE", b"license"),
            ("cerium-0.4.0/cerium", b"new binary"),
        ]);
        install_linux_archive(&archive, &target).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new binary");
        assert_ne!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o111,
            0
        );
        let entries: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(entries, [std::ffi::OsString::from("cerium")]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_archive_rejects_nested_and_duplicate_binaries() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("cerium");
        fs::write(&target, b"old").unwrap();
        let nested = tar_gz(&[("a/b/cerium", b"nested")]);
        assert!(install_linux_archive(&nested, &target).is_err());
        let duplicate = tar_gz(&[("cerium-0.4.0/cerium", b"one"), ("other/cerium", b"two")]);
        assert!(install_linux_archive(&duplicate, &target).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"old");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn bad_linux_archive_leaves_the_old_binary_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("cerium");
        fs::write(&target, b"old").unwrap();
        let archive = tar_gz(&[("cerium-0.4.0/LICENSE", b"license")]);
        assert!(install_linux_archive(&archive, &target).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert!(install_linux_archive(b"not a gzip", &target).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"old");
        let entries: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(entries.len(), 1);
    }
}
