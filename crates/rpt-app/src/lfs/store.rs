// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The local object store, where git-lfs keeps it: `<common Git dir>/lfs/objects/<aa>/<bb>/<oid>`.
//! An object only ever appears whole and checked: it is written to `lfs/tmp/` first, its SHA-256
//! and size are compared with the pointer, then it is renamed into place.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::Digest as _;

use super::{LfsPointer, object_path};
use crate::AppError;

pub fn object_file(common_dir: &Path, oid: &str) -> PathBuf {
    common_dir.join(object_path(oid))
}

/// The object is there, with the right size.
pub fn has(common_dir: &Path, pointer: &LfsPointer) -> bool {
    fs::metadata(object_file(common_dir, &pointer.oid))
        .is_ok_and(|md| md.is_file() && md.len() == pointer.size)
}

pub fn read(common_dir: &Path, pointer: &LfsPointer) -> Option<Vec<u8>> {
    let data = fs::read(object_file(common_dir, &pointer.oid)).ok()?;
    (data.len() as u64 == pointer.size).then_some(data)
}

/// Keeps `content` as an object (if it is not there yet); returns its pointer.
pub fn insert(common_dir: &Path, content: &[u8]) -> Result<LfsPointer, AppError> {
    let pointer = super::pointer::of(content);
    if has(common_dir, &pointer) {
        return Ok(pointer);
    }
    let mut w = Incoming::new(common_dir, &pointer)?;
    w.write(content)?;
    w.finish()?;
    Ok(pointer)
}

/// An object being received (download, copy): hashed while written, in place only after
/// [`Incoming::finish`] found it whole; dropped before that, nothing is left behind.
pub struct Incoming {
    tmp: PathBuf,
    file: Option<fs::File>,
    target: PathBuf,
    hasher: sha2::Sha256,
    pointer: LfsPointer,
    written: u64,
}

impl Incoming {
    pub fn new(common_dir: &Path, pointer: &LfsPointer) -> Result<Self, AppError> {
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = common_dir.join("lfs").join("tmp");
        fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!(
            "{}-{}-{}",
            pointer.oid,
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let file = fs::File::create(&tmp)?;
        Ok(Self {
            tmp,
            file: Some(file),
            target: object_file(common_dir, &pointer.oid),
            hasher: sha2::Sha256::new(),
            pointer: pointer.clone(),
            written: 0,
        })
    }

    pub fn write(&mut self, chunk: &[u8]) -> Result<(), AppError> {
        self.written += chunk.len() as u64;
        if self.written > self.pointer.size {
            return Err(AppError::Git {
                message: format!(
                    "the LFS object {} is bigger than its pointer says",
                    short(&self.pointer.oid)
                ),
            });
        }
        self.hasher.update(chunk);
        if let Some(f) = &mut self.file {
            f.write_all(chunk)?;
        }
        Ok(())
    }

    pub fn finish(mut self) -> Result<(), AppError> {
        let digest = std::mem::take(&mut self.hasher).finalize();
        let oid = super::pointer::hex(&digest);
        if self.written != self.pointer.size || oid != self.pointer.oid {
            return Err(AppError::Git {
                message: format!(
                    "the LFS object {} arrived damaged (its SHA-256 or size does not match)",
                    short(&self.pointer.oid)
                ),
            });
        }
        if let Some(f) = self.file.take() {
            f.sync_all()?;
        }
        if let Some(parent) = self.target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(&self.tmp, &self.target)?;
        Ok(())
    }
}

impl Drop for Incoming {
    fn drop(&mut self) {
        self.file.take();
        let _ = fs::remove_file(&self.tmp);
    }
}

pub fn short(oid: &str) -> &str {
    oid.get(..10).unwrap_or(oid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_appear_only_whole_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        let p = insert(dir.path(), b"hello").unwrap();
        assert_eq!(read(dir.path(), &p).unwrap(), b"hello");
        assert!(
            dir.path()
                .join(format!(
                    "lfs/objects/{}/{}/{}",
                    &p.oid[..2],
                    &p.oid[2..4],
                    p.oid
                ))
                .is_file()
        );

        let other = super::super::pointer::of(b"world");
        let mut w = Incoming::new(dir.path(), &other).unwrap();
        w.write(b"wor").unwrap();
        drop(w);
        assert!(!has(dir.path(), &other));
        let mut w = Incoming::new(dir.path(), &other).unwrap();
        w.write(b"wxrld").unwrap();
        assert!(w.finish().is_err());
        assert!(!has(dir.path(), &other));
        assert_eq!(fs::read_dir(dir.path().join("lfs/tmp")).unwrap().count(), 0);
    }
}
