//! Real folder locations behind Flatpak document portal paths (#2972).
//!
//! A folder picked through the file portal reaches the sandbox under
//! `/run/user/<uid>/doc/<id>/`. That path is what gets stored and opened; only
//! what the user reads is translated, using the host location the portal
//! publishes in the `user.document-portal.host-path` extended attribute. The
//! frontend's `displayPath` decides which paths to ask about.

/// The extended attribute holding a portal document's location on the host.
pub const HOST_PATH_ATTRIBUTE: &str = "user.document-portal.host-path";

/// The host location of `path`, or `None` when the portal doesn't say (not a
/// portal document, an older portal, or an attribute the sandbox can't read).
pub fn host_path(path: &str) -> Option<String> {
    decode(read_host_path_attribute(path)?)
}

fn decode(mut value: Vec<u8>) -> Option<String> {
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

    #[test]
    fn decodes_the_attribute_without_its_terminator() {
        let host = decode(b"/home/emma/Music Library\0".to_vec());
        assert_eq!(host.as_deref(), Some("/home/emma/Music Library"));
    }

    #[test]
    fn rejects_unusable_values() {
        assert_eq!(decode(Vec::new()), None);
        assert_eq!(decode(b"relative".to_vec()), None);
        assert_eq!(decode(vec![b'/', 0xff]), None);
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
        assert_eq!(host_path(path).as_deref(), Some("/home/emma/Music"));
    }
}
