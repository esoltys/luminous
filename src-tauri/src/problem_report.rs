//! What "Report a problem" needs from this machine (#3087): the technical
//! details prefilled into the bug form, and the diagnostics file the user
//! attaches to it. The details are the app version, the operating system and
//! the graphics card, and nothing about the user or their library.

use anyhow::{Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// One name, rewritten by every report, so reports don't pile up.
const REPORT_FILE_NAME: &str = "luminous-diagnostics.txt";

/// Longest graphics card name passed on; real ones are well under this.
const MAX_GPU_CHARS: usize = 120;

/// What the frontend needs to finish a report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProblemReport {
    /// The text for the bug form's "OS & Version" field.
    pub environment: String,
    /// Where the diagnostics file was saved; `None` when it couldn't be.
    pub file: Option<String>,
    /// Whether the file manager is showing the file.
    pub shown: bool,
}

/// Saves `bundle` in `dir` and shows it through `reveal`. Never fails: the
/// report says how far it got, and the bug form can be opened either way.
pub fn prepare(
    environment: String,
    dir: &Path,
    bundle: &str,
    reveal: impl FnOnce(&Path) -> Result<()>,
) -> ProblemReport {
    let file = match save(dir, bundle) {
        Ok(file) => file,
        Err(e) => {
            log::warn!("Couldn't save the diagnostics file: {e:#}");
            return ProblemReport {
                environment,
                file: None,
                shown: false,
            };
        }
    };
    let shown = match reveal(&file) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("Couldn't show the diagnostics file: {e:#}");
            false
        }
    };
    ProblemReport {
        environment,
        file: Some(file.to_string_lossy().into_owned()),
        shown,
    }
}

fn save(dir: &Path, bundle: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let file = dir.join(REPORT_FILE_NAME);
    std::fs::write(&file, bundle).with_context(|| format!("writing {}", file.display()))?;
    Ok(file)
}

/// The folder for the diagnostics file: Downloads, where people look for a file
/// they are about to attach. It stays with the app's data when that is where
/// the user keeps everything (portable mode), when the data folder was
/// redirected for a test run, and under Flatpak, whose sandbox can't write to
/// Downloads but whose data folder the host's file manager can open.
pub fn report_dir(data_dir: PathBuf, downloads: Option<PathBuf>, keep_with_data: bool) -> PathBuf {
    match downloads {
        Some(downloads) if !keep_with_data => downloads,
        _ => data_dir,
    }
}

/// The bug form's "OS & Version" line. The form is in English, so this is too.
pub fn environment_line(app_version: &str, commit_hash: &str, gpu: Option<&str>) -> String {
    let commit = if commit_hash.is_empty() {
        String::new()
    } else {
        format!(" ({commit_hash})")
    };
    let mut line = format!(
        "Luminous {app_version}{commit}, {} {}",
        os_description(),
        std::env::consts::ARCH
    );
    if let Some(gpu) = gpu {
        line.push_str(", GPU: ");
        line.push_str(gpu);
    }
    line
}

/// The graphics card from the renderer name the webview reports, which is the
/// one it draws with. Chromium wraps it as `ANGLE (vendor, card API, driver)`;
/// only the card is kept.
pub fn tidy_gpu(renderer: Option<&str>) -> Option<String> {
    let renderer: String = renderer?.chars().filter(|c| !c.is_control()).collect();
    let mut name = renderer.trim();
    if let Some(inner) = name
        .strip_prefix("ANGLE (")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        name = inner.split(", ").nth(1).unwrap_or(inner);
        name = name.strip_prefix("ANGLE Metal Renderer: ").unwrap_or(name);
        for suffix in [" (0x", " Direct3D"] {
            name = name.split(suffix).next().unwrap_or(name);
        }
    }
    let name: String = name.trim().chars().take(MAX_GPU_CHARS).collect();
    (!name.is_empty()).then_some(name)
}

/// The operating system and its version, such as "Windows 11 24H2 (build
/// 26100)". Falls back to the bare family name when the version can't be read.
pub fn os_description() -> String {
    read_os_description().unwrap_or_else(|| std::env::consts::OS.to_string())
}

#[cfg(windows)]
fn read_os_description() -> Option<String> {
    let build = current_version_value(windows::core::w!("CurrentBuildNumber"))?;
    let release = current_version_value(windows::core::w!("DisplayVersion"));
    windows_description(&build, release.as_deref())
}

/// A string under the registry key that describes the installed Windows.
#[cfg(windows)]
fn current_version_value(name: windows::core::PCWSTR) -> Option<String> {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

    let mut buffer = [0u16; 64];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: the buffer and its size in bytes describe the same live array.
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            windows::core::w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    }
    .ok()
    .ok()?;
    let text = String::from_utf16_lossy(&buffer[..bytes as usize / 2]);
    let text = text.trim_end_matches('\0').trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(any(windows, test))]
fn windows_description(build: &str, release: Option<&str>) -> Option<String> {
    // Windows 11 still calls itself 10 everywhere but in its build number.
    let major = if build.parse::<u32>().ok()? >= 22_000 {
        11
    } else {
        10
    };
    let release = release.map(|r| format!(" {r}")).unwrap_or_default();
    Some(format!("Windows {major}{release} (build {build})"))
}

#[cfg(target_os = "linux")]
fn read_os_description() -> Option<String> {
    // Inside Flatpak, /etc/os-release names the runtime, not the computer.
    let flatpak = std::env::var_os("FLATPAK_ID").is_some();
    let path = if flatpak {
        "/run/host/os-release"
    } else {
        "/etc/os-release"
    };
    let name = linux_pretty_name(&std::fs::read_to_string(path).ok()?)?;
    Some(if flatpak {
        format!("{name} (Flatpak)")
    } else {
        name
    })
}

#[cfg(any(target_os = "linux", test))]
fn linux_pretty_name(os_release: &str) -> Option<String> {
    os_release
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .map(|value| value.trim().trim_matches(['"', '\'']).to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(target_os = "macos")]
fn read_os_description() -> Option<String> {
    let plist = std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist").ok()?;
    macos_description(&plist)
}

#[cfg(any(target_os = "macos", test))]
fn macos_description(plist: &str) -> Option<String> {
    let after_key = plist.split("<key>ProductVersion</key>").nth(1)?;
    let version = after_key
        .split("<string>")
        .nth(1)?
        .split("</string>")
        .next()?;
    Some(format!("macOS {}", version.trim()))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn read_os_description() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_shows_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut revealed = None;
        let report = prepare("env".into(), dir.path(), "bundle", |f| {
            revealed = Some(f.to_path_buf());
            Ok(())
        });

        let file = dir.path().join(REPORT_FILE_NAME);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "bundle");
        assert_eq!(revealed.as_deref(), Some(file.as_path()));
        assert_eq!(report.file.as_deref(), file.to_str());
        assert!(report.shown);
        assert_eq!(report.environment, "env");
    }

    #[test]
    fn a_second_report_replaces_the_first() {
        let dir = tempfile::tempdir().unwrap();
        prepare("env".into(), dir.path(), "first", |_| Ok(()));
        prepare("env".into(), dir.path(), "second", |_| Ok(()));

        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(
            std::fs::read_to_string(dir.path().join(REPORT_FILE_NAME)).unwrap(),
            "second"
        );
    }

    #[test]
    fn a_file_that_cannot_be_saved_still_gives_the_details() {
        let dir = tempfile::tempdir().unwrap();
        let not_a_folder = dir.path().join("taken");
        std::fs::write(&not_a_folder, "x").unwrap();

        let report = prepare("env".into(), &not_a_folder, "bundle", |_| {
            panic!("nothing to show")
        });

        assert_eq!(report.environment, "env");
        assert_eq!(report.file, None);
        assert!(!report.shown);
    }

    #[test]
    fn a_file_that_cannot_be_shown_is_still_reported_saved() {
        let dir = tempfile::tempdir().unwrap();
        let report = prepare("env".into(), dir.path(), "bundle", |_| {
            anyhow::bail!("no file manager")
        });

        assert!(report.file.is_some());
        assert!(!report.shown);
    }

    #[test]
    fn the_file_goes_to_downloads_unless_it_must_stay_with_the_data() {
        let data = PathBuf::from("data");
        let downloads = Some(PathBuf::from("downloads"));
        assert_eq!(
            report_dir(data.clone(), downloads.clone(), false),
            PathBuf::from("downloads")
        );
        assert_eq!(report_dir(data.clone(), downloads, true), data);
        assert_eq!(report_dir(data.clone(), None, false), data);
    }

    #[test]
    fn environment_line_names_version_system_and_card() {
        let line = environment_line("2026.12.1", "abc1234", Some("Radeon RX 6600"));
        assert!(line.starts_with("Luminous 2026.12.1 (abc1234), "), "{line}");
        assert!(line.contains(std::env::consts::ARCH), "{line}");
        assert!(line.ends_with(", GPU: Radeon RX 6600"), "{line}");

        let bare = environment_line("2026.12.1", "", None);
        assert!(bare.starts_with("Luminous 2026.12.1, "), "{bare}");
        assert!(!bare.contains("GPU"), "{bare}");
    }

    #[test]
    fn tidy_gpu_keeps_only_the_card() {
        let tidy = |raw| tidy_gpu(Some(raw));
        assert_eq!(
            tidy("ANGLE (NVIDIA, NVIDIA GeForce RTX 3080 (0x00002206) Direct3D11 vs_5_0 ps_5_0, D3D11)"),
            Some("NVIDIA GeForce RTX 3080".into())
        );
        assert_eq!(
            tidy("ANGLE (Intel, Intel(R) UHD Graphics 620 Direct3D11 vs_5_0 ps_5_0, D3D11)"),
            Some("Intel(R) UHD Graphics 620".into())
        );
        assert_eq!(
            tidy("ANGLE (Apple, ANGLE Metal Renderer: Apple M1, Unspecified Version)"),
            Some("Apple M1".into())
        );
        assert_eq!(
            tidy("Mesa Intel(R) Xe Graphics\n"),
            Some("Mesa Intel(R) Xe Graphics".into())
        );
        assert_eq!(tidy("  "), None);
        assert_eq!(tidy_gpu(None), None);
        assert_eq!(tidy(&"x".repeat(500)).unwrap().len(), MAX_GPU_CHARS);
    }

    #[test]
    fn windows_version_comes_from_the_build_number() {
        assert_eq!(
            windows_description("26100", Some("24H2")).unwrap(),
            "Windows 11 24H2 (build 26100)"
        );
        assert_eq!(
            windows_description("19045", None).unwrap(),
            "Windows 10 (build 19045)"
        );
        assert_eq!(windows_description("unknown", None), None);
    }

    #[test]
    fn linux_name_comes_from_os_release() {
        assert_eq!(
            linux_pretty_name("NAME=Kubuntu\nPRETTY_NAME=\"Kubuntu 24.04.1 LTS\"\n").unwrap(),
            "Kubuntu 24.04.1 LTS"
        );
        assert_eq!(linux_pretty_name("NAME=Kubuntu\n"), None);
    }

    #[test]
    fn macos_version_comes_from_the_system_plist() {
        let plist = "<key>ProductName</key>\n<string>macOS</string>\n\
                     <key>ProductVersion</key>\n<string>14.5</string>";
        assert_eq!(macos_description(plist).unwrap(), "macOS 14.5");
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn this_machine_has_a_described_system() {
        assert_ne!(os_description(), std::env::consts::OS);
    }
}
