//! Real folder locations behind Flatpak document portal paths (#2972).
//!
//! A folder picked through the file portal reaches the sandbox as
//! `/run/user/<uid>/doc/<id>/<name>`. That path is what gets stored and opened;
//! only what the user reads is translated, using the host location the portal
//! publishes in the `user.document-portal.host-path` extended attribute.

/// The extended attribute holding a portal document's location on the host.
pub const HOST_PATH_ATTRIBUTE: &str = "user.document-portal.host-path";

/// Whether `path` is inside the document portal's mount.
pub fn is_portal_path(path: &str) -> bool {
    let rest = if let Some(rest) = path.strip_prefix("/run/flatpak/doc/") {
        Some(rest)
    } else {
        path.strip_prefix("/run/user/")
            .and_then(|rest| rest.split_once('/'))
            .filter(|(uid, _)| !uid.is_empty() && uid.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|(_, rest)| rest.strip_prefix("doc/"))
    };
    rest.is_some_and(|rest| !rest.is_empty())
}

/// The host location of a portal path, or `None` when `path` isn't one or the
/// portal doesn't say (older portals, or an attribute the sandbox can't read).
pub fn host_path(path: &str) -> Option<String> {
    host_path_with(path, read_host_path_attribute)
}

fn host_path_with(path: &str, read: impl FnOnce(&str) -> Option<Vec<u8>>) -> Option<String> {
    if !is_portal_path(path) {
        return None;
    }
    let mut value = read(path)?;
    // The portal may include the C string terminator in the value.
    while value.last() == Some(&0) {
        value.pop();
    }
    String::from_utf8(value)
        .ok()
        .filter(|host| host.starts_with('/'))
}

#[cfg(target_os = "linux")]
fn read_host_path_attribute(path: &str) -> Option<Vec<u8>> {
    match xattr::get(path, HOST_PATH_ATTRIBUTE) {
        Ok(value) => value,
        Err(err) => {
            log::debug!("No portal host path for {path}: {err}");
            None
        }
    }
}

/// The document portal only exists on Linux.
#[cfg(not(target_os = "linux"))]
fn read_host_path_attribute(_path: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = "/run/user/1000/doc/a1b2/Music Library";

    #[test]
    fn recognises_portal_paths() {
        assert!(is_portal_path(ROOT));
        assert!(is_portal_path("/run/flatpak/doc/a1b2/Music"));
        assert!(!is_portal_path("/home/emma/Music"));
        assert!(!is_portal_path("/run/user/1000/gvfs/smb/Music"));
        assert!(!is_portal_path("/run/user/me/doc/a1b2/Music"));
        assert!(!is_portal_path("/run/user/1000/doc/"));
        assert!(!is_portal_path(r"C:\Users\emma\Music"));
    }

    #[test]
    fn returns_the_attribute_without_its_terminator() {
        let host = host_path_with(ROOT, |_| Some(b"/home/emma/Music Library\0".to_vec()));
        assert_eq!(host.as_deref(), Some("/home/emma/Music Library"));
    }

    #[test]
    fn gives_nothing_when_the_attribute_is_missing_or_unusable() {
        assert_eq!(host_path_with(ROOT, |_| None), None);
        assert_eq!(host_path_with(ROOT, |_| Some(Vec::new())), None);
        assert_eq!(host_path_with(ROOT, |_| Some(vec![0xff, 0xfe])), None);
    }

    #[test]
    fn never_reads_outside_the_portal() {
        let host = host_path_with("/home/emma/Music", |_| panic!("read a non-portal path"));
        assert_eq!(host, None);
    }

    /// Exercises the real reader; filesystems without `user.` attributes skip.
    #[cfg(target_os = "linux")]
    #[test]
    fn reads_the_attribute_from_disk() {
        let dir = tempfile::tempdir().expect("temp dir");
        if xattr::set(dir.path(), HOST_PATH_ATTRIBUTE, b"/home/emma/Music").is_err() {
            return;
        }
        let path = dir.path().to_str().expect("utf-8 temp path");
        assert_eq!(
            read_host_path_attribute(path).as_deref(),
            Some(&b"/home/emma/Music"[..])
        );
    }
}
