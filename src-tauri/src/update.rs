//! "Check for updates": asks GitHub for the latest published release,
//! compares its tag with this build's version and, when the user asks,
//! downloads its installer and starts it. Only asked when the user presses
//! the button; nothing about the user leaves the machine (plain GETs to
//! GitHub). Drafts and pre-releases are not counted: GitHub's
//! `releases/latest` skips them.
//!
//! The installer runs as Tauri's updater runs it: `/P` (passive: progress
//! only, the previous install folder, the running app closed without
//! asking), `/R` (start the app again when done) and `/UPDATE` (keep the
//! user's shortcuts as they are).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::Agent;

/// The repository, from `[workspace.package] repository` in Cargo.toml.
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// This build's version, from `[workspace.package] version`.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// For asking about the release.
const ASK_TIMEOUT: Duration = Duration::from_secs(15);
/// For the whole installer download.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const MAX_JSON: u64 = 1 << 20;
const MAX_INSTALLER: u64 = 512 << 20;
/// What `tauri-action` names the installer: `MDMusic_0.4.0_x64-setup.exe`.
const INSTALLER_SUFFIX: &str = "_x64-setup.exe";
const INSTALLER_ARGS: &str = "/P /R /UPDATE";

/// What the check found.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UpdateInfo {
    /// This build's version, e.g. "0.3.1".
    pub current: String,
    /// The latest release's version without the `v`, or `None` when the
    /// repository has no published release yet.
    pub latest: Option<String>,
    /// Whether `latest` is newer than `current`.
    pub newer: bool,
    /// Whether the latest release has a Windows installer to download.
    pub installer: bool,
}

/// How far the download is, for `update://progress`.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

/// The latest release, as far as the update needs it.
struct Release {
    tag: String,
    installer: Option<Installer>,
}

struct Installer {
    name: String,
    url: String,
    size: u64,
    /// Lowercase hex, when GitHub gives one (`digest`, newer uploads).
    sha256: Option<String>,
}

/// `owner/name` from the repository URL.
fn repo_path() -> &'static str {
    REPOSITORY.trim_end_matches('/').trim_start_matches("https://github.com/")
}

/// The page where the newest release can be downloaded.
pub fn releases_page() -> String {
    format!("https://github.com/{}/releases/latest", repo_path())
}

fn agent(timeout: Duration) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let config = Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(timeout))
        .timeout_connect(Some(ASK_TIMEOUT))
        // GitHub refuses requests without one.
        .user_agent(concat!("MDMusic/", env!("CARGO_PKG_VERSION")))
        .build();
    Agent::new_with_config(config)
}

/// The latest published release, or `None` when there is none yet.
fn latest_release() -> Result<Option<Release>, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo_path());
    let response = agent(ASK_TIMEOUT)
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call();
    let text = match response {
        Ok(mut r) => r.body_mut().with_config().limit(MAX_JSON).read_to_string().map_err(describe)?,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(describe(e)),
    };
    let json: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    parse_release(&json).map(Some)
}

fn parse_release(json: &Value) -> Result<Release, String> {
    let tag = json["tag_name"].as_str().ok_or("GitHub's answer has no release tag.")?.to_string();
    let installer = json["assets"].as_array().into_iter().flatten().find_map(|asset| {
        let name = asset["name"].as_str()?;
        let url = asset["browser_download_url"].as_str()?;
        let wanted = name.to_ascii_lowercase().ends_with(INSTALLER_SUFFIX)
            && url.starts_with(&format!("https://github.com/{}/releases/download/", repo_path()));
        wanted.then(|| Installer {
            name: name.to_string(),
            url: url.to_string(),
            size: asset["size"].as_u64().unwrap_or(0),
            sha256: asset["digest"]
                .as_str()
                .and_then(|d| d.strip_prefix("sha256:"))
                .map(str::to_ascii_lowercase),
        })
    });
    Ok(Release { tag, installer })
}

/// Ask GitHub. Blocks for up to `ASK_TIMEOUT`.
pub fn check() -> Result<UpdateInfo, String> {
    let release = latest_release()?;
    let installer = release.as_ref().is_some_and(|r| r.installer.is_some());
    Ok(compare(CURRENT, release.as_ref().map(|r| r.tag.as_str()), installer))
}

fn describe(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(403 | 429) => "GitHub is limiting requests. Try again in a while.".into(),
        ureq::Error::StatusCode(code) => format!("GitHub answered {code}."),
        ureq::Error::Timeout(_) => "GitHub did not answer in time.".into(),
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => {
            "Could not reach GitHub. Are you online?".into()
        }
        e => e.to_string(),
    }
}

fn compare(current: &str, tag: Option<&str>, installer: bool) -> UpdateInfo {
    let latest = tag.map(|t| t.trim().trim_start_matches(['v', 'V']).to_string());
    let newer = latest.as_deref().is_some_and(|l| is_newer(l, current));
    UpdateInfo { current: current.to_string(), latest, newer, installer }
}

/// The numeric parts of a version: "1.2.3-beta" is [1, 2, 3]. Missing or
/// odd parts count as 0.
fn numbers(version: &str) -> Vec<u64> {
    let core = version.split(['-', '+']).next().unwrap_or("");
    core.split('.').map(|p| p.trim().parse().unwrap_or(0)).collect()
}

/// Whether `latest` is a higher version than `current`. A pre-release of
/// the same numbers ("0.4.0-rc1") is not newer than "0.4.0", and "0.4.0" is
/// newer than "0.4.0-rc1".
fn is_newer(latest: &str, current: &str) -> bool {
    let (a, b) = (numbers(latest), numbers(current));
    let len = a.len().max(b.len());
    for i in 0..len {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    let pre = |v: &str| v.split('+').next().unwrap_or("").contains('-');
    pre(current) && !pre(latest)
}

/// A file name safe to put in the temp folder.
fn safe_name(name: &str) -> String {
    let clean: String =
        name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')).collect();
    if clean.to_ascii_lowercase().ends_with(".exe") && !clean.starts_with('.') {
        clean
    } else {
        "MDMusic-setup.exe".into()
    }
}

/// Download the latest release's installer into the temp folder, checked
/// against GitHub's SHA-256 when it gives one. Refuses when the release is
/// not newer than this build. Blocks for the whole download, calling
/// `progress` as it goes.
pub fn download_installer(mut progress: impl FnMut(Progress)) -> Result<PathBuf, String> {
    let release = latest_release()?.ok_or("There is no release to install.")?;
    if !compare(CURRENT, Some(&release.tag), false).newer {
        return Err("You already have the latest version.".into());
    }
    let installer = release.installer.ok_or("This release has no Windows installer. Open the release page instead.")?;
    fetch(&installer, &mut progress)
}

fn fetch(installer: &Installer, progress: &mut impl FnMut(Progress)) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("MDMusic-update");
    // Earlier downloads are of no use any more.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(safe_name(&installer.name));
    let part = path.with_extension("part");

    let mut response = agent(DOWNLOAD_TIMEOUT).get(&installer.url).call().map_err(describe)?;
    let total = response.body().content_length().unwrap_or(installer.size);
    let mut body = response.body_mut().with_config().limit(MAX_INSTALLER).reader();
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    let mut done = 0u64;
    let mut reported = 0u64;
    progress(Progress { done, total });
    loop {
        let n = body.read(&mut buf).map_err(|e| format!("The download stopped: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        hash.update(&buf[..n]);
        done += n as u64;
        // About every 1%, so the UI is not flooded.
        if done - reported >= (total / 100).max(256 << 10) {
            reported = done;
            progress(Progress { done, total });
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    progress(Progress { done, total: total.max(done) });

    let fail = |message: String| {
        let _ = std::fs::remove_file(&part);
        Err(message)
    };
    if installer.size != 0 && done != installer.size {
        return fail(format!("The download is incomplete ({done} of {} bytes).", installer.size));
    }
    if let Some(expected) = &installer.sha256 {
        let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if &got != expected {
            return fail("The download does not match the release (SHA-256 differs).".into());
        }
    }
    if !is_program(&part) {
        return fail("What was downloaded is not an installer.".into());
    }
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// A Windows program starts with "MZ".
fn is_program(path: &Path) -> bool {
    let mut head = [0u8; 2];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"MZ"
}

/// Start the installer through the shell, which asks for elevation if it
/// needs it. It closes MDMusic if still running, installs over it and
/// starts it again.
pub fn run_installer(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let file = wide(path.as_os_str());
    let args = wide(INSTALLER_ARGS.as_ref());
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let result = unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(file.as_ptr()), PCWSTR(args.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL)
    };
    // Above 32 means it started.
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(format!("The installer could not be started (code {}).", result.0 as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_by_number() {
        assert!(is_newer("0.4.0", "0.3.1"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.99.99"));
        assert!(is_newer("0.3.2", "0.3.1"));
        assert!(!is_newer("0.3.1", "0.3.1"));
        assert!(!is_newer("0.3.0", "0.3.1"));
        assert!(!is_newer("0.3.1.0", "0.3.1"));
    }

    #[test]
    fn a_release_beats_its_own_pre_release() {
        assert!(is_newer("0.4.0", "0.4.0-rc1"));
        assert!(!is_newer("0.4.0-rc1", "0.4.0"));
        assert!(!is_newer("0.4.0-rc2", "0.4.0-rc1"));
    }

    #[test]
    fn reads_the_tag() {
        assert_eq!(
            compare("0.3.1", Some("v0.4.0"), true),
            UpdateInfo { current: "0.3.1".into(), latest: Some("0.4.0".into()), newer: true, installer: true }
        );
        assert!(!compare("0.3.1", Some("v0.3.1"), true).newer);
        assert_eq!(
            compare("0.3.1", None, false),
            UpdateInfo { current: "0.3.1".into(), latest: None, newer: false, installer: false }
        );
    }

    #[test]
    fn finds_the_installer_among_the_assets() {
        let download = format!("https://github.com/{}/releases/download/v0.4.0/", repo_path());
        let json = serde_json::json!({
            "tag_name": "v0.4.0",
            "assets": [
                { "name": "latest.json", "browser_download_url": format!("{download}latest.json"), "size": 10 },
                {
                    "name": "MDMusic_0.4.0_x64-setup.exe",
                    "browser_download_url": format!("{download}MDMusic_0.4.0_x64-setup.exe"),
                    "size": 4866728,
                    "digest": "sha256:D980555EC8"
                }
            ]
        });
        let release = parse_release(&json).unwrap();
        assert_eq!(release.tag, "v0.4.0");
        let installer = release.installer.unwrap();
        assert_eq!(installer.name, "MDMusic_0.4.0_x64-setup.exe");
        assert_eq!(installer.size, 4866728);
        assert_eq!(installer.sha256.as_deref(), Some("d980555ec8"));
    }

    #[test]
    fn ignores_an_installer_from_elsewhere() {
        let json = serde_json::json!({
            "tag_name": "v0.4.0",
            "assets": [{ "name": "MDMusic_0.4.0_x64-setup.exe", "browser_download_url": "https://example.com/x64-setup.exe" }]
        });
        assert!(parse_release(&json).unwrap().installer.is_none());
        assert!(parse_release(&serde_json::json!({ "tag_name": "v1" })).unwrap().installer.is_none());
    }

    #[test]
    fn keeps_file_names_plain() {
        assert_eq!(safe_name("MDMusic_0.4.0_x64-setup.exe"), "MDMusic_0.4.0_x64-setup.exe");
        assert_eq!(safe_name("..\\..\\evil.exe"), "MDMusic-setup.exe");
        assert_eq!(safe_name("a/b c.exe"), "abc.exe");
        assert_eq!(safe_name("notes.txt"), "MDMusic-setup.exe");
        assert_eq!(safe_name(".exe"), "MDMusic-setup.exe");
    }

    /// Uses the network: `cargo test -p mdmusic -- --ignored asks_github`.
    #[test]
    #[ignore]
    fn asks_github() {
        let info = check().unwrap();
        assert_eq!(info.current, CURRENT);
        println!("{info:?}");
    }

    /// Downloads the latest release's installer (never runs it):
    /// `cargo test -p mdmusic -- --ignored downloads_the_installer`.
    #[test]
    #[ignore]
    fn downloads_the_installer() {
        let installer = latest_release().unwrap().unwrap().installer.unwrap();
        let mut steps = 0;
        let path = fetch(&installer, &mut |_| steps += 1).unwrap();
        assert!(installer.sha256.is_some(), "GitHub gave no digest to check against");
        assert_eq!(std::fs::metadata(&path).unwrap().len(), installer.size);
        assert!(steps > 2);
        println!("{} in {steps} steps", path.display());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn points_at_the_repository() {
        assert!(!repo_path().is_empty() && !repo_path().contains("://"));
        assert!(releases_page().starts_with("https://github.com/") && releases_page().ends_with("/releases/latest"));
    }
}
