// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Git LFS (wave 3, strand E; interface): an own client of the batch API over `tk-net`, no
//! `git-lfs` at run time.
//!
//! - Pointer files (spec v1, [`POINTER_VERSION`]) are what Git stores; the content lives in
//!   `.git/lfs/objects/<aa>/<bb>/<oid>` ([`object_path`]), checked by SHA-256.
//! - Smudge on checkout, switch, clone and pull and clean on commit go through the kit's content
//!   filter seam (tailor-kit `w3/content-filter`, `filter=lfs` in `.gitattributes`); strand E adds
//!   the one line `.with_content_filter(…)` to `crate::git::open`.
//! - Before a push the objects the remote lacks are uploaded ([`before_push`], called by every
//!   push of `crate::sync::Writer`); a failed upload stops the push.
//! - Without the object (offline, not downloaded) the pointer stays with a hint, never a
//!   broken file. Downloading only fills the object cache; `lfs_pull` also writes the working
//!   files and is an operation.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::actions::GitAction;

use crate::AppError;
use crate::oplog::OperationResult;

/// First line of every pointer file.
pub const POINTER_VERSION: &str = "version https://git-lfs.github.com/spec/v1";
/// The attribute value that routes a file through LFS (`filter=lfs diff=lfs merge=lfs -text`).
pub const FILTER: &str = "lfs";
/// The operation-log tags.
pub const ACTION_PULL: &str = "lfs-pull";
pub const ACTION_TRACK: &str = "lfs-track";
pub const ACTION_UNTRACK: &str = "lfs-untrack";

/// Where the object `oid` (64 hex digits) lives, relative to the common Git dir.
pub fn object_path(oid: &str) -> String {
    let a = oid.get(0..2).unwrap_or("00");
    let b = oid.get(2..4).unwrap_or("00");
    format!("lfs/objects/{a}/{b}/{oid}")
}

/// A pointer file's content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsPointer {
    /// SHA-256, 64 hex digits.
    pub oid: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsFile {
    /// Repository-relative, leading `/`.
    pub path: String,
    pub pointer: LfsPointer,
    /// The object is in `.git/lfs/objects`.
    pub downloaded: bool,
    /// The working file holds the content (not the pointer).
    pub checked_out: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LfsStatus {
    /// Some `.gitattributes` routes files through LFS.
    pub enabled: bool,
    /// Patterns with `filter=lfs`, as in `.gitattributes`.
    pub patterns: Vec<String>,
    pub files: Vec<LfsFile>,
    /// The batch endpoint (`<remote>/info/lfs` or `lfs.url`), credentials never included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LfsDirection {
    Download,
    Upload,
}

/// A transfer that runs (the status bar polls it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsProgress {
    pub direction: LfsDirection,
    pub files_done: u32,
    pub files: u32,
    pub bytes_done: u64,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
}

/// What the app, the CLI and the MCP server call (strand E).
pub trait LfsService: Send + Sync {
    fn status(&self, worktree: &Path) -> Result<LfsStatus, AppError>;
    /// Downloads the objects of `paths` (empty: all) and writes them into the working tree.
    fn pull(&self, worktree: &Path, paths: &[String]) -> Result<OperationResult, AppError>;
    /// Adds `pattern` with `filter=lfs diff=lfs merge=lfs -text` to `.gitattributes`.
    fn track(&self, worktree: &Path, pattern: &str) -> Result<OperationResult, AppError>;
    fn untrack(&self, worktree: &Path, pattern: &str) -> Result<OperationResult, AppError>;
    fn progress(&self, worktree: &Path) -> Result<Option<LfsProgress>, AppError>;
}

/// Seam in every push of `crate::sync::Writer` (push and publish): uploads the LFS objects the
/// remote lacks before the refs are sent. Body: nothing to do, until strand E lands.
pub fn before_push(worktree: &Path, action: &GitAction) -> Result<(), AppError> {
    let _ = (worktree, action);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn objects_live_where_git_lfs_puts_them() {
        let oid = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
        assert_eq!(super::object_path(oid), format!("lfs/objects/4d/7a/{oid}"));
    }
}
