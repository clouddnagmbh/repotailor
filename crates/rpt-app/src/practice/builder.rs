// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Builds a practice repository: no `git` process, no network. Commits are the kit's write
//! functions (`Repo::commit`, `Repo::commit_to_branch`); the bare remote next to the repository
//! is filled with the kit's object copy.

use std::path::{Path, PathBuf};

use tk_git::TreeFile;
use tk_git_types::GitIdentity;

use super::lessons::{Lesson, Step};
use super::state::StartRefs;
use super::{PRACTICE_DIR, REMOTE_DIR, WORKTREE_DIR};
use crate::AppError;

/// Who the learner is in a practice repository (`.git/config` of that repository only).
pub(crate) const LEARNER_NAME: &str = "Practice Learner";
pub(crate) const LEARNER_EMAIL: &str = "learner@practice.invalid";

/// A made-up access token. Built at run time so no scanner finds it in this source.
fn fake_token() -> String {
    ["ghp", "_", &"a1B2c3D4e".repeat(4)].concat()
}

fn gx(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: e.to_string(),
    }
}

fn text(s: &str) -> String {
    s.replace("{{token}}", &fake_token())
}

fn slashes(p: &Path) -> String {
    p.display().to_string().replace('\\', "/")
}

pub(crate) struct Built {
    pub worktree: PathBuf,
    pub start: StartRefs,
}

/// The folder of a new practice repository: `<config>/practice/<lesson>-<unix>[-n]`.
fn new_folder(config_dir: &Path, lesson: &str, now: i64) -> Result<PathBuf, AppError> {
    let base = config_dir.join(PRACTICE_DIR);
    std::fs::create_dir_all(&base)?;
    for n in 1.. {
        let name = if n == 1 {
            format!("{lesson}-{now}")
        } else {
            format!("{lesson}-{now}-{n}")
        };
        let folder = base.join(name);
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    unreachable!()
}

pub(crate) fn build(config_dir: &Path, lesson: &Lesson, now: i64) -> Result<Built, AppError> {
    let folder = new_folder(config_dir, &lesson.id, now)?;
    match build_in(&folder, lesson) {
        Ok(b) => Ok(b),
        Err(e) => {
            // Nothing the user had is in here; a half-built folder is only in the way.
            let _ = std::fs::remove_dir_all(&folder);
            Err(e)
        }
    }
}

fn build_in(folder: &Path, lesson: &Lesson) -> Result<Built, AppError> {
    let work = folder.join(WORKTREE_DIR);
    let remote_dir = folder.join(REMOTE_DIR);
    std::fs::create_dir_all(&work)?;
    tk_git::init(&work, &crate::git::options())?;
    let work = tk_git::canonical(&work)?;
    std::fs::write(work.join(".git/HEAD"), "ref: refs/heads/main\n")?;
    let remote = gix::init_bare(&remote_dir).map_err(gx)?;
    std::fs::write(remote_dir.join("HEAD"), "ref: refs/heads/main\n")?;
    let remote_path = tk_git::canonical(&remote_dir)?;
    let mut config = std::fs::read_to_string(work.join(".git/config"))?;
    config.push_str(&format!(
        "[user]\n\tname = {LEARNER_NAME}\n\temail = {LEARNER_EMAIL}\n\
         [remote \"origin\"]\n\turl = {}\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n\
         [branch \"main\"]\n\tremote = origin\n\tmerge = refs/heads/main\n",
        slashes(&remote_path)
    ));
    std::fs::write(work.join(".git/config"), config)?;
    let me = GitIdentity {
        name: LEARNER_NAME.into(),
        email: LEARNER_EMAIL.into(),
    };

    for step in &lesson.setup {
        match step {
            Step::Commit {
                branch,
                from,
                message,
                files,
                remove,
            } => {
                let repo = crate::git::open(&work)?;
                if branch == "main" {
                    let mut paths = Vec::new();
                    for (path, content) in files {
                        write_file(&work, path, &text(content))?;
                        paths.push(path.clone());
                    }
                    for path in remove {
                        let _ = std::fs::remove_file(work.join(path));
                        paths.push(path.clone());
                    }
                    repo.commit(message, &paths, Some(&me))?;
                } else {
                    let mut tree: Vec<TreeFile> = files
                        .iter()
                        .map(|(p, c)| TreeFile::write(p.as_str(), text(c).into_bytes()))
                        .collect();
                    tree.extend(remove.iter().map(|p| TreeFile::remove(p.as_str())));
                    repo.commit_to_branch(
                        branch,
                        from.as_deref().unwrap_or("main"),
                        &tree,
                        message,
                        Some(&me),
                    )?;
                }
            }
            Step::Publish { branch } => {
                let local = gix::open(&work).map_err(gx)?;
                let name = format!("refs/heads/{branch}");
                let tip = super::check::peel(&local, &name)?
                    .ok_or_else(|| AppError::invalid(format!("no branch {branch} to publish")))?;
                let missing =
                    tk_git::local::missing_objects(&local, &[tip], &|id| remote.has_object(id))?;
                tk_git::local::copy_objects(&local, &remote, &missing)?;
                set_ref(&remote, &name, tip)?;
                set_ref(&local, &format!("refs/remotes/origin/{branch}"), tip)?;
            }
            Step::Write { path, content } => write_file(&work, path, &text(content))?,
        }
    }

    let local = gix::open(&work).map_err(gx)?;
    let mut start = StartRefs::default();
    for r in local
        .references()
        .map_err(gx)?
        .local_branches()
        .map_err(gx)?
    {
        let mut r = r.map_err(gx)?;
        let name = r.name().as_bstr().to_string();
        start
            .heads
            .insert(name, r.peel_to_id().map_err(gx)?.to_string());
    }
    for r in remote
        .references()
        .map_err(gx)?
        .local_branches()
        .map_err(gx)?
    {
        let mut r = r.map_err(gx)?;
        let name = r.name().as_bstr().to_string();
        start
            .remote
            .insert(name, r.peel_to_id().map_err(gx)?.to_string());
    }
    Ok(Built {
        worktree: work,
        start,
    })
}

fn write_file(work: &Path, rel: &str, content: &str) -> Result<(), AppError> {
    let path = work.join(rel);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, content)?;
    Ok(())
}

pub(crate) fn set_ref(
    repo: &gix::Repository,
    name: &str,
    id: gix::ObjectId,
) -> Result<(), AppError> {
    repo.reference(
        name,
        id,
        gix::refs::transaction::PreviousValue::Any,
        "RepoTailor: practice ground",
    )
    .map_err(gx)?;
    Ok(())
}
