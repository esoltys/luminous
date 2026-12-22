//! What this computer and this build are, for the diagnostics file and the bug
//! form (#3087): the app version, the operating system and the graphics card.

/// The commit this build was made from; empty when the build didn't record one.
pub const COMMIT_HASH: &str = match option_env!("BUILD_COMMIT_HASH") {
    Some(hash) => hash,
    None => "",
};

/// Longest graphics card name passed on; real ones are well under this.
const MAX_GPU_CHARS: usize = 120;

/// The version as reports name it, such as "2026.12.1 (abc1234)".
pub fn version_label(app_version: &str, commit_hash: &str) -> String {
    if commit_hash.is_empty() {
        app_version.to_string()
    } else {
        format!("{app_version} ({commit_hash})")
    }
}

/// The graphics card from the renderer name the webview reports, which is the
/// one it draws with. Chromium wraps it as `ANGLE (vendor, card API, driver)`;
/// only the card is kept. A placeholder is dropped: a wrong card is worse than
/// none.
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
    (!name.is_empty() && !is_placeholder_gpu(&name)).then_some(name)
}

/// WebKit hides the card whatever it is: `WEBGL_debug_renderer_info` answers
/// "Apple GPU" on WebKitGTK too, and the plain renderer name is "WebKit WebGL".
/// On a Mac "Apple GPU" is at least the right maker on Apple silicon.
fn is_placeholder_gpu(name: &str) -> bool {
    name == "WebKit WebGL" || (name == "Apple GPU" && !cfg!(target_os = "macos"))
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
    let flatpak = crate::paths::is_flatpak_sandbox();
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
    fn version_label_adds_the_commit_when_known() {
        assert_eq!(version_label("2026.12.1", "abc1234"), "2026.12.1 (abc1234)");
        assert_eq!(version_label("2026.12.1", ""), "2026.12.1");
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
    fn tidy_gpu_drops_webkit_placeholders() {
        assert_eq!(tidy_gpu(Some("WebKit WebGL")), None);
        assert_eq!(
            tidy_gpu(Some("Apple GPU")),
            cfg!(target_os = "macos").then(|| "Apple GPU".to_string())
        );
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
