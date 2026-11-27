//! Dataset scan: class discovery and file filtering.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

pub const ROOT_CLASS: &str = "(root)";
pub const SUPPORTED_EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

#[derive(Debug, Clone, PartialEq)]
pub struct ImageEntry {
    pub class: String,
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub file_size: u64,
    pub mtime: SystemTime,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassInfo {
    pub name: String,
    pub image_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum SkipReason {
    UnsupportedExtension,
    Symlink,
    NonUtf8Path,
    Unreadable(String),
    DecodeFailed(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkippedFile {
    pub rel_path: String,
    pub reason: SkipReason,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScanResult {
    pub classes: Vec<ClassInfo>,
    pub images: Vec<ImageEntry>,
    pub skipped: Vec<SkippedFile>,
}

/// Discover classes under `root` and list their image files.
///
/// Each immediate subfolder of `root` is a class; files directly in `root`
/// form the [`ROOT_CLASS`]. Tool and OS entries (dot-names, `_duplicates`,
/// `Thumbs.db`, `desktop.ini`) are ignored silently. Symlinks are reported as
/// skipped and never followed.
pub fn scan(root: &Path, selected: Option<&[String]>) -> Result<ScanResult> {
    let md = std::fs::metadata(root).map_err(|source| Error::Io {
        path: root.to_path_buf(),
        source,
    })?;
    if !md.is_dir() {
        return Err(Error::NotADirectory(root.to_path_buf()));
    }
    let is_selected = |class: &str| selected.is_none_or(|s| s.iter().any(|n| n == class));

    let mut top: Vec<std::fs::DirEntry> = std::fs::read_dir(root)
        .map_err(|source| Error::Io {
            path: root.to_path_buf(),
            source,
        })?
        .filter_map(|e| e.ok())
        .collect();
    top.sort_by_key(|e| e.file_name());

    let mut out = Collector {
        root,
        images: Vec::new(),
        skipped: Vec::new(),
    };
    let mut classes = Vec::new();
    let mut root_count = 0;
    let root_selected = is_selected(ROOT_CLASS);

    for entry in top {
        let name = entry.file_name();
        let Ok(ft) = entry.file_type() else {
            if root_selected {
                out.skip(&entry.path(), SkipReason::Unreadable("cannot read file type".into()));
            }
            continue;
        };
        if is_ignored(&name, ft.is_dir()) {
            continue;
        }
        if ft.is_symlink() {
            if root_selected {
                out.skip(&entry.path(), SkipReason::Symlink);
            }
        } else if ft.is_dir() {
            let Some(class) = name.to_str() else {
                if selected.is_none() {
                    out.skip(&entry.path(), SkipReason::NonUtf8Path);
                }
                continue;
            };
            let count = out.walk_class(class, &entry.path(), is_selected(class));
            classes.push(ClassInfo {
                name: class.to_string(),
                image_count: count,
            });
        } else if out.file(ROOT_CLASS, &entry.path(), root_selected) {
            root_count += 1;
        }
    }

    classes.sort_by(|a, b| a.name.cmp(&b.name));
    if root_count > 0 {
        classes.insert(
            0,
            ClassInfo {
                name: ROOT_CLASS.to_string(),
                image_count: root_count,
            },
        );
    }
    let Collector {
        mut images,
        mut skipped,
        ..
    } = out;
    images.sort_by(|a, b| (&a.class, &a.rel_path).cmp(&(&b.class, &b.rel_path)));
    skipped.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(ScanResult {
        classes,
        images,
        skipped,
    })
}

/// Names that are tool or OS bookkeeping and never reported.
fn is_ignored(name: &std::ffi::OsStr, is_dir: bool) -> bool {
    let name = name.to_string_lossy();
    name.starts_with('.')
        || (is_dir && name.eq_ignore_ascii_case("_duplicates"))
        || (!is_dir && (name.eq_ignore_ascii_case("thumbs.db") || name.eq_ignore_ascii_case("desktop.ini")))
}

fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SUPPORTED_EXTENSIONS.iter().any(|s| e.eq_ignore_ascii_case(s)))
}

struct Collector<'a> {
    root: &'a Path,
    images: Vec<ImageEntry>,
    skipped: Vec<SkippedFile>,
}

impl Collector<'_> {
    /// `root`-relative path joined with `/`; `None` if any component is not UTF-8.
    fn rel_path(&self, path: &Path) -> Option<String> {
        let rel = path.strip_prefix(self.root).ok()?;
        let parts: Option<Vec<&str>> = rel.components().map(|c| c.as_os_str().to_str()).collect();
        Some(parts?.join("/"))
    }

    fn lossy_rel_path(&self, path: &Path) -> String {
        let rel = path.strip_prefix(self.root).unwrap_or(path);
        rel.components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/")
    }

    fn skip(&mut self, path: &Path, reason: SkipReason) {
        let rel_path = self.lossy_rel_path(path);
        self.skipped.push(SkippedFile { rel_path, reason });
    }

    /// Walk one class directory; returns its image count. Images and skips are
    /// recorded only when `keep` is set.
    fn walk_class(&mut self, class: &str, dir: &Path, keep: bool) -> usize {
        let mut count = 0;
        let walker = walkdir::WalkDir::new(dir)
            .follow_links(false)
            .min_depth(1)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|e| !is_ignored(e.file_name(), e.file_type().is_dir()));
        for entry in walker {
            let entry = match entry {
                Ok(e) => e,
                Err(err) => {
                    if keep {
                        let path = err.path().unwrap_or(dir).to_path_buf();
                        self.skip(&path, SkipReason::Unreadable(err.to_string()));
                    }
                    continue;
                }
            };
            let ft = entry.file_type();
            if ft.is_symlink() {
                if keep {
                    self.skip(entry.path(), SkipReason::Symlink);
                }
            } else if ft.is_file() && self.file(class, entry.path(), keep) {
                count += 1;
            }
        }
        count
    }

    /// Classify one regular file; returns true if it is a supported image.
    fn file(&mut self, class: &str, path: &Path, keep: bool) -> bool {
        let Some(rel_path) = self.rel_path(path) else {
            if keep {
                self.skip(path, SkipReason::NonUtf8Path);
            }
            return false;
        };
        if !is_supported(path) {
            if keep {
                self.skipped.push(SkippedFile {
                    rel_path,
                    reason: SkipReason::UnsupportedExtension,
                });
            }
            return false;
        }
        let meta = std::fs::symlink_metadata(path).and_then(|m| Ok((m.len(), m.modified()?)));
        match meta {
            Ok((file_size, mtime)) => {
                if keep {
                    let abs_path = path.to_path_buf();
                    self.images.push(ImageEntry {
                        class: class.to_string(),
                        rel_path,
                        abs_path,
                        file_size,
                        mtime,
                    });
                }
                true
            }
            Err(err) => {
                if keep {
                    self.skipped.push(SkippedFile {
                        rel_path,
                        reason: SkipReason::Unreadable(err.to_string()),
                    });
                }
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(root: &Path, rel: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }
    fn rels(r: &ScanResult) -> Vec<(&str, &str)> {
        r.images
            .iter()
            .map(|e| (e.class.as_str(), e.rel_path.as_str()))
            .collect()
    }
    fn counts(r: &ScanResult) -> Vec<(&str, usize)> {
        r.classes.iter().map(|c| (c.name.as_str(), c.image_count)).collect()
    }
    fn skips(r: &ScanResult) -> Vec<(&str, &SkipReason)> {
        r.skipped.iter().map(|s| (s.rel_path.as_str(), &s.reason)).collect()
    }

    #[test]
    fn classes_are_immediate_subfolders_plus_root() {
        let d = tempfile::tempdir().unwrap();
        for f in [
            "leaf_spot/a.jpg",
            "leaf_spot/sub/b.PNG",
            "rust/c.webp",
            "top.JPEG",
            "empty_class/readme.txt",
        ] {
            touch(d.path(), f);
        }
        let r = scan(d.path(), None).unwrap();
        assert_eq!(
            rels(&r),
            vec![
                ("(root)", "top.JPEG"),
                ("leaf_spot", "leaf_spot/a.jpg"),
                ("leaf_spot", "leaf_spot/sub/b.PNG"),
                ("rust", "rust/c.webp")
            ]
        );
        assert_eq!(
            counts(&r),
            vec![("(root)", 1), ("empty_class", 0), ("leaf_spot", 2), ("rust", 1)]
        );
    }

    #[test]
    fn ignores_tool_and_os_entries() {
        let d = tempfile::tempdir().unwrap();
        for f in [
            "a/ok.jpg",
            "a/_duplicates/x.jpg",
            "_duplicates/a/y.jpg",
            ".tampi/thumbs/z.jpg",
            "a/._IMG_1.jpg",
            "a/.DS_Store",
            "a/Thumbs.db",
            "a/desktop.ini",
        ] {
            touch(d.path(), f);
        }
        let r = scan(d.path(), None).unwrap();
        assert_eq!(rels(&r), vec![("a", "a/ok.jpg")]);
        assert!(r.skipped.is_empty(), "{:?}", r.skipped);
        assert_eq!(counts(&r), vec![("a", 1)]);
    }

    #[test]
    fn unsupported_files_are_reported() {
        let d = tempfile::tempdir().unwrap();
        for f in ["a/ok.jpg", "a/notes.txt", "a/raw.CR2"] {
            touch(d.path(), f);
        }
        let r = scan(d.path(), None).unwrap();
        assert_eq!(
            skips(&r),
            vec![
                ("a/notes.txt", &SkipReason::UnsupportedExtension),
                ("a/raw.CR2", &SkipReason::UnsupportedExtension)
            ]
        );
    }

    #[test]
    fn selection_limits_images_not_class_counts() {
        let d = tempfile::tempdir().unwrap();
        for f in ["a/1.jpg", "b/2.jpg", "b/3.jpg"] {
            touch(d.path(), f);
        }
        let r = scan(d.path(), Some(&["b".to_string()])).unwrap();
        assert_eq!(rels(&r), vec![("b", "b/2.jpg"), ("b", "b/3.jpg")]);
        assert_eq!(counts(&r), vec![("a", 1), ("b", 2)]);
    }

    #[test]
    fn unicode_and_long_paths() {
        let d = tempfile::tempdir().unwrap();
        let deep = format!("long/{}/x.jpg", vec!["d".repeat(50); 5].join("/"));
        touch(d.path(), "daun_é_叶/foto_ñ.jpg");
        touch(d.path(), &deep);
        assert!(d.path().join(&deep).as_os_str().len() > 260);
        let r = scan(d.path(), None).unwrap();
        assert_eq!(
            rels(&r),
            vec![("daun_é_叶", "daun_é_叶/foto_ñ.jpg"), ("long", deep.as_str())]
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_skipped_not_followed() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "a/ok.jpg");
        std::os::unix::fs::symlink(d.path().join("a/ok.jpg"), d.path().join("a/link.jpg")).unwrap();
        std::os::unix::fs::symlink(d.path(), d.path().join("a/loop")).unwrap();
        let r = scan(d.path(), None).unwrap();
        assert_eq!(rels(&r), vec![("a", "a/ok.jpg")]);
        assert_eq!(
            skips(&r),
            vec![("a/link.jpg", &SkipReason::Symlink), ("a/loop", &SkipReason::Symlink)]
        );
    }

    #[test]
    fn root_must_be_a_directory() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "f.jpg");
        assert!(matches!(
            scan(&d.path().join("f.jpg"), None),
            Err(Error::NotADirectory(_))
        ));
    }
}
