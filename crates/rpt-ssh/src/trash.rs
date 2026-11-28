// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The trash folder (`<config>/trash/`, undo contract rule 4) and atomic writes.
//!
//! - A deleted key: `trash/ssh-keys/<id>/` holds the key files under their names and
//!   `origin.json` (the folder they came from); restoring moves them back.
//! - Removed `known_hosts` lines: `trash/known_hosts/<unix-ms>-<host>.txt`, in the file's own
//!   format, so they can be appended again by hand.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rpt_app::AppError;

/// Writes `bytes` to a temporary file next to `path` and renames it over `path`.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let dir = path
        .parent()
        .ok_or_else(|| AppError::invalid(format!("{} has no folder", path.display())))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.repotailor-{}", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp)?;
        if let Ok(meta) = std::fs::metadata(path) {
            file.set_permissions(meta.permissions())?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(result?)
}

pub(crate) fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default()
}

/// A file or folder name made from `text` (fingerprints carry `/`, `+`, `=`, `:`).
pub(crate) fn safe_name(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Keeps removed `known_hosts` lines; returns the file written.
pub(crate) fn keep_known_hosts(
    trash: &Path,
    host: &str,
    lines: &[String],
) -> Result<PathBuf, AppError> {
    let dir = trash.join("known_hosts");
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(format!("{}-{}.txt", now_ms(), safe_name(host)));
    let mut text = lines.join("\n");
    text.push('\n');
    write_atomic(&file, text.as_bytes())?;
    Ok(file)
}

/// The trash folder of the key with fingerprint `id`.
pub(crate) fn key_dir(trash: &Path, id: &str) -> PathBuf {
    trash.join("ssh-keys").join(safe_name(id))
}

/// Moves `from` to `to` (rename, or copy and remove across volumes).
pub(crate) fn move_file(from: &Path, to: &Path) -> Result<(), AppError> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to)?;
    if let Ok(meta) = std::fs::metadata(from) {
        let _ = std::fs::set_permissions(to, meta.permissions());
    }
    std::fs::remove_file(from)?;
    Ok(())
}
