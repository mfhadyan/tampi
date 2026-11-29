//! Path helpers and destination safety checks for the cleanup commands.

use std::path::{Path, PathBuf};

use crate::{Error, Result};

/// Canonical form of `p`, which may not exist yet: its nearest existing
/// ancestor is canonicalized and the missing components are appended.
pub fn resolve(p: &Path) -> Option<PathBuf> {
    let abs = std::path::absolute(p).ok()?;
    let mut existing = abs.as_path();
    let mut missing = Vec::new();
    while !existing.exists() {
        missing.push(existing.file_name()?);
        existing = existing.parent()?;
    }
    let mut resolved = std::fs::canonicalize(existing).ok()?;
    resolved.extend(missing.iter().rev());
    Some(resolved)
}

/// Whether `path` is `root` or lies under it. Neither has to exist yet: both go through [`resolve`].
///
/// Callers use this to refuse a path, so it fails closed: when either path cannot be resolved, the answer is
/// `true` (inside), and the caller refuses.
pub fn is_inside(path: &Path, root: &Path) -> bool {
    match (resolve(path), resolve(root)) {
        (Some(p), Some(r)) => p.starts_with(r),
        _ => true,
    }
}

/// `path` in the form two paths compare equal by on this platform's file system: lower-cased on Windows, whose
/// file systems ignore case, unchanged elsewhere.
// shortcut: Unicode lower-casing stands in for NTFS's own case table; they agree on common scripts.
pub fn path_key(path: &str) -> String {
    if cfg!(windows) { path.to_lowercase() } else { path.to_string() }
}

/// Joins a `/`-separated report path onto `base`, one component at a time.
pub fn join_rel(base: &Path, rel: &str) -> PathBuf {
    let mut out = base.to_path_buf();
    out.extend(rel.split('/'));
    out
}

/// Whether `a` and `b` are on the same volume. `b` may not exist yet: its
/// nearest existing ancestor is compared.
pub fn same_volume(a: &Path, b: &Path) -> Result<bool> {
    let a = existing_ancestor(a)?;
    let b = existing_ancestor(b)?;
    volume_eq(&a, &b)
}

/// Canonical path of `p`'s nearest existing ancestor (`p` itself if it exists).
fn existing_ancestor(p: &Path) -> Result<PathBuf> {
    let io = |source| Error::Io { path: p.to_path_buf(), source };
    let abs = std::path::absolute(p).map_err(io)?;
    let mut existing = abs.as_path();
    while !existing.exists() {
        existing =
            existing.parent().ok_or_else(|| Error::Cleanup(format!("no existing ancestor for {}", p.display())))?;
    }
    std::fs::canonicalize(existing).map_err(io)
}

#[cfg(windows)]
fn volume_eq(a: &Path, b: &Path) -> Result<bool> {
    use std::path::Component;

    let prefix = |p: &Path| match p.components().next() {
        Some(Component::Prefix(x)) => Some(x.as_os_str().to_string_lossy().to_lowercase()),
        _ => None,
    };
    Ok(prefix(a) == prefix(b))
}

#[cfg(unix)]
fn volume_eq(a: &Path, b: &Path) -> Result<bool> {
    use std::os::unix::fs::MetadataExt;

    let dev =
        |p: &Path| std::fs::metadata(p).map(|m| m.dev()).map_err(|source| Error::Io { path: p.to_path_buf(), source });
    Ok(dev(a)? == dev(b)?)
}

/// The default duplicates folder: `<root parent>/<root name>_duplicates`.
pub fn default_dest(root: &Path) -> Result<PathBuf> {
    let (Some(parent), Some(name)) = (root.parent(), root.file_name()) else {
        return Err(Error::Cleanup(format!(
            "cannot derive a duplicates folder next to {}; pass --to <folder>",
            root.display()
        )));
    };
    let mut dir = name.to_os_string();
    dir.push("_duplicates");
    Ok(parent.join(dir))
}

/// Checks that `dest` is a safe place to move duplicates out of `root`: not
/// inside it, not containing it, and on the same drive. A path that cannot be
/// resolved is refused.
pub fn check_destination(root: &Path, dest: &Path) -> Result<()> {
    if !root.is_dir() {
        return Err(Error::Cleanup(format!("dataset root {} is not a directory", root.display())));
    }
    let resolved = |p: &Path| {
        resolve(p).ok_or_else(|| {
            Error::Cleanup(format!("cannot resolve {}; check that it and its parent folders can be read", p.display()))
        })
    };
    let (r, d) = (resolved(root)?, resolved(dest)?);
    if d.starts_with(&r) {
        return Err(Error::Cleanup(format!("{} is inside the dataset; choose a folder outside it", dest.display())));
    }
    if r.starts_with(&d) {
        return Err(Error::Cleanup(format!("{} contains the dataset; choose a folder that does not", dest.display())));
    }
    if !same_volume(root, dest)? {
        return Err(Error::Cleanup(format!(
            "{} is on another drive than the dataset; files are only moved, never copied, so pick a folder on the same drive",
            dest.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn join_rel_splits_on_slash() {
        assert_eq!(join_rel(Path::new("base"), "a/b/c.jpg"), Path::new("base").join("a").join("b").join("c.jpg"));
    }

    #[test]
    fn default_dest_is_a_sibling() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Original images");
        assert_eq!(default_dest(&root).unwrap(), tmp.path().join("Original images_duplicates"));
    }

    #[test]
    fn default_dest_refuses_a_drive_root() {
        #[cfg(windows)]
        let root = Path::new("C:\\");
        #[cfg(unix)]
        let root = Path::new("/");
        let err = default_dest(root).unwrap_err();
        assert!(matches!(err, Error::Cleanup(_)));
        assert!(err.to_string().contains("--to"), "{err}");
    }

    #[test]
    fn check_destination_accepts_a_sibling_that_does_not_exist_yet() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ds");
        std::fs::create_dir(&root).unwrap();
        check_destination(&root, &tmp.path().join("ds_duplicates")).unwrap();
    }

    #[test]
    fn check_destination_refuses_inside_root() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ds");
        std::fs::create_dir(&root).unwrap();
        let err = check_destination(&root, &root.join("dupes")).unwrap_err();
        assert!(err.to_string().contains("inside the dataset"), "{err}");
    }

    #[test]
    fn check_destination_refuses_a_parent_of_root() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("ds");
        std::fs::create_dir(&root).unwrap();
        let err = check_destination(&root, tmp.path()).unwrap_err();
        assert!(err.to_string().contains("contains the dataset"), "{err}");
    }

    #[test]
    fn check_destination_refuses_a_missing_root() {
        let tmp = tempfile::tempdir().unwrap();
        let err = check_destination(&tmp.path().join("nope"), &tmp.path().join("d")).unwrap_err();
        assert!(err.to_string().contains("dataset root"), "{err}");
    }

    #[test]
    fn is_inside_works_on_folders_that_do_not_exist_yet() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("not").join("yet");
        assert!(is_inside(&root.join("x.json"), &root));
        assert!(is_inside(&root, &root));
        assert!(!is_inside(&tmp.path().join("x.json"), &root));
    }

    #[test]
    fn same_volume_is_true_within_a_tempdir() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(same_volume(tmp.path(), &tmp.path().join("not").join("yet")).unwrap());
    }
}
