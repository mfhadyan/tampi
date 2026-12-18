//! SQLite cache of per-image features, so a repeat scan skips decoding and the model.
//!
//! A row is valid only while the file's path, size and mtime and the features ID
//! all match. Every failure here is a cache problem, never a scan problem.

use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use rusqlite::{Connection, params};

use crate::encoder::{EMBED_DIM, Embedding};
use crate::features::TimestampSource;
use crate::pipeline::ImageFeatures;
use crate::scan::ImageEntry;
use crate::{Error, Result};

const SCHEMA_VERSION: i64 = 2;
const COLUMNS: &str = "width, height, sharpness, phash, timestamp, ts_source, embedding";

pub struct FeatureCache {
    conn: Connection,
    features_id: String,
}

fn cache_err(e: impl std::fmt::Display) -> Error {
    Error::Cache(e.to_string())
}

fn try_open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_millis(5000))?;
    conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
    conn.execute_batch("PRAGMA synchronous=NORMAL")?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version != 0 && version != SCHEMA_VERSION {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let check: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if check != "ok" {
        return Err(rusqlite::Error::InvalidQuery);
    }
    conn.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS features (
           path TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL, features_id TEXT NOT NULL,
           width INTEGER NOT NULL, height INTEGER NOT NULL, sharpness REAL NOT NULL, phash INTEGER NOT NULL,
           timestamp INTEGER NOT NULL, ts_source INTEGER NOT NULL, embedding BLOB NOT NULL
         );
         PRAGMA user_version = {SCHEMA_VERSION};"
    ))?;
    // A table left by something else with other columns fails here, not mid-scan.
    conn.prepare(&format!("SELECT path, size, mtime_ns, features_id, {COLUMNS} FROM features LIMIT 0"))
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(conn)
}

/// True only for real damage or a foreign schema. A lock, permission or I/O error is not:
/// replacing the file then could empty a live database another process has open.
fn is_damage(e: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
    match e {
        rusqlite::Error::SqliteFailure(f, _) => matches!(f.code, NotADatabase | DatabaseCorrupt),
        rusqlite::Error::InvalidQuery => true,
        _ => false,
    }
}

fn key(entry: &ImageEntry) -> Option<(String, i64, i64)> {
    let path = std::path::absolute(&entry.abs_path).ok()?.to_str()?.to_owned();
    let mtime_ns = i64::try_from(entry.mtime.duration_since(UNIX_EPOCH).ok()?.as_nanos()).ok()?;
    Some((path, i64::try_from(entry.file_size).ok()?, mtime_ns))
}

impl FeatureCache {
    /// Opens `path`, replacing a file that is damaged or from another schema version.
    pub fn open(path: &Path, features_id: &str) -> Result<FeatureCache> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(cache_err)?;
        }
        let conn = match try_open(path) {
            Ok(c) => c,
            Err(e) if is_damage(&e) => {
                for suffix in ["", "-wal", "-shm"] {
                    let mut p = path.as_os_str().to_owned();
                    p.push(suffix);
                    // Truncate rather than delete: library code never hard-deletes (tests/no_hard_delete.rs),
                    // and an empty db, -wal or -shm file is what SQLite starts a fresh database from.
                    if Path::new(&p).is_file() {
                        let _ = std::fs::write(p, b"");
                    }
                }
                try_open(path).map_err(cache_err)?
            }
            Err(e) => return Err(cache_err(e)),
        };
        Ok(FeatureCache { conn, features_id: features_id.to_owned() })
    }

    pub fn get(&self, entry: &ImageEntry) -> Option<ImageFeatures> {
        let (path, size, mtime_ns) = key(entry)?;
        let mut stmt = self
            .conn
            .prepare_cached(&format!(
                "SELECT {COLUMNS} FROM features WHERE path = ?1 AND size = ?2 AND mtime_ns = ?3 AND features_id = ?4"
            ))
            .ok()?;
        stmt.query_row(params![path, size, mtime_ns, self.features_id], |r| {
            let blob: Vec<u8> = r.get(6)?;
            if blob.len() != EMBED_DIM * 4 {
                return Err(rusqlite::Error::InvalidQuery);
            }
            let mut embedding: Embedding = [0.0; EMBED_DIM];
            for (v, b) in embedding.iter_mut().zip(blob.as_chunks::<4>().0) {
                *v = f32::from_le_bytes(*b);
            }
            Ok(ImageFeatures {
                width: r.get(0)?,
                height: r.get(1)?,
                sharpness: r.get::<_, f64>(2)? as f32,
                phash: r.get::<_, i64>(3)? as u64,
                timestamp: r.get(4)?,
                timestamp_source: if r.get::<_, i64>(5)? == 0 { TimestampSource::Exif } else { TimestampSource::Mtime },
                embedding,
            })
        })
        .ok()
    }

    /// Writes all rows in one transaction; entries that can't be keyed are skipped.
    pub fn put(&mut self, rows: &[(&ImageEntry, &ImageFeatures)]) -> Result<()> {
        let tx = self.conn.transaction().map_err(cache_err)?;
        {
            let mut stmt = tx
                .prepare_cached(&format!(
                    "INSERT OR REPLACE INTO features (path, size, mtime_ns, features_id, {COLUMNS})
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
                ))
                .map_err(cache_err)?;
            for (entry, f) in rows {
                let Some((path, size, mtime_ns)) = key(entry) else { continue };
                let blob: Vec<u8> = f.embedding.iter().flat_map(|v| v.to_le_bytes()).collect();
                let ts_source = i64::from(f.timestamp_source == TimestampSource::Mtime);
                stmt.execute(params![
                    path,
                    size,
                    mtime_ns,
                    self.features_id,
                    f.width,
                    f.height,
                    f64::from(f.sharpness),
                    f.phash as i64,
                    f.timestamp,
                    ts_source,
                    blob
                ])
                .map_err(cache_err)?;
            }
        }
        tx.commit().map_err(cache_err)
    }

    /// Deletes rows under `root` whose file is gone; rows elsewhere stay. Returns how many went.
    pub fn prune_missing(&mut self, root: &Path) -> Result<usize> {
        let root = std::path::absolute(root).map_err(cache_err)?;
        let paths: Vec<String> = {
            let mut stmt = self.conn.prepare("SELECT path FROM features").map_err(cache_err)?;
            stmt.query_map([], |r| r.get(0)).map_err(cache_err)?.collect::<rusqlite::Result<_>>().map_err(cache_err)?
        };
        let gone: Vec<&String> =
            paths.iter().filter(|p| Path::new(p).starts_with(&root) && !Path::new(p).exists()).collect();
        let tx = self.conn.transaction().map_err(cache_err)?;
        for p in &gone {
            tx.execute("DELETE FROM features WHERE path = ?1", [p]).map_err(cache_err)?;
        }
        tx.commit().map_err(cache_err)?;
        Ok(gone.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &Path) -> ImageEntry {
        ImageEntry {
            class: "a".into(),
            rel_path: "a/x.png".into(),
            abs_path: path.to_path_buf(),
            file_size: 100,
            mtime: UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        }
    }
    fn feats(seed: f32) -> ImageFeatures {
        let mut embedding = [0.0f32; EMBED_DIM];
        for (i, v) in embedding.iter_mut().enumerate() {
            *v = seed + i as f32 * 0.001;
        }
        ImageFeatures {
            width: 640,
            height: 480,
            sharpness: 12.5,
            phash: u64::MAX - 5, // top bit set: survives the i64 round trip
            timestamp: -42,
            timestamp_source: TimestampSource::Mtime,
            embedding,
        }
    }
    fn open(d: &Path) -> FeatureCache {
        FeatureCache::open(&d.join("cache.db"), "m+features-v1").unwrap()
    }

    #[test]
    fn hit_returns_what_was_put() {
        let d = tempfile::tempdir().unwrap();
        let mut c = open(d.path());
        let (e, f) = (entry(&d.path().join("x.png")), feats(0.5));
        c.put(&[(&e, &f)]).unwrap();
        assert_eq!(c.get(&e), Some(f));
    }

    #[test]
    fn changed_size_mtime_or_features_id_misses() {
        let d = tempfile::tempdir().unwrap();
        let mut c = open(d.path());
        let (e, f) = (entry(&d.path().join("x.png")), feats(0.5));
        c.put(&[(&e, &f)]).unwrap();
        assert!(c.get(&ImageEntry { file_size: 101, ..e.clone() }).is_none());
        assert!(c.get(&ImageEntry { mtime: e.mtime + Duration::from_micros(1), ..e.clone() }).is_none());
        drop(c);
        let other = FeatureCache::open(&d.path().join("cache.db"), "m+features-v2").unwrap();
        assert!(other.get(&e).is_none());
    }

    #[test]
    fn damaged_file_is_recreated() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("cache.db"), vec![0xAB; 4096]).unwrap();
        let mut c = open(d.path());
        let (e, f) = (entry(&d.path().join("x.png")), feats(1.0));
        assert!(c.get(&e).is_none());
        c.put(&[(&e, &f)]).unwrap();
        assert_eq!(c.get(&e), Some(f));
    }

    #[test]
    fn locked_file_is_left_alone() {
        let d = tempfile::tempdir().unwrap();
        let (e, f) = (entry(&d.path().join("x.png")), feats(1.0));
        open(d.path()).put(&[(&e, &f)]).unwrap();
        let other = Connection::open(d.path().join("cache.db")).unwrap();
        other.execute_batch("BEGIN EXCLUSIVE").unwrap();
        other
            .execute("INSERT INTO features VALUES ('held', 1, 1, 'm', 1, 1, 1.0, 1, 1, 0, zeroblob(1536))", [])
            .unwrap();
        // Waits out the 5 s busy timeout, then must give up without touching the file.
        assert!(matches!(FeatureCache::open(&d.path().join("cache.db"), "m+features-v1"), Err(Error::Cache(_))));
        other.execute_batch("COMMIT").unwrap();
        let rows: i64 = other.query_row("SELECT count(*) FROM features", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 2);
        assert_eq!(open(d.path()).get(&e), Some(f));
    }

    #[test]
    fn old_schema_version_is_replaced() {
        let d = tempfile::tempdir().unwrap();
        {
            let conn = Connection::open(d.path().join("cache.db")).unwrap();
            conn.execute_batch("PRAGMA user_version = 99; CREATE TABLE features (id INTEGER, blob TEXT);").unwrap();
        }
        let mut c = open(d.path());
        let (e, f) = (entry(&d.path().join("x.png")), feats(1.0));
        c.put(&[(&e, &f)]).unwrap();
        assert_eq!(c.get(&e), Some(f));
    }

    #[test]
    fn prune_drops_only_missing_files_under_root() {
        let d = tempfile::tempdir().unwrap();
        let mut paths = Vec::new();
        for p in ["A/x.png", "A/y.png", "B/z.png"] {
            let full = d.path().join(p);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(&full, b"x").unwrap();
            paths.push(full);
        }
        let mut c = open(d.path());
        let f = feats(0.1);
        let entries: Vec<ImageEntry> = paths.iter().map(|p| entry(p)).collect();
        let rows: Vec<_> = entries.iter().map(|e| (e, &f)).collect();
        c.put(&rows).unwrap();
        // Moved away, not deleted: tests/no_hard_delete.rs bans delete calls in src/.
        for (i, p) in paths[1..].iter().enumerate() {
            std::fs::rename(p, d.path().join(format!("moved{i}"))).unwrap();
        }
        assert_eq!(c.prune_missing(&d.path().join("A")).unwrap(), 1);
        assert!(c.get(&entries[0]).is_some());
        assert!(c.get(&entries[1]).is_none());
        assert!(c.get(&entries[2]).is_some(), "rows outside the root stay");
    }

    #[test]
    fn two_handles_on_one_file_both_write() {
        let d = tempfile::tempdir().unwrap();
        let (mut a, mut b) = (open(d.path()), open(d.path()));
        let (e1, e2) = (entry(&d.path().join("1.png")), entry(&d.path().join("2.png")));
        let (f1, f2) = (feats(1.0), feats(2.0));
        a.put(&[(&e1, &f1)]).unwrap();
        b.put(&[(&e2, &f2)]).unwrap();
        for c in [&a, &b] {
            assert_eq!(c.get(&e1), Some(f1.clone()));
            assert_eq!(c.get(&e2), Some(f2.clone()));
        }
    }

    #[test]
    fn pre_epoch_mtime_is_not_cached() {
        let d = tempfile::tempdir().unwrap();
        let mut c = open(d.path());
        let e = ImageEntry { mtime: UNIX_EPOCH - Duration::from_secs(1), ..entry(&d.path().join("x.png")) };
        let f = feats(1.0);
        c.put(&[(&e, &f)]).unwrap();
        assert!(c.get(&e).is_none());
    }
}
