//! Crash-safe persistence primitives for wallet files.
//!
//! Wallet files (`wallet.json`, `tokens.json`) hold bearer secrets that
//! cannot be re-derived, so they are never truncated in place:
//! - [`atomic_write`] writes a temp file in the same directory, fsyncs it,
//!   renames it over the target and fsyncs the directory. A crash leaves
//!   either the old or the new file, never a torn one.
//! - [`StoreLock`] is an exclusive advisory lock on `<file>.lock`, taken by
//!   every read-modify-write of a store so that concurrent writers (threads
//!   or processes) cannot lose each other's updates.
//! - [`quarantine`] copies an unreadable file aside before anyone is
//!   allowed to replace it.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use fs2::FileExt;
use tempfile::NamedTempFile;

#[cfg(test)]
thread_local! {
    /// Test hook: fail after the temp file is written but before the rename.
    static FAIL_BEFORE_RENAME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Atomically replaces `path` with `bytes`.
///
/// `mode` sets unix permissions on the new file (temp files start at 0600).
pub fn atomic_write(path: &Path, bytes: &[u8], mode: Option<u32>) -> io::Result<()> {
    let tmp = write_temp(path, bytes, mode)?;
    tmp.persist(path).map_err(|e| e.error)?;
    sync_parent(path)
}

/// Atomically creates `path` with `bytes`, failing with `AlreadyExists`
/// (and leaving the existing file untouched) if it is already there.
pub fn atomic_write_new(path: &Path, bytes: &[u8], mode: Option<u32>) -> io::Result<()> {
    let tmp = write_temp(path, bytes, mode)?;
    tmp.persist_noclobber(path).map_err(|e| e.error)?;
    sync_parent(path)
}

fn write_temp(path: &Path, bytes: &[u8], mode: Option<u32>) -> io::Result<NamedTempFile> {
    let parent = parent_dir(path);
    fs::create_dir_all(parent)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut tmp = tempfile::Builder::new()
        .prefix(&format!(".{name}."))
        .suffix(".tmp")
        .tempfile_in(parent)?;
    tmp.write_all(bytes)?;
    #[cfg(unix)]
    if let Some(mode) = mode {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    tmp.as_file().sync_all()?;
    #[cfg(test)]
    if FAIL_BEFORE_RENAME.with(|f| f.get()) {
        return Err(io::Error::other("injected failure before rename"));
    }
    Ok(tmp)
}

fn parent_dir(path: &Path) -> &Path {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// Makes a completed rename durable.
fn sync_parent(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(parent_dir(path))?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Exclusive advisory lock guarding a store file, held until dropped.
///
/// The lock lives on a sibling `<file>.lock` so that the store itself can
/// be replaced by rename while the lock is held.
pub struct StoreLock {
    file: File,
}

impl StoreLock {
    /// Blocks until the lock for `path` is acquired.
    pub fn acquire(path: &Path) -> io::Result<Self> {
        let lock_path = lock_path(path);
        fs::create_dir_all(parent_dir(&lock_path))?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)?;
        file.lock_exclusive()?;
        Ok(Self { file })
    }
}

impl Drop for StoreLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.file);
    }
}

/// The lock file used for `path`.
pub fn lock_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".lock");
    path.with_file_name(name)
}

/// Copies `path` to `<file>.<tag>-<unix_ts>` and returns the copy's path.
///
/// The original is left in place. If an identical copy with the same tag
/// already exists it is reused, so repeated reads of the same bad file do
/// not pile up backups.
pub fn quarantine(path: &Path, tag: &str) -> io::Result<PathBuf> {
    let bytes = fs::read(path)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let prefix = format!("{name}.{tag}-");
    if let Ok(entries) = fs::read_dir(parent_dir(path)) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix)
                && fs::read(entry.path()).is_ok_and(|b| b == bytes)
            {
                return Ok(entry.path());
            }
        }
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let mut dest = path.with_file_name(format!("{prefix}{ts}"));
    let mut n = 1;
    while dest.exists() {
        dest = path.with_file_name(format!("{prefix}{ts}.{n}"));
        n += 1;
    }
    atomic_write_new(&dest, &bytes, Some(0o600))?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_names(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect()
    }

    #[test]
    fn atomic_write_replaces_target() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.json");
        atomic_write(&path, b"old", None).unwrap();
        atomic_write(&path, b"new", None).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert!(tmp_names(dir.path()).is_empty());
    }

    #[test]
    fn failure_before_rename_keeps_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.json");
        atomic_write(&path, b"original", None).unwrap();

        FAIL_BEFORE_RENAME.with(|f| f.set(true));
        let res = atomic_write(&path, b"replacement", None);
        FAIL_BEFORE_RENAME.with(|f| f.set(false));

        assert!(res.is_err());
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert!(tmp_names(dir.path()).is_empty(), "temp file left behind");
    }

    #[cfg(unix)]
    #[test]
    fn unwritable_dir_keeps_original() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.json");
        atomic_write(&path, b"original", None).unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let res = atomic_write(&path, b"replacement", None);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        // Root ignores directory permissions; only assert when it applied.
        if res.is_err() {
            assert_eq!(fs::read(&path).unwrap(), b"original");
        }
        assert!(tmp_names(dir.path()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_sets_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallet.json");
        atomic_write(&path, b"k", Some(0o600)).unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn atomic_write_new_refuses_existing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wallet.json");
        atomic_write_new(&path, b"first", None).unwrap();
        let err = atomic_write_new(&path, b"second", None).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"first");
        assert!(tmp_names(dir.path()).is_empty());
    }

    #[test]
    fn quarantine_copies_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokens.json");
        fs::write(&path, b"garbage").unwrap();
        let a = quarantine(&path, "corrupt").unwrap();
        let b = quarantine(&path, "corrupt").unwrap();
        assert_eq!(a, b);
        assert_eq!(fs::read(&a).unwrap(), b"garbage");
        assert_eq!(fs::read(&path).unwrap(), b"garbage");
    }
}
