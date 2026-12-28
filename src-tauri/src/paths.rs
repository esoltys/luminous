use std::path::{Path, PathBuf};
use tauri::{Manager, Runtime};

/// Information about where and how the application data directory is resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDataDirInfo {
    pub path: PathBuf,
    pub is_portable: bool,
}

impl AppDataDirInfo {
    /// Whether this run keeps everything in its data folder: portable mode, or
    /// a folder redirected with `LUMINOUS_DATA_DIR`.
    pub fn is_self_contained(&self) -> bool {
        self.is_portable || isolated_data_dir().is_some()
    }
}

/// The data folder this run was redirected to with `LUMINOUS_DATA_DIR`, which
/// is only ever set for tests. Whatever a run would otherwise share with the
/// real profile goes inside it.
pub fn isolated_data_dir() -> Option<PathBuf> {
    std::env::var_os("LUMINOUS_DATA_DIR").map(PathBuf::from)
}

/// Whether Luminous is running inside a Flatpak sandbox.
pub fn is_flatpak_sandbox() -> bool {
    Path::new("/.flatpak-info").exists() || std::env::var_os("FLATPAK_ID").is_some()
}

/// Detects the directory containing the running executable or package binary.
/// On Linux AppImage, `APPIMAGE` env var points to the `.AppImage` bundle,
/// whose parent is the host directory where the user placed it.
pub fn detect_executable_base_dir() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(appimage_path) = std::env::var("APPIMAGE") {
            if let Some(parent) = Path::new(&appimage_path).parent() {
                return Some(parent.to_path_buf());
            }
        }
    }

    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
}

/// Checks if a directory is eligible to operate in portable mode.
///
/// Portable mode is considered active if:
/// 1. A file named `portable` exists in `base_dir`, OR
/// 2. A file named `luminous.portable` exists in `base_dir`, OR
/// 3. A directory named `data` exists in `base_dir`.
///
/// Sandboxed and system-managed installation locations (WindowsApps, Program Files,
/// AppData\Local\Programs, Flatpak, Snap, /usr/) are strictly excluded from portable mode.
pub fn is_eligible_portable_dir(base_dir: &Path) -> bool {
    let path_str = base_dir.to_string_lossy().to_lowercase();

    #[cfg(target_os = "windows")]
    {
        if path_str.contains("\\windowsapps\\")
            || path_str.contains("program files")
            || path_str.contains("appdata\\local\\programs")
        {
            return false;
        }
    }

    #[cfg(target_os = "linux")]
    {
        if std::env::var("FLATPAK_ID").is_ok()
            || std::env::var("SNAP").is_ok()
            || path_str.starts_with("/usr/")
        {
            return false;
        }
    }

    // Check for explicit marker files
    if base_dir.join("portable").is_file() || base_dir.join("luminous.portable").is_file() {
        return true;
    }

    // Check for an existing data directory alongside the binary
    if base_dir.join("data").is_dir() {
        return true;
    }

    false
}

/// Resolves the app data directory and reports whether portable mode is active.
/// [`isolated_data_dir`] wins, so test runs never read or write a real user's library/database.
pub fn resolve_app_data_dir_info<R: Runtime>(app: &impl Manager<R>) -> AppDataDirInfo {
    if let Some(path) = isolated_data_dir() {
        crate::test_guard::assert_safe_profile_path(&path);
        return AppDataDirInfo {
            path,
            is_portable: false,
        };
    }

    if let Some(base_dir) = detect_executable_base_dir() {
        if is_eligible_portable_dir(&base_dir) {
            return AppDataDirInfo {
                path: base_dir.join("data"),
                is_portable: true,
            };
        }
    }

    let default_path = app.path().app_data_dir().expect("no app data dir");
    crate::test_guard::assert_safe_profile_path(&default_path);

    AppDataDirInfo {
        path: default_path,
        is_portable: false,
    }
}

/// Where tauri-plugin-window-state keeps window placement during a
/// `LUMINOUS_DATA_DIR` run: inside that folder, so a test run doesn't
/// overwrite the real profile's placement in the app config dir. The plugin
/// joins its filename onto the config dir, and joining an absolute path
/// replaces the base. `None` (a normal launch) keeps the plugin's default.
pub fn isolated_window_state_file() -> Option<String> {
    window_state_file_in(isolated_data_dir())
}

fn window_state_file_in(data_dir: Option<PathBuf>) -> Option<String> {
    let path = data_dir?.join(tauri_plugin_window_state::DEFAULT_FILENAME);
    Some(path.to_string_lossy().into_owned())
}

/// Points WebView2's browser data (`localStorage`, cookies, caches) inside the
/// data folder on a `LUMINOUS_DATA_DIR` run; it otherwise stays in the installed
/// app's folder. WebView2 reads `WEBVIEW2_USER_DATA_FOLDER` when a webview is
/// created, so call this before building the app. A value already set wins.
#[cfg(target_os = "windows")]
pub fn isolate_webview_data() {
    const KEY: &str = "WEBVIEW2_USER_DATA_FOLDER";
    let explicit = std::env::var_os(KEY).is_some();
    if let Some(folder) = webview_data_dir_for(isolated_data_dir(), explicit) {
        std::env::set_var(KEY, folder);
    }
}

/// The folder [`isolate_webview_data`] sets, if any. Absolute, because WebView2
/// resolves a relative one against the executable's folder.
#[cfg(any(target_os = "windows", test))]
fn webview_data_dir_for(data_dir: Option<PathBuf>, explicit: bool) -> Option<PathBuf> {
    if explicit {
        return None;
    }
    let folder = data_dir?.join("webview");
    Some(std::path::absolute(&folder).unwrap_or(folder))
}

/// Resolves the app data directory. Convenience wrapper around [`resolve_app_data_dir_info`].
pub fn resolve_app_data_dir<R: Runtime>(app: &impl Manager<R>) -> PathBuf {
    resolve_app_data_dir_info(app).path
}

/// Where regenerable data goes (the transcode cache, #838): the OS cache
/// directory, which is local rather than roaming and fair game for disk
/// cleanup, or `cache` inside the data folder for portable and isolated
/// (`LUMINOUS_DATA_DIR`) runs.
pub fn resolve_cache_dir<R: Runtime>(app: &impl Manager<R>) -> PathBuf {
    let info = resolve_app_data_dir_info(app);
    if info.is_self_contained() {
        return info.path.join("cache");
    }
    app.path()
        .app_cache_dir()
        .unwrap_or_else(|_| info.path.join("cache"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_state_file_stays_inside_an_isolated_data_dir() {
        let temp_dir = tempfile::tempdir().unwrap();
        let file = window_state_file_in(Some(temp_dir.path().to_path_buf())).unwrap();
        assert_eq!(
            Path::new(&file),
            temp_dir
                .path()
                .join(tauri_plugin_window_state::DEFAULT_FILENAME)
        );
        // The plugin joins this onto the app config dir; an absolute path must win.
        assert_eq!(Path::new("C:/config").join(&file), Path::new(&file));
        assert_eq!(window_state_file_in(None), None);
    }

    #[test]
    fn webview_data_goes_inside_an_isolated_data_dir() {
        let temp_dir = tempfile::tempdir().unwrap();
        let data_dir = temp_dir.path().to_path_buf();
        assert_eq!(
            webview_data_dir_for(Some(data_dir.clone()), false),
            Some(data_dir.join("webview"))
        );
        assert_eq!(webview_data_dir_for(Some(data_dir), true), None);
        assert_eq!(webview_data_dir_for(None, false), None);
    }

    #[test]
    fn webview_data_dir_is_absolute_for_a_relative_data_dir() {
        let folder = webview_data_dir_for(Some(PathBuf::from("profile")), false).unwrap();
        assert!(folder.is_absolute());
        assert!(folder.ends_with(Path::new("profile").join("webview")));
    }

    #[test]
    fn test_is_eligible_portable_dir_with_marker_files() {
        let temp_dir = tempfile::tempdir().unwrap();
        let base = temp_dir.path();

        assert!(!is_eligible_portable_dir(base));

        // Create `portable` marker file
        let marker = base.join("portable");
        std::fs::write(&marker, "").unwrap();
        assert!(is_eligible_portable_dir(base));

        std::fs::remove_file(&marker).unwrap();
        assert!(!is_eligible_portable_dir(base));

        // Create `luminous.portable` marker file
        let alt_marker = base.join("luminous.portable");
        std::fs::write(&alt_marker, "").unwrap();
        assert!(is_eligible_portable_dir(base));
    }

    #[test]
    fn test_is_eligible_portable_dir_with_data_directory() {
        let temp_dir = tempfile::tempdir().unwrap();
        let base = temp_dir.path();

        let data_dir = base.join("data");
        std::fs::create_dir(&data_dir).unwrap();
        assert!(is_eligible_portable_dir(base));
    }

    #[test]
    fn test_is_eligible_portable_dir_ignores_system_paths() {
        let temp_dir = tempfile::tempdir().unwrap();
        let base = temp_dir.path().join("Program Files").join("Luminous");
        std::fs::create_dir_all(&base).unwrap();

        let marker = base.join("portable");
        std::fs::write(&marker, "").unwrap();

        #[cfg(target_os = "windows")]
        assert!(!is_eligible_portable_dir(&base));
    }
}
