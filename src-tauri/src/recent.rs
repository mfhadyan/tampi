//! The recent-folders list, a small JSON file in the app's config folder. Pure: works on a file path.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tampi_core::fsutil::path_key;

const MAX: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recent {
    pub root: String,
    pub name: String,
    pub parent: String,
    pub images: usize,
    pub classes: usize,
    pub thumb: Option<String>,
    /// Recomputed on every load; the stored value means nothing.
    #[serde(default)]
    pub missing: bool,
}

/// A missing or corrupt file is an empty list.
pub fn load(file: &Path) -> Vec<Recent> {
    let mut list: Vec<Recent> =
        fs::read_to_string(file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    for r in &mut list {
        r.missing = !Path::new(&r.root).is_dir();
    }
    list
}

/// `entry` first, any older entry for the same folder dropped, at most eight kept.
pub fn remember(mut list: Vec<Recent>, entry: Recent) -> Vec<Recent> {
    let key = path_key(&entry.root);
    list.retain(|r| path_key(&r.root) != key);
    list.insert(0, entry);
    list.truncate(MAX);
    list
}

/// Edits the list only; the folder itself is never touched.
pub fn forget(mut list: Vec<Recent>, root: &str) -> Vec<Recent> {
    let key = path_key(root);
    list.retain(|r| path_key(&r.root) != key);
    list
}

pub fn save(file: &Path, list: &[Recent]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(file, serde_json::to_string_pretty(list)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(root: &str) -> Recent {
        Recent {
            root: root.into(),
            name: root.into(),
            parent: String::new(),
            images: 1,
            classes: 1,
            thumb: None,
            missing: false,
        }
    }

    #[test]
    fn remember_puts_newest_first_without_duplicates() {
        let list = remember(remember(remember(vec![], entry("a")), entry("b")), entry("a"));
        let roots: Vec<_> = list.iter().map(|r| r.root.as_str()).collect();
        assert_eq!(roots, ["a", "b"]);
    }

    #[test]
    fn remember_keeps_at_most_eight() {
        let list = (0..12).fold(vec![], |l, i| remember(l, entry(&format!("r{i}"))));
        assert_eq!(list.len(), 8);
        assert_eq!(list[0].root, "r11");
    }

    #[test]
    fn forget_drops_only_the_list_entry() {
        let list = forget(vec![entry("a"), entry("b")], "a");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].root, "b");
    }

    #[test]
    fn load_marks_missing_folders() {
        let t = tempfile::tempdir().unwrap();
        let here = t.path().join("here");
        fs::create_dir(&here).unwrap();
        let file = t.path().join("cfg").join("recent.json");
        save(&file, &[entry(here.to_str().unwrap()), entry(t.path().join("gone").to_str().unwrap())]).unwrap();
        let missing: Vec<_> = load(&file).iter().map(|r| r.missing).collect();
        assert_eq!(missing, [false, true]);
    }

    #[test]
    fn load_of_a_corrupt_file_is_empty() {
        let t = tempfile::tempdir().unwrap();
        let file = t.path().join("recent.json");
        fs::write(&file, "{ not json").unwrap();
        assert!(load(&file).is_empty());
        assert!(load(&t.path().join("none.json")).is_empty());
    }
}
