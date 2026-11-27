// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! What the translation may ask of the open repository (all read-only, each read once): refs,
//! the current branch and its upstream, aliases, the pull mode, the identity, the changed files,
//! the previous branch (`-`). Without a repository every answer is "unknown" and the forms fall
//! back to the words as written.

use std::cell::OnceCell;
use std::path::{Path, PathBuf};

use tk_git_types::GitIdentity;
use tk_git_types::files::GitWorkingFile;
use tk_git_types::graph::{GitRef, GitRefKind};

pub(crate) struct Ctx {
    worktree: Option<PathBuf>,
    refs: OnceCell<Vec<GitRef>>,
    files: OnceCell<Option<Vec<GitWorkingFile>>>,
}

impl Ctx {
    pub fn new(worktree: Option<&Path>) -> Self {
        Self {
            worktree: worktree.map(Path::to_path_buf),
            refs: OnceCell::new(),
            files: OnceCell::new(),
        }
    }

    pub fn worktree(&self) -> Option<&Path> {
        self.worktree.as_deref()
    }

    pub fn known(&self) -> bool {
        self.worktree.is_some()
    }

    fn refs(&self) -> &[GitRef] {
        self.refs.get_or_init(|| {
            self.worktree
                .as_deref()
                .and_then(|w| crate::git::read::refs(w).ok())
                .unwrap_or_default()
        })
    }

    fn find(&self, kind: GitRefKind, name: &str) -> Option<&GitRef> {
        self.refs()
            .iter()
            .find(|r| r.kind == kind && r.name == name)
    }

    /// `Some(true)`: a local branch of that name exists; `None`: no repository to ask.
    pub fn is_local(&self, name: &str) -> Option<bool> {
        self.known()
            .then(|| self.find(GitRefKind::Local, name).is_some())
    }

    pub fn is_remote_branch(&self, name: &str) -> Option<bool> {
        self.known()
            .then(|| self.find(GitRefKind::Remote, name).is_some())
    }

    pub fn is_tag(&self, name: &str) -> Option<bool> {
        self.known()
            .then(|| self.find(GitRefKind::Tag, name).is_some())
    }

    /// The commit a branch, remote branch or tag points to.
    pub fn tip(&self, name: &str) -> Option<String> {
        self.refs()
            .iter()
            .find(|r| r.name == name && r.kind != GitRefKind::Head)
            .map(|r| r.target.clone())
    }

    /// The full id of `rev`, when the repository knows it.
    pub fn resolve(&self, rev: &str) -> Option<String> {
        crate::git::read::rev_parse(self.worktree.as_deref()?, rev).ok()
    }

    /// The remote branches named `<remote>/<name>` (Git's guess for `git switch <name>`).
    pub fn remotes_with(&self, name: &str) -> Vec<String> {
        self.refs()
            .iter()
            .filter(|r| {
                r.kind == GitRefKind::Remote
                    && r.name.split_once('/').is_some_and(|(_, n)| n == name)
            })
            .map(|r| r.name.clone())
            .collect()
    }

    /// The checked-out branch (`None` also when detached or unknown).
    pub fn current(&self) -> Option<String> {
        self.refs()
            .iter()
            .find(|r| r.kind == GitRefKind::Local && r.current)
            .map(|r| r.name.clone())
    }

    /// The upstream of `branch` (`origin/main`).
    pub fn upstream_of(&self, branch: &str) -> Option<String> {
        self.find(GitRefKind::Local, branch)
            .and_then(|r| r.upstream.clone())
    }

    pub fn alias(&self, sub: &str) -> Option<String> {
        let w = self.worktree.as_deref()?;
        crate::git::open(w)
            .ok()?
            .config_value(&format!("alias.{sub}"))
    }

    /// `Some(true)`: `git pull` rebases here (`pull.rebase`, `branch.<name>.rebase`).
    pub fn pull_rebases(&self) -> Option<bool> {
        let w = self.worktree.as_deref()?;
        crate::rebase::pull_mode(w)
            .ok()
            .map(|m| m == crate::rebase::PullMode::Rebase)
    }

    pub fn identity(&self) -> Option<GitIdentity> {
        crate::git::open(self.worktree.as_deref()?)
            .ok()?
            .config_identity()
    }

    /// Changed, new, deleted and conflicted files (repository-relative, leading `/`).
    pub fn files(&self) -> Option<&[GitWorkingFile]> {
        self.files
            .get_or_init(|| {
                let w = self.worktree.as_deref()?;
                crate::git::read::working_copy(w).ok().map(|c| c.files)
            })
            .as_deref()
    }

    /// The branch checked out before the current one (`git switch -`), from the reflog.
    pub fn previous_branch(&self) -> Option<String> {
        let w = self.worktree.as_deref()?;
        let log = crate::git::read::reflog(w, "HEAD", 200).ok()?;
        log.iter().find_map(|e| {
            let rest = e.message.strip_prefix("checkout: moving from ")?;
            let (from, _) = rest.split_once(" to ")?;
            Some(from.to_owned())
        })
    }

    /// The subject of `rev`'s commit (for `--fixup`).
    pub fn subject(&self, rev: &str) -> Option<String> {
        let w = self.worktree.as_deref()?;
        let info = crate::git::read::commit_info(w, rev).ok()?;
        info.message.lines().next().map(str::to_owned)
    }

    /// Whether `path` (repository-relative, leading `/`) is a folder in the working tree.
    pub fn is_dir(&self, path: &str) -> Option<bool> {
        let w = self.worktree.as_deref()?;
        Some(w.join(path.trim_start_matches('/')).is_dir())
    }

    /// Whether `path` exists in the working tree (to tell `git checkout <file>` from a branch).
    pub fn exists(&self, path: &str) -> Option<bool> {
        let w = self.worktree.as_deref()?;
        Some(w.join(path.trim_start_matches('/')).exists())
    }

    /// Whether switching to `target` parks the uncommitted changes or brings parked ones back
    /// (wave 2, strand E, on unless turned off in Settings → Parking), where Git carries them over.
    pub fn parks(&self, target: &str) -> bool {
        use crate::parking::ParkingService as _;
        let Some(w) = self.worktree.as_deref() else {
            return false;
        };
        let Some(current) = self.current() else {
            return false;
        };
        if current == target {
            return false;
        }
        let writer = crate::sync::Writer {
            profiles: None,
            committed: None,
            signer: None,
            credentials: &tk_git::NoCredentials,
            identity: None,
            unsaved: false,
        };
        let log = crate::parking::operation_log();
        let parking = crate::parking::GitParking::new(&writer, log.as_ref());
        if !parking.settings(w).is_ok_and(|s| s.enabled) {
            return false;
        }
        let dirty = self.files().is_some_and(|f| !f.is_empty());
        dirty
            || parking
                .parked(w)
                .is_ok_and(|p| p.iter().any(|c| c.branch == target))
    }
}
