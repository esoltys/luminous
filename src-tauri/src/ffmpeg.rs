//! Discovery, version probing, and subprocess helpers for the external FFmpeg binary (#2568).
//!
//! Mirrors the Picard discovery pattern (`crate::picard`): checks a user-configured
//! `ffmpeg_path` app setting first, then `FFMPEG_PATH`, then `PATH`, then common OS
//! install locations (including `flatpak-spawn --host` when running inside a Linux Flatpak).

use anyhow::{anyhow, Context, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Availability, resolved executable path, and version string for FFmpeg (#2568).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FfmpegStatus {
    pub available: bool,
    pub path: Option<String>,
    pub version: Option<String>,
}

/// Returns `true` if Luminous is executing inside a Linux Flatpak sandbox.
#[cfg(not(windows))]
fn is_flatpak_sandbox() -> bool {
    Path::new("/.flatpak-info").exists() || std::env::var_os("FLATPAK_ID").is_some()
}

/// Constructs a `Command` targeting the host environment (via `flatpak-spawn --host`
/// when sandboxed) with hidden console window on Windows.
pub(crate) fn host_command<S: AsRef<std::ffi::OsStr>>(program: S) -> Command {
    #[cfg(not(windows))]
    {
        if is_flatpak_sandbox() {
            let mut cmd = Command::new("flatpak-spawn");
            cmd.arg("--host").arg(program);
            return cmd;
        }
    }
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn path_is_file(path: &Path) -> bool {
    #[cfg(not(windows))]
    {
        if is_flatpak_sandbox() {
            return host_command("test")
                .arg("-f")
                .arg(path)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
        }
    }
    path.is_file()
}

fn which_on_path(name: &str) -> Option<PathBuf> {
    #[cfg(not(windows))]
    {
        if is_flatpak_sandbox() {
            let output = host_command("which").arg(name).output().ok()?;
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                for line in stdout.lines() {
                    let trimmed = line.trim();
                    if !trimmed.is_empty()
                        && !trimmed.starts_with("which: no ")
                        && trimmed.starts_with('/')
                    {
                        return Some(PathBuf::from(trimmed));
                    }
                }
            }
            return None;
        }
    }

    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(name))
        .find(|full| full.is_file())
}

/// Reads the optional custom `ffmpeg_path` setting from `app_state`.
pub fn read_custom_ffmpeg_path(conn: &Connection) -> Option<String> {
    conn.query_row(
        "SELECT value FROM app_state WHERE key = 'ffmpeg_path'",
        [],
        |row| row.get::<_, String>(0),
    )
    .ok()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty())
}

/// Locates the FFmpeg executable using `custom_path`, `FFMPEG_PATH`, `PATH`, and
/// common OS install directories.
pub fn find_ffmpeg(custom_path: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = custom_path.map(str::trim).filter(|p| !p.is_empty()) {
        let path = PathBuf::from(p);
        if path_is_file(&path) {
            return Some(path);
        }
    }

    if let Ok(env_path) = std::env::var("FFMPEG_PATH") {
        let trimmed = env_path.trim();
        if !trimmed.is_empty() {
            let path = PathBuf::from(trimmed);
            if path_is_file(&path) {
                return Some(path);
            }
        }
    }

    #[cfg(windows)]
    {
        if let Some(p) = which_on_path("ffmpeg.exe") {
            return Some(p);
        }
        let mut candidates = vec![
            PathBuf::from(r"C:\Program Files\FFmpeg\bin\ffmpeg.exe"),
            PathBuf::from(r"C:\Program Files (x86)\FFmpeg\bin\ffmpeg.exe"),
            PathBuf::from(r"C:\ffmpeg\bin\ffmpeg.exe"),
        ];
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join(r"Microsoft\WinGet\Links\ffmpeg.exe"));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            candidates.push(PathBuf::from(profile).join(r"scoop\shims\ffmpeg.exe"));
        }
        if let Ok(program_data) = std::env::var("ProgramData") {
            candidates.push(PathBuf::from(program_data).join(r"chocolatey\bin\ffmpeg.exe"));
        }
        candidates.into_iter().find(|p| p.is_file())
    }

    #[cfg(not(windows))]
    {
        if let Some(p) = which_on_path("ffmpeg") {
            return Some(p);
        }
        let candidates = [
            PathBuf::from("/usr/bin/ffmpeg"),
            PathBuf::from("/usr/local/bin/ffmpeg"),
            PathBuf::from("/opt/homebrew/bin/ffmpeg"),
            PathBuf::from("/snap/bin/ffmpeg"),
        ];
        candidates.into_iter().find(|p| path_is_file(p))
    }
}

/// Resolves the FFmpeg executable path using the persisted `ffmpeg_path` setting
/// and standard system discovery.
pub fn resolve_ffmpeg_path(conn: &Connection) -> Option<PathBuf> {
    let custom = read_custom_ffmpeg_path(conn);
    find_ffmpeg(custom.as_deref())
}

/// Parses the FFmpeg version token from `ffmpeg -version` stdout.
pub(crate) fn parse_ffmpeg_version_output(stdout: &str) -> Option<String> {
    let first_line = stdout.lines().next()?.trim();
    if first_line.is_empty() {
        return None;
    }
    if let Some(rest) = first_line.strip_prefix("ffmpeg version ") {
        let token = rest.split_whitespace().next().unwrap_or(rest).trim();
        if !token.is_empty() {
            return Some(token.to_string());
        }
    }
    Some(first_line.to_string())
}

/// Probes the FFmpeg binary at `path` by running `ffmpeg -version`.
pub fn probe_ffmpeg_version(path: &Path) -> Result<String> {
    let output = host_command(path)
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .with_context(|| format!("failed to execute '{}'", path.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!(
            "ffmpeg -version exited with {}: {}",
            output.status,
            stderr.trim()
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_ffmpeg_version_output(&stdout)
        .ok_or_else(|| anyhow!("unexpected empty output from ffmpeg -version"))
}

/// Returns the current FFmpeg availability, resolved path, and version.
pub fn get_ffmpeg_status(conn: &Connection) -> FfmpegStatus {
    let Some(path) = resolve_ffmpeg_path(conn) else {
        return FfmpegStatus::default();
    };
    let path_str = path.to_string_lossy().to_string();
    match probe_ffmpeg_version(&path) {
        Ok(version) => FfmpegStatus {
            available: true,
            path: Some(path_str),
            version: Some(version),
        },
        Err(err) => {
            log::warn!(
                "FFmpeg found at '{}' but version probe failed: {err}",
                path_str
            );
            FfmpegStatus {
                available: false,
                path: Some(path_str),
                version: None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_ffmpeg_prefers_custom_path_when_it_exists() {
        let exe = std::env::current_exe().unwrap();
        let found = find_ffmpeg(Some(exe.to_str().unwrap()));
        assert_eq!(found.as_deref(), Some(exe.as_path()));
    }

    #[test]
    fn find_ffmpeg_ignores_nonexistent_custom_path() {
        let found = find_ffmpeg(Some("/definitely/not/a/real/path/ffmpeg"));
        assert_ne!(
            found.as_deref().map(|p| p.to_string_lossy().to_string()),
            Some("/definitely/not/a/real/path/ffmpeg".to_string())
        );
    }

    #[test]
    fn parse_ffmpeg_version_output_extracts_semver_and_git_builds() {
        assert_eq!(
            parse_ffmpeg_version_output(
                "ffmpeg version 7.1-essentials_build-www.gyan.dev Copyright (c) 2000-2024\n"
            ),
            Some("7.1-essentials_build-www.gyan.dev".to_string())
        );
        assert_eq!(
            parse_ffmpeg_version_output("ffmpeg version 6.1.1 Copyright (c) 2000-2023\n"),
            Some("6.1.1".to_string())
        );
        assert_eq!(parse_ffmpeg_version_output(""), None);
    }

    #[test]
    fn resolve_ffmpeg_path_reads_app_state_custom_path() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute(
            "CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
            [],
        )
        .unwrap();
        let exe = std::env::current_exe().unwrap();
        conn.execute(
            "INSERT INTO app_state (key, value) VALUES ('ffmpeg_path', ?1)",
            [exe.to_string_lossy().as_ref()],
        )
        .unwrap();
        assert_eq!(resolve_ffmpeg_path(&conn).as_deref(), Some(exe.as_path()));
    }
}
