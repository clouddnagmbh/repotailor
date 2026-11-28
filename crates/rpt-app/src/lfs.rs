// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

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
//!
//! Parts: [`pointer`] (the format), [`store`] (`.git/lfs/objects`), [`endpoint`] (server
//! discovery), `transfer` (batch API, basic transfer, over `tk-net`), [`filter`] (the content
//! filter), [`attributes`] (`track`/`untrack`), `scan` (pointers in the index and in pushed
//! commits), `progress` (the status bar).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};
use tk_git_types::GitError;
use tk_git_types::actions::GitAction;
use tk_git_types::filter::ContentFilter;

use crate::AppError;
use crate::oplog::OperationResult;

pub mod attributes;
pub mod endpoint;
pub mod filter;
pub mod pointer;
mod progress;
mod scan;
pub mod store;
mod transfer;

pub use filter::{LfsFilter, install_credentials};
/// What [`install_credentials`] takes.
pub use tk_git::{CredentialSource, Credentials};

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

/// The content filter RepoTailor opens every repository with (`crate::git::profile`): Git LFS.
pub fn content_filter() -> Option<Arc<dyn ContentFilter>> {
    static FILTER_ONCE: OnceLock<Arc<dyn ContentFilter>> = OnceLock::new();
    Some(FILTER_ONCE.get_or_init(|| Arc::new(LfsFilter)).clone())
}

fn open_git(worktree: &Path) -> Result<gix::Repository, AppError> {
    gix::open(worktree).map_err(|e| AppError::Git {
        message: format!("cannot open the Git repository: {e}"),
    })
}

fn workdir_of(repo: &gix::Repository) -> Result<PathBuf, AppError> {
    repo.workdir()
        .map(Path::to_path_buf)
        .ok_or_else(|| AppError::invalid("a bare repository has no working files"))
}

fn attributes_text(workdir: &Path) -> String {
    std::fs::read_to_string(workdir.join(".gitattributes")).unwrap_or_default()
}

/// The working file holds the content of `pointer` (not the pointer itself).
fn holds_content(file: &Path, pointer: &LfsPointer) -> bool {
    let Ok(md) = std::fs::metadata(file) else {
        return false;
    };
    if !md.is_file() || md.len() != pointer.size {
        return false;
    }
    if md.len() as usize >= pointer::MAX_POINTER {
        return true;
    }
    std::fs::read(file).is_ok_and(|d| pointer::parse(&d).is_none())
}

/// The working file holds exactly this pointer.
fn holds_pointer(file: &Path, pointer: &LfsPointer) -> bool {
    std::fs::read(file).is_ok_and(|d| pointer::parse(&d).as_ref() == Some(pointer))
}

/// The LFS view: patterns, the files of the index that are pointers, the endpoint.
pub fn status(worktree: &Path) -> Result<LfsStatus, AppError> {
    let repo = open_git(worktree)?;
    let workdir = workdir_of(&repo)?;
    let common = repo.common_dir().to_path_buf();
    let patterns = attributes::patterns(&attributes_text(&workdir));
    let used = !patterns.is_empty() || common.join("lfs").is_dir();
    let mut files = Vec::new();
    if used {
        for (path, p, _) in scan::index_pointers(&repo)? {
            let file = workdir.join(&path);
            files.push(LfsFile {
                path: format!("/{path}"),
                downloaded: store::has(&common, &p),
                checked_out: holds_content(&file, &p),
                pointer: p,
            });
        }
    }
    Ok(LfsStatus {
        enabled: !patterns.is_empty() || !files.is_empty(),
        patterns,
        files,
        endpoint: if used {
            endpoint::discover(&workdir, None)
                .ok()
                .flatten()
                .map(|e| e.shown())
        } else {
            None
        },
    })
}

/// The transfer running in the repository, if any.
pub fn progress(worktree: &Path) -> Result<Option<LfsProgress>, AppError> {
    let repo = open_git(worktree)?;
    Ok(progress::current(repo.common_dir()))
}

fn io(e: std::io::Error) -> GitError {
    GitError::Io(e.to_string())
}

/// Writes `data` to `file` in one step (a file next to it, renamed), keeping its permissions.
fn replace_file(file: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = file.with_file_name(format!(
        ".{}.repotailor-lfs",
        file.file_name().and_then(|n| n.to_str()).unwrap_or("file")
    ));
    let perms = std::fs::metadata(file)?.permissions();
    std::fs::write(&tmp, data)?;
    std::fs::set_permissions(&tmp, perms)?;
    std::fs::rename(&tmp, file).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

fn logged(
    worktree: &Path,
    action: &str,
    summary: &str,
    change: impl FnOnce(&tk_git::Repo) -> Result<String, GitError>,
) -> Result<OperationResult, AppError> {
    let (message, operation) = crate::undo::record(
        worktree,
        action,
        summary,
        None,
        |rec| {
            let repo = crate::git::open(worktree)?;
            let (message, entry) = repo.record(action, summary, true, change)?;
            rec.step(entry.as_ref())?;
            Ok(message)
        },
        |m| m.clone(),
    )?;
    let operation = operation.ok_or_else(|| AppError::Git {
        message: "There is no operation log, so nothing was changed.".into(),
    })?;
    Ok(OperationResult {
        message,
        operation,
        reload: true,
        outcome: None,
    })
}

fn plural(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

/// Downloads the objects of `paths` (empty: every LFS file) and writes the working files that
/// still hold their pointer (one operation).
pub fn pull(worktree: &Path, paths: &[String]) -> Result<OperationResult, AppError> {
    let repo = open_git(worktree)?;
    let workdir = workdir_of(&repo)?;
    let common = repo.common_dir().to_path_buf();
    let wanted: Vec<(String, LfsPointer)> = scan::index_pointers(&repo)?
        .into_iter()
        .filter(|(path, _, _)| {
            paths.is_empty()
                || paths
                    .iter()
                    .any(|p| p.trim_start_matches('/') == path.as_str())
        })
        .filter(|(path, p, _)| holds_pointer(&workdir.join(path), p))
        .map(|(path, p, _)| (path, p))
        .collect();
    if wanted.is_empty() {
        return Err(AppError::invalid(
            "Every LFS file asked for is already in the working tree.",
        ));
    }
    // Downloading only adds objects to `.git/lfs/objects` (by content, like a fetch adds Git
    // objects); the operation is writing the working files.
    let pointers: Vec<LfsPointer> = wanted.iter().map(|(_, p)| p.clone()).collect();
    filter::fetch(&workdir, &common, &pointers, true)?;
    if !pointers.iter().any(|p| store::has(&common, p)) {
        return Err(AppError::Git {
            message: format!(
                "Could not download {}: the LFS server cannot be reached or refused (the pointers stay).",
                plural(wanted.len(), "LFS file")
            ),
        });
    }
    let summary = format!("Download {}", plural(wanted.len(), "LFS file"));
    logged(worktree, ACTION_PULL, &summary, |r| {
        let mut written = Vec::new();
        for (path, p) in &wanted {
            let file = workdir.join(path);
            if let Some(content) = store::read(&common, p)
                && holds_pointer(&file, p)
            {
                replace_file(&file, &content).map_err(io)?;
                written.push(path.clone());
            }
        }
        if written.is_empty() {
            return Err(GitError::Failed(
                "the LFS files changed meanwhile; nothing was written".into(),
            ));
        }
        // The index keeps the same blobs; staging them again refreshes their file stats.
        r.stage(&written)?;
        let missing = wanted.len() - written.len();
        Ok(if missing == 0 {
            format!("Downloaded {}.", plural(written.len(), "LFS file"))
        } else {
            format!(
                "Downloaded {}; {} could not be downloaded and still show their pointer.",
                plural(written.len(), "LFS file"),
                missing
            )
        })
    })
}

fn checked_pattern(pattern: &str) -> Result<&str, AppError> {
    let p = pattern.trim();
    if p.is_empty() || p.contains(['\n', '\r']) {
        return Err(AppError::invalid("Enter a file pattern such as *.psd."));
    }
    Ok(p)
}

fn change_attributes(
    worktree: &Path,
    action: &str,
    summary: &str,
    message: String,
    next: impl FnOnce(&str) -> Option<String>,
    unchanged: String,
) -> Result<OperationResult, AppError> {
    let repo = open_git(worktree)?;
    let file = workdir_of(&repo)?.join(".gitattributes");
    let text = attributes_text(file.parent().unwrap_or(worktree));
    let new = next(&text).ok_or_else(|| AppError::invalid(unchanged))?;
    logged(worktree, action, summary, |_| {
        if file.exists() {
            replace_file(&file, new.as_bytes()).map_err(io)?;
        } else {
            std::fs::write(&file, new.as_bytes()).map_err(io)?;
        }
        Ok(message)
    })
}

/// `git lfs track <pattern>` (one operation, undo restores `.gitattributes`).
pub fn track(worktree: &Path, pattern: &str) -> Result<OperationResult, AppError> {
    let p = checked_pattern(pattern)?;
    change_attributes(
        worktree,
        ACTION_TRACK,
        &format!("Track {p} with LFS"),
        format!("{p} is stored with LFS from the next commit on."),
        |text| attributes::track(text, p),
        format!("{p} is already tracked by LFS."),
    )
}

/// `git lfs untrack <pattern>` (one operation, undo restores `.gitattributes`).
pub fn untrack(worktree: &Path, pattern: &str) -> Result<OperationResult, AppError> {
    let p = checked_pattern(pattern)?;
    change_attributes(
        worktree,
        ACTION_UNTRACK,
        &format!("Stop tracking {p} with LFS"),
        format!("{p} is no longer stored with LFS."),
        |text| attributes::untrack(text, p),
        format!("{p} is not tracked by LFS."),
    )
}

/// The service of the app, the CLI and the MCP server.
pub struct GitLfs;

impl LfsService for GitLfs {
    fn status(&self, worktree: &Path) -> Result<LfsStatus, AppError> {
        status(worktree)
    }
    fn pull(&self, worktree: &Path, paths: &[String]) -> Result<OperationResult, AppError> {
        pull(worktree, paths)
    }
    fn track(&self, worktree: &Path, pattern: &str) -> Result<OperationResult, AppError> {
        track(worktree, pattern)
    }
    fn untrack(&self, worktree: &Path, pattern: &str) -> Result<OperationResult, AppError> {
        untrack(worktree, pattern)
    }
    fn progress(&self, worktree: &Path) -> Result<Option<LfsProgress>, AppError> {
        progress(worktree)
    }
}

/// Seam in every push of `crate::sync::Writer` (push and publish): uploads the LFS objects the
/// remote lacks before the refs are sent (git-lfs `pre-push`); a failed upload stops the push.
/// A repository that never used LFS costs one look at `.gitattributes`.
pub fn before_push(worktree: &Path, action: &GitAction) -> Result<(), AppError> {
    let repo = open_git(worktree)?;
    let workdir = workdir_of(&repo)?;
    let common = repo.common_dir().to_path_buf();
    if !common.join("lfs").is_dir() && !attributes_text(&workdir).contains("filter=lfs") {
        return Ok(());
    }
    let config = repo.config_snapshot();
    let (branch, remote) = match action {
        GitAction::Push => {
            let Some(branch) = repo
                .head_name()
                .ok()
                .flatten()
                .map(|n| n.shorten().to_string())
            else {
                return Ok(());
            };
            let remote = endpoint::default_remote(&config, Some(&branch));
            (branch, remote)
        }
        GitAction::Publish { branch, remote } => (branch.clone(), remote.clone()),
        _ => return Ok(()),
    };
    let Some(tip) = repo
        .try_find_reference(format!("refs/heads/{branch}").as_str())
        .ok()
        .flatten()
        .and_then(|mut r| r.peel_to_id().ok())
        .map(|id| id.detach())
    else {
        return Ok(());
    };
    let mut known = Vec::new();
    if let Ok(refs) = repo.references()
        && let Ok(all) = refs.prefixed(format!("refs/remotes/{remote}/").as_str())
    {
        for mut r in all.flatten() {
            if let Ok(id) = r.peel_to_id() {
                known.push(id.detach());
            }
        }
    }
    let pointers = scan::pushed_pointers(&repo, tip, known)?;
    if pointers.is_empty() {
        return Ok(());
    }
    let endpoint = endpoint::discover(&workdir, Some(&remote))?.ok_or_else(|| {
        AppError::invalid(format!(
            "cannot push LFS files: there is no remote {remote}"
        ))
    })?;
    let creds = filter::credentials();
    transfer::Client {
        endpoint: &endpoint,
        credentials: creds.as_ref(),
        ssh: crate::ssh::connector_for(&workdir),
        common_dir: &common,
        refname: Some(format!("refs/heads/{branch}")),
    }
    .upload(&pointers, &progress::Progress::of(&common))
}

#[cfg(test)]
mod tests {
    #[test]
    fn objects_live_where_git_lfs_puts_them() {
        let oid = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
        assert_eq!(super::object_path(oid), format!("lfs/objects/4d/7a/{oid}"));
    }
}
