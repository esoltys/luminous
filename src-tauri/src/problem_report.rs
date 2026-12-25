//! What "Report a problem" needs from this machine (#3087): the technical
//! details prefilled into the bug form, and the diagnostics file the user
//! attaches to it. The details are the app version, the operating system and
//! the graphics card, and nothing about the user or their library.

use crate::paths::AppDataDirInfo;
use crate::system_info;
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// One name, rewritten by every report, so reports don't pile up.
const REPORT_FILE_NAME: &str = "luminous-diagnostics.txt";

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
/// this run keeps everything, and under Flatpak, whose sandbox can't write to
/// Downloads but whose data folder the host's file manager can open.
pub fn report_dir(data: AppDataDirInfo, downloads: Option<PathBuf>) -> PathBuf {
    let keep_with_data = data.is_self_contained() || crate::paths::is_flatpak_sandbox();
    choose_dir(data.path, downloads, keep_with_data)
}

fn choose_dir(data_dir: PathBuf, downloads: Option<PathBuf>, keep_with_data: bool) -> PathBuf {
    match downloads {
        Some(downloads) if !keep_with_data => downloads,
        _ => data_dir,
    }
}

/// The bug form's "OS & Version" line, also used by the feedback form. Both
/// forms are in English, so this is too.
pub fn environment_line(app_version: &str, gpu: Option<&str>) -> String {
    let mut line = format!(
        "Luminous {}, {} {}",
        system_info::version_label(app_version, system_info::COMMIT_HASH),
        system_info::os_description(),
        std::env::consts::ARCH
    );
    if let Some(gpu) = gpu {
        line.push_str(", GPU: ");
        line.push_str(gpu);
    }
    line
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
            choose_dir(data.clone(), downloads.clone(), false),
            PathBuf::from("downloads")
        );
        assert_eq!(choose_dir(data.clone(), downloads, true), data);
        assert_eq!(choose_dir(data.clone(), None, false), data);
    }

    #[test]
    fn environment_line_names_version_system_and_card() {
        let line = environment_line("2026.12.1", Some("Radeon RX 6600"));
        assert!(line.starts_with("Luminous 2026.12.1"), "{line}");
        assert!(line.contains(std::env::consts::ARCH), "{line}");
        assert!(line.ends_with(", GPU: Radeon RX 6600"), "{line}");

        assert!(!environment_line("2026.12.1", None).contains("GPU"));
    }
}
