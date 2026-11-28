// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand B: the index operations (stage, unstage, chosen lines) and the way back from a
//! discard. The work itself is the kit's (`tk_git::Repo::{index_diff, stage, stage_patch, ...}`);
//! this module opens the repository with RepoTailor's profile and adds what the kit has no name
//! for: finding the backup point `discard_patch` left behind and restoring the file from it.
//!
//! Undo classes (`undo.rs`): staging and unstaging are `Inverse` (the opposite command), and
//! discarding is `Trash`: the kit writes the file as it was to `refs/repotailor/backup/<unix>/
//! discard[-n]` first, [`restore_discard`] brings it back through the action `RestoreFiles`
//! (which itself keeps a backup and a journal entry, so even a restore can be undone).
//!
//! Wave 2 (strand B): each of them runs as one operation in the operation log with a snapshot
//! before it, and the kit journals it ([`tk_git::Repo::record`]), so `UndoApi.undo` takes it
//! back exactly (index with its stages, the files a discard wrote) and its undo is the redo.

use std::path::{Path, PathBuf};

use tk_git::{ActionOptions, NoCredentials};
use tk_git_types::actions::GitAction;
use tk_git_types::index::{GitIndexDiff, GitPatch, GitPatchSide};

use crate::AppError;
use crate::git::{NAMESPACE, open};

type Result<T> = std::result::Result<T, AppError>;

pub fn index_diff(worktree: &Path, path: &str, side: GitPatchSide) -> Result<GitIndexDiff> {
    Ok(open(worktree)?.index_diff(path, side)?)
}

pub fn stage(worktree: &Path, paths: &[String]) -> Result<()> {
    let what = files_word(paths);
    logged(worktree, "stage", &format!("Staged {what}."), false, |r| {
        r.stage(paths)
    })
}

pub fn unstage(worktree: &Path, paths: &[String]) -> Result<()> {
    let what = files_word(paths);
    logged(
        worktree,
        "unstage",
        &format!("Unstaged {what}."),
        false,
        |r| r.unstage(paths),
    )
}

pub fn stage_patch(worktree: &Path, patch: &GitPatch) -> Result<()> {
    let summary = format!("Staged lines of {}.", shown(&patch.path));
    logged(worktree, "stage-patch", &summary, false, |r| {
        r.stage_patch(patch)
    })
}

pub fn unstage_patch(worktree: &Path, patch: &GitPatch) -> Result<()> {
    let summary = format!("Unstaged lines of {}.", shown(&patch.path));
    logged(worktree, "unstage-patch", &summary, false, |r| {
        r.unstage_patch(patch)
    })
}

/// Takes the chosen lines out of the working file. The kit keeps the file as it was under a
/// backup ref first; [`restore_discard`] finds it again.
pub fn discard_patch(worktree: &Path, patch: &GitPatch) -> Result<()> {
    let summary = format!("Discarded lines of {}.", shown(&patch.path));
    logged(worktree, "discard-patch", &summary, true, |r| {
        r.discard_patch(patch)
    })
}

fn shown(path: &str) -> &str {
    path.trim_start_matches('/')
}

fn files_word(paths: &[String]) -> String {
    match paths {
        [one] => shown(one).to_owned(),
        many => format!("{} files", many.len()),
    }
}

/// Runs the index command `change` as one operation (wave 2, strand B): the kit journals it
/// ([`tk_git::Repo::record`]: index, refs and, with `files`, the working files), the operation
/// log keeps a snapshot before it, and `UndoApi.undo` takes it back exactly. Without an
/// operation log it runs as in wave 1.
fn logged(
    worktree: &Path,
    tag: &str,
    summary: &str,
    files: bool,
    change: impl FnOnce(&tk_git::Repo) -> std::result::Result<(), tk_git_types::GitError>,
) -> Result<()> {
    let repo = open(worktree)?;
    if crate::undo::operation_log().is_none() {
        return Ok(change(&repo)?);
    }
    crate::undo::record(
        worktree,
        tag,
        summary,
        None,
        |rec| {
            let (_, entry) = repo.record(tag, summary, files, change)?;
            rec.step(entry.as_ref())
        },
        |_| summary.to_owned(),
    )?;
    Ok(())
}

/// Puts `path` (repository-relative, with or without a leading `/`) back to what the most recent
/// discard of lines in it removed. The file as it is now is kept first (action `RestoreFiles`:
/// backup ref and journal entry), so nothing the user typed since is lost either.
pub fn restore_discard(worktree: &Path, path: &str) -> Result<()> {
    let repo = open(worktree)?;
    let wanted = path.trim_start_matches('/');
    let backups = discard_backups(&repo, worktree)?;
    let Some(name) = backups.iter().rev().find(|name| {
        repo.commit_info(name)
            .is_ok_and(|c| c.message.contains(&format!("discarding lines of {wanted}")))
    }) else {
        return Err(AppError::not_found(format!(
            "There is no saved copy of discarded lines in {wanted}."
        )));
    };
    let action = GitAction::RestoreFiles {
        rev: name.clone(),
        paths: vec![wanted.to_owned()],
    };
    let opts = ActionOptions {
        unsaved: false,
        credentials: &NoCredentials,
        identity: None,
    };
    let summary = format!("Brought back the discarded lines of {wanted}.");
    if crate::undo::operation_log().is_none() {
        repo.apply(&action, &opts)?;
        return Ok(());
    }
    crate::undo::record(
        worktree,
        "restore-discard",
        &summary,
        None,
        |rec| {
            let done = repo.apply(&action, &opts)?;
            rec.step(done.undo.as_ref())
        },
        |_| summary.clone(),
    )?;
    Ok(())
}

/// The refs `refs/<namespace>/backup/<unix>/discard[-n]`, oldest first. Backups are not part of
/// `Repo::refs`, so they are read from the ref store: loose files and `packed-refs`.
fn discard_backups(_repo: &tk_git::Repo, worktree: &Path) -> Result<Vec<String>> {
    let git_dir = common_git_dir(worktree)?;
    let prefix = format!("refs/{}/backup/", NAMESPACE.name());
    let mut names = Vec::new();
    collect_loose(&git_dir, &git_dir.join(&prefix), &mut names);
    if let Ok(packed) = std::fs::read_to_string(git_dir.join("packed-refs")) {
        for line in packed.lines() {
            if let Some((_, name)) = line.split_once(' ')
                && name.starts_with(&prefix)
                && !names.iter().any(|n| n == name)
            {
                names.push(name.to_owned());
            }
        }
    }
    let mut keyed: Vec<((i64, u32), String)> = names
        .into_iter()
        .filter_map(|n| {
            let rest = n.strip_prefix(&prefix)?;
            let (unix, what) = rest.split_once('/')?;
            let nth = match what.strip_prefix("discard")? {
                "" => 0,
                s => s.strip_prefix('-')?.parse().ok()?,
            };
            Some(((unix.parse().ok()?, nth), n))
        })
        .collect();
    keyed.sort();
    Ok(keyed.into_iter().map(|(_, n)| n).collect())
}

fn collect_loose(git_dir: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_loose(git_dir, &p, out);
        } else if let Ok(rel) = p.strip_prefix(git_dir) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// The folder that holds `refs/`: `.git`, or for a linked working tree the common directory.
fn common_git_dir(worktree: &Path) -> Result<PathBuf> {
    let dot_git = worktree.join(".git");
    let io = |e: std::io::Error| AppError::Io {
        message: e.to_string(),
    };
    let dir = if dot_git.is_file() {
        let text = std::fs::read_to_string(&dot_git).map_err(io)?;
        let target = text.trim().strip_prefix("gitdir:").map(str::trim);
        PathBuf::from(target.ok_or_else(|| AppError::invalid("unreadable .git file"))?)
    } else {
        dot_git
    };
    match std::fs::read_to_string(dir.join("commondir")) {
        Ok(rel) => Ok(dir.join(rel.trim())),
        Err(_) => Ok(dir),
    }
}
