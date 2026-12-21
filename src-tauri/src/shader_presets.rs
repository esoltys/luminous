//! The user's shader preset folder (#3092): the files the shader visualizer
//! add-on plays. The app only lists and reads them; converting and running them
//! happens inside the add-on's sandboxed frame.

use std::path::{Path, PathBuf};

/// Larger files are refused: real presets are a few tens of kilobytes.
const MAX_PRESET_BYTES: u64 = 1024 * 1024;
/// Most files listed, so a huge collection can't stall the selector.
const MAX_PRESETS: usize = 10_000;
/// Subfolder levels searched, enough for an unzipped collection.
const MAX_DEPTH: usize = 3;

/// Our own presets (CC0), written when the folder is first made.
const EXAMPLES: &[(&str, &str)] = &[
    (
        "Luminous - Lantern.milk",
        include_str!("../resources/shader-presets/Luminous - Lantern.milk"),
    ),
    (
        "Luminous - Tidal Ring.milk",
        include_str!("../resources/shader-presets/Luminous - Tidal Ring.milk"),
    ),
];

/// Make sure the folder exists. The examples are written only when it is
/// created, so deleting them sticks.
pub fn ensure_folder(folder: &Path) -> std::io::Result<()> {
    if folder.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(folder)?;
    for (name, text) in EXAMPLES {
        std::fs::write(folder.join(name), text)?;
    }
    Ok(())
}

fn is_preset(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("milk") || e.eq_ignore_ascii_case("json"))
}

/// The presets under `folder` as `/`-separated relative names, sorted without
/// regard to case. Links are not followed; unreadable entries are left out.
pub fn list(folder: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut pending = vec![(folder.to_path_buf(), 0)];
    while let Some((dir, depth)) = pending.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() && depth < MAX_DEPTH {
                pending.push((path, depth + 1));
            } else if kind.is_file() && is_preset(&path) && names.len() < MAX_PRESETS {
                if let Ok(rel) = path.strip_prefix(folder) {
                    let parts: Vec<_> = rel.iter().map(|p| p.to_string_lossy()).collect();
                    names.push(parts.join("/"));
                }
            }
        }
    }
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// The text of the preset `name`, as returned by [`list`]. Anything that would
/// resolve outside `folder` is refused.
pub fn read(folder: &Path, name: &str) -> Result<String, String> {
    let root = folder.canonicalize().map_err(|e| e.to_string())?;
    let path: PathBuf = root.join(name).canonicalize().map_err(|e| e.to_string())?;
    if !path.starts_with(&root) || !is_preset(&path) {
        return Err("not a preset in the preset folder".into());
    }
    let size = path.metadata().map_err(|e| e.to_string())?.len();
    if size > MAX_PRESET_BYTES {
        return Err("preset file is too large".into());
    }
    // Old presets carry author names in legacy encodings; the parts that run are ASCII.
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_are_written_once() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("presets");
        ensure_folder(&folder).unwrap();
        assert_eq!(list(&folder).len(), EXAMPLES.len());

        std::fs::remove_file(folder.join(EXAMPLES[0].0)).unwrap();
        ensure_folder(&folder).unwrap();
        assert_eq!(list(&folder), [EXAMPLES[1].0]);
    }

    #[test]
    fn lists_presets_in_subfolders_sorted_and_skips_other_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("pack")).unwrap();
        for name in ["b.MILK", "a.json", "notes.txt", "pack/c.milk"] {
            std::fs::write(dir.path().join(name), "x").unwrap();
        }
        assert_eq!(list(dir.path()), ["a.json", "b.MILK", "pack/c.milk"]);
    }

    #[test]
    fn reads_only_presets_inside_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("presets");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("ok.milk"), b"caf\xe9").unwrap();
        std::fs::write(folder.join("notes.txt"), "x").unwrap();
        std::fs::write(dir.path().join("outside.milk"), "x").unwrap();
        std::fs::write(
            folder.join("big.milk"),
            vec![b'x'; MAX_PRESET_BYTES as usize + 1],
        )
        .unwrap();

        assert_eq!(read(&folder, "ok.milk").unwrap(), "caf\u{fffd}");
        for bad in ["../outside.milk", "notes.txt", "big.milk", "missing.milk"] {
            assert!(read(&folder, bad).is_err(), "{bad}");
        }
    }
}
