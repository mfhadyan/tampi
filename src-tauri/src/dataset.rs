//! Describes a dataset folder for Home and Setup: a listing, never any decoding or writing.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tampi_core::fsutil::default_dest;
use tampi_core::scan::{ClassInfo, scan};
use tampi_core::{Error, Result};

use crate::recent::Recent;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dataset {
    pub root: String,
    pub name: String,
    pub parent: String,
    pub classes: Vec<ClassInfo>,
    pub images: usize,
    pub default_dest: Option<String>,
    pub thumb: Option<String>,
}

/// Absolute with `.`/`..`-free separators and no trailing slash, without touching the disk.
pub fn absolute(p: &Path) -> Result<PathBuf> {
    let abs = std::path::absolute(p).map_err(|source| Error::Io { path: p.to_path_buf(), source })?;
    Ok(abs.components().collect())
}

fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// `(name, parent)` for display; a drive root has no name, so it shows as itself.
pub fn name_and_parent(root: &Path) -> (String, String) {
    let name = root.file_name().map_or_else(|| text(root), |n| n.to_string_lossy().into_owned());
    (name, root.parent().map(text).unwrap_or_default())
}

pub fn describe(root: &Path) -> Result<Dataset> {
    let root = absolute(root)?;
    let found = scan(&root, None)?; // NotADirectory names the path
    let (name, parent) = name_and_parent(&root);
    Ok(Dataset {
        images: found.images.len(),
        thumb: found.images.first().map(|i| text(&i.abs_path)),
        default_dest: default_dest(&root).ok().map(|d| text(&d)),
        classes: found.classes,
        root: text(&root),
        name,
        parent,
    })
}

impl From<&Dataset> for Recent {
    fn from(d: &Dataset) -> Recent {
        Recent {
            root: d.root.clone(),
            name: d.name.clone(),
            parent: d.parent.clone(),
            images: d.images,
            classes: d.classes.len(),
            thumb: d.thumb.clone(),
            missing: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn touch(p: PathBuf) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b"x").unwrap();
    }

    #[test]
    fn open_dataset_lists_classes_and_the_default_dest() {
        let t = tempfile::tempdir().unwrap();
        let ds = t.path().join("ds");
        touch(ds.join("a/x.png"));
        touch(ds.join("b/y.png"));
        let d = describe(&ds).unwrap();
        let classes: Vec<_> = d.classes.iter().map(|c| (c.name.as_str(), c.image_count)).collect();
        assert_eq!(classes, [("a", 1), ("b", 1)]);
        assert_eq!(d.images, 2);
        assert_eq!(d.name, "ds");
        assert_eq!(d.default_dest, Some(text(&t.path().join("ds_duplicates"))));
        assert!(d.thumb.is_some());
    }

    #[test]
    fn open_dataset_counts_images_in_the_root_as_their_own_class() {
        let t = tempfile::tempdir().unwrap();
        let ds = t.path().join("ds");
        touch(ds.join("x.png"));
        let d = describe(&ds).unwrap();
        assert_eq!(d.classes, [ClassInfo { name: "(root)".into(), image_count: 1 }]);
    }

    #[test]
    fn open_dataset_of_an_empty_folder_has_no_images() {
        let t = tempfile::tempdir().unwrap();
        let d = describe(t.path()).unwrap();
        assert_eq!(d.images, 0);
        assert!(d.classes.is_empty() && d.thumb.is_none());
    }

    #[test]
    fn open_dataset_refuses_a_file() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("f.png");
        touch(f.clone());
        let err = describe(&f).unwrap_err().to_string();
        assert!(err.contains("f.png"), "{err}");
    }
}
