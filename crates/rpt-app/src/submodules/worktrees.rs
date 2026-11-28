// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Linked worktrees as `git worktree add` and `git worktree remove` make them: the admin folder
//! `.git/worktrees/<name>` (`HEAD`, `commondir`, `gitdir`, `index`), the folder's `.git` file
//! pointing there (absolute paths, like Git), and the checked-out files.

use std::fs;
use std::path::{Path, PathBuf};

use tk_git::state::{CaptureOptions, RefValue, StateExpected, StateTarget};

use super::files::{self, Result};
use crate::AppError;

fn common(worktree: &Path) -> Result<PathBuf> {
    let git_dir = files::git_dir_of(&files::normal(worktree)).ok_or_else(|| {
        AppError::not_found(format!("{} is not a Git working tree", worktree.display()))
    })?;
    Ok(files::common_of(&git_dir))
}

/// The admin folder of the linked worktree `name`, if it exists.
pub(crate) fn admin_dir(worktree: &Path, name: &str) -> Result<Option<PathBuf>> {
    let dir = common(worktree)?.join("worktrees").join(name);
    Ok(dir.join("gitdir").is_file().then_some(dir))
}

/// The folder of the linked worktree `name` (from its `gitdir` file).
pub(crate) fn folder_of(worktree: &Path, name: &str) -> Result<Option<PathBuf>> {
    let Some(admin) = admin_dir(worktree, name)? else {
        return Ok(None);
    };
    let text = fs::read_to_string(admin.join("gitdir"))?;
    let dot = PathBuf::from(text.trim());
    Ok(dot.parent().map(Path::to_path_buf))
}

/// A free admin name for the folder `path`: its last component, then `<name>1`, `<name>2`, …
pub(crate) fn free_name(worktree: &Path, path: &Path) -> Result<String> {
    let base: String = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "worktree".into())
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    let base = base.trim_start_matches('.').to_owned();
    let base = if base.is_empty() {
        "worktree".to_owned()
    } else {
        base
    };
    let dir = common(worktree)?.join("worktrees");
    if !dir.join(&base).exists() {
        return Ok(base);
    }
    let mut n = 1;
    loop {
        let name = format!("{base}{n}");
        if !dir.join(&name).exists() {
            return Ok(name);
        }
        n += 1;
    }
}

/// The branches checked out in any working tree (full names).
pub(crate) fn checked_out(worktree: &Path) -> Result<Vec<String>> {
    let common = common(worktree)?;
    let mut out = Vec::new();
    let mut heads = vec![common.join("HEAD")];
    if let Ok(entries) = fs::read_dir(common.join("worktrees")) {
        heads.extend(entries.flatten().map(|e| e.path().join("HEAD")));
    }
    for h in heads {
        if let Ok(t) = fs::read_to_string(h)
            && let Some(r) = t.trim().strip_prefix("ref:")
        {
            out.push(r.trim().to_owned());
        }
    }
    Ok(out)
}

/// Creates the linked worktree `name` at `path` (absent or empty) with `HEAD` = `head` and its
/// files checked out.
pub(crate) fn create(worktree: &Path, name: &str, path: &Path, head: &RefValue) -> Result<()> {
    if path.exists()
        && fs::read_dir(path)
            .map(|mut d| d.next().is_some())
            .unwrap_or(true)
    {
        return Err(AppError::invalid(format!(
            "{} already exists and is not empty",
            path.display()
        )));
    }
    let common = common(worktree)?;
    let admin = common.join("worktrees").join(name);
    fs::create_dir_all(&admin)?;
    fs::create_dir_all(path)?;
    let path = files::normal(path);
    let slash = |p: &Path| p.to_string_lossy().replace('\\', "/");
    files::write_atomic(&admin.join("commondir"), b"../..\n")?;
    files::write_atomic(
        &admin.join("gitdir"),
        format!("{}\n", slash(&path.join(".git"))).as_bytes(),
    )?;
    let head_text = match head {
        RefValue::Id(id) => format!("{id}\n"),
        RefValue::Symbolic(r) => format!("ref: {r}\n"),
    };
    files::write_atomic(&admin.join("HEAD"), head_text.as_bytes())?;
    files::write_atomic(
        &path.join(".git"),
        format!("gitdir: {}\n", slash(&files::normal(&admin))).as_bytes(),
    )?;
    // The files of `HEAD` (the new index has none yet: every file counts as missing).
    let repo = crate::git::open(&path)?;
    let commit = match head {
        RefValue::Id(id) => id.clone(),
        RefValue::Symbolic(r) => repo.rev_parse(r)?,
    };
    let tree = files::tree_of(&path, &commit)?;
    let now = repo.capture_working_state(&CaptureOptions::default())?;
    let result = repo.set_state(
        &StateTarget {
            refs: None,
            files: tree.clone(),
            index: tree,
            conflicts: None,
            merge: None,
            keep: Vec::new(),
        },
        &StateExpected {
            refs: None,
            files: now.files,
        },
    );
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&admin);
        let _ = fs::remove_dir_all(&path);
        return Err(e.into());
    }
    Ok(())
}

/// Removes the linked worktree `name` (its folder `path` and its admin folder), like
/// `git worktree remove --force`; the caller checked and kept its changes.
pub(crate) fn delete(worktree: &Path, name: &str, path: &Path) -> Result<()> {
    let admin = common(worktree)?.join("worktrees").join(name);
    if path.exists() {
        fs::remove_dir_all(path)?;
    }
    if admin.exists() {
        fs::remove_dir_all(&admin)?;
    }
    let all = admin.parent().map(Path::to_path_buf);
    if let Some(all) = all
        && fs::read_dir(&all)
            .map(|mut d| d.next().is_none())
            .unwrap_or(false)
    {
        let _ = fs::remove_dir(&all);
    }
    Ok(())
}
