// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Checking out a submodule the way `git submodule update` leaves it: its repository in
//! `<super>/.git/modules/<name>` (cloned there with the credentials and the SSH key of the
//! profile), `core.worktree` pointing at its folder, a `.git` file there pointing back, and its
//! files at the recorded commit (detached), or at a branch after `git submodule add`.

use std::fs;
use std::path::Path;

use tk_git::state::{CaptureOptions, RefValue, StateExpected, StateTarget};
use tk_git_types::actions::GitAction;

use super::files::{self, Result};
use crate::AppError;

/// Clones `url` into the Git folder `git_dir` (which must not exist), without a checkout.
pub(crate) fn clone_into(
    url: &str,
    git_dir: &Path,
    creds: &dyn tk_git::CredentialSource,
) -> Result<()> {
    let parent = git_dir
        .parent()
        .ok_or_else(|| AppError::invalid("a submodule needs a parent folder"))?;
    fs::create_dir_all(parent)?;
    let holder = parent.join(format!(
        ".repotailor-clone-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    fs::create_dir(&holder)?;
    let result = crate::ssh::clone(url, &holder, creds).and_then(|made| {
        fs::rename(made.join(".git"), git_dir)?;
        // The clone's index describes files that stay behind with the holder.
        let _ = fs::remove_file(git_dir.join("index"));
        Ok(())
    });
    let _ = fs::remove_dir_all(&holder);
    result
}

/// Connects the folder `workdir` with the Git folder `git_dir` like Git does for a submodule:
/// `workdir/.git` = `gitdir: <relative>`, `core.worktree` = the way back.
pub(crate) fn link(workdir: &Path, git_dir: &Path) -> Result<()> {
    fs::create_dir_all(workdir)?;
    let dot = workdir.join(".git");
    let want = format!("gitdir: {}\n", files::relative(workdir, git_dir));
    if files::read_text(&dot)?.as_deref() != Some(want.as_str()) {
        files::write_atomic(&dot, want.as_bytes())?;
    }
    let config = git_dir.join("config");
    let back = files::relative(git_dir, workdir);
    let file = files::read_config(&config)?;
    if files::get(&file, "core", None, "worktree").as_deref() != Some(back.as_str()) {
        files::set(&config, "core", None, "worktree", &back)?;
    }
    Ok(())
}

/// Checks out `head` (a commit id, detached, or a branch) in the submodule at `workdir` whose
/// repository is `git_dir`: refs, index and files, like `git checkout`. The files of a fresh
/// checkout are written; local changes in the way are refused before anything changes.
pub(crate) fn set_head(workdir: &Path, git_dir: &Path, head: &RefValue) -> Result<()> {
    link(workdir, git_dir)?;
    let repo = crate::git::open(workdir)?;
    let refs = repo.ref_state()?;
    let commit = match head {
        RefValue::Id(id) => id.clone(),
        RefValue::Symbolic(name) => repo.rev_parse(name)?,
    };
    if !repo.has_object(&commit) {
        return Err(AppError::Git {
            message: format!(
                "{} does not have the commit {}",
                workdir.display(),
                &commit[..commit.len().min(12)]
            ),
        });
    }
    let tree = files::tree_of(workdir, &commit)?;
    let now = repo.capture_working_state(&CaptureOptions::default())?;
    let mut target = refs.clone();
    target.head = head.clone();
    repo.set_state(
        &StateTarget {
            refs: Some(target),
            files: tree.clone(),
            index: tree,
            conflicts: None,
            merge: None,
            keep: Vec::new(),
        },
        &StateExpected {
            refs: Some(refs),
            files: now.files,
        },
    )?;
    Ok(())
}

/// Fetches from the submodule's `origin` when it lacks `commit`.
pub(crate) fn fetch_for(
    workdir: &Path,
    commit: &str,
    creds: &dyn tk_git::CredentialSource,
) -> Result<()> {
    let repo = crate::git::open(workdir)?;
    if repo.has_object(commit) {
        return Ok(());
    }
    repo.apply(
        &GitAction::Fetch { remote: None },
        &tk_git::ActionOptions {
            unsaved: false,
            credentials: creds,
            identity: None,
        },
    )?;
    Ok(())
}

/// Takes the checkout away like `git submodule deinit -f`: the folder stays, empty; the
/// repository in `.git/modules` stays.
pub(crate) fn unpopulate(workdir: &Path) -> Result<()> {
    files::empty_dir(workdir)
}
