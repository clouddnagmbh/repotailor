// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The Git core as RepoTailor uses it: the [`profile`] it opens repositories with and the read
//! operations of wave 0 ([`read`]). The desktop app, the CLI and the MCP server share both
//! (product principle 6).
//!
//! Wave 0 is read-only on purpose (principle 3: every action that changes refs or files needs a
//! plan, a backup point and an undo, which come with wave 2). So this module offers no function
//! that writes, and the tests prove that `read` leaves refs, index and working tree alone.

use std::path::Path;

use tk_git::{Options, Product, Profile, Repo};
pub use tk_git_types as types;
use tk_git_types::RefNamespace;

use crate::AppError;

/// How the kit's Git core names RepoTailor: committer fallback, HTTP user agent, wording.
pub const PRODUCT: Product = Product {
    name: "RepoTailor",
    email: "repotailor@localhost",
    agent: "git/repotailor",
    scope: "repository",
    scope_folder: "repository",
};

/// RepoTailor writes `refs/repotailor/…` and `.git/repotailor/…` (backups, review refs, the action
/// journal) and reads the backups of RequestTailor (`refs/requesttailor/…`), never writes there.
pub const NAMESPACE: RefNamespace = RefNamespace::new("repotailor", &["requesttailor"]);

/// RepoTailor's profile: the whole repository (no scope files), no file merger (Git's line merge
/// for every file). No commit scanner yet: nothing is written in wave 0, and the scanner of
/// RequestTailor lives in its own crate, not in the kit.
pub fn profile() -> Profile {
    let mut profile = Profile::new(PRODUCT, NAMESPACE);
    // Wave 3, strand E: Git LFS through the kit's content filter (seam N11); in the profile so
    // the checkout of a clone smudges too.
    profile.filter = crate::lfs::content_filter();
    profile
}

/// Options for opening repositories: the user's own Git configuration, RepoTailor's [`profile`].
pub fn options() -> Options {
    Options::new(profile())
}

/// Opens the repository whose working tree contains `path`, whole (scope: the working tree root),
/// with the installed SSH connector for its SSH remotes ([`crate::ssh::connector_for`]).
pub fn open(path: &Path) -> Result<Repo, AppError> {
    let repo = open_plain(path)?;
    // Wave 3, strand B: the repository's protected branches (`.git/repotailor/config`).
    let protected = crate::lease::patterns(&repo);
    Ok(repo
        .with_ssh(crate::ssh::connector_for(path))
        // Wave 3, strand G: the merger plugins (seam N1); none until one is installed.
        .with_merger(crate::plugins::file_merger())
        .with_protected(protected))
}

/// The repository with RepoTailor's profile only: no SSH connector, merger or protected
/// branches. For readers that only need its configuration and must not call back into the
/// installed connector (the profiles read the remotes while the connector asks the profiles).
pub(crate) fn open_plain(path: &Path) -> Result<Repo, AppError> {
    Repo::open_repository(path, &options())?.ok_or_else(|| {
        AppError::not_found(format!("{} is not in a Git working tree", path.display()))
    })
}

/// The read operations behind the Git views, one per command of the desktop app. Each opens the
/// repository whose working tree contains `worktree` and answers with the kit's wire types
/// (`tk_git_types`, serialized as the kit's TypeScript types expect). Paths are
/// repository-relative with a leading `/`, except those of `status` and `diff` (the older
/// API: relative to the repository root, no leading `/`).
pub mod read {
    use std::path::Path;

    use tk_git_types::actions::{GitRemote, GitStash, GitUndoEntry};
    use tk_git_types::files::{GitBlob, GitTreeEntry, GitWorkingCopy};
    use tk_git_types::graph::{GitChangedFile, GitGraphPage, GitGraphQuery, GitRef};
    use tk_git_types::history::{GitBlame, GitHistoryPage, GitHistoryQuery, GitReflogEntry};
    use tk_git_types::plumbing::GitCommitDetails;
    use tk_git_types::{GitBranch, GitCommit, GitDiff, GitFileCommit, GitStatus};

    use super::open;
    use crate::AppError;

    type Result<T> = std::result::Result<T, AppError>;

    /// Branch, upstream, ahead/behind and changed files of the working tree against `HEAD`.
    pub fn status(worktree: &Path) -> Result<GitStatus> {
        Ok(open(worktree)?.status()?)
    }

    /// Line diff of one working-tree file against `HEAD`.
    pub fn diff(worktree: &Path, path: &str) -> Result<GitDiff> {
        Ok(open(worktree)?.diff(path)?)
    }

    /// Commits of the current branch, newest first.
    pub fn log(worktree: &Path, limit: u32) -> Result<Vec<GitCommit>> {
        Ok(open(worktree)?.log(limit)?)
    }

    pub fn branches(worktree: &Path) -> Result<Vec<GitBranch>> {
        Ok(open(worktree)?.branches()?)
    }

    /// The full commit id `rev` names.
    pub fn rev_parse(worktree: &Path, rev: &str) -> Result<String> {
        Ok(open(worktree)?.rev_parse(rev)?)
    }

    /// Text of `path` at `rev`, `None` if it does not exist there.
    pub fn show(worktree: &Path, rev: &str, path: &str) -> Result<Option<String>> {
        Ok(open(worktree)?.show(rev, path)?)
    }

    pub fn file_log(worktree: &Path, path: &str, limit: u32) -> Result<Vec<GitFileCommit>> {
        Ok(open(worktree)?.file_log(path, limit)?)
    }

    /// A page of the commit graph (all refs, topological, newest first).
    pub fn graph(worktree: &Path, query: &GitGraphQuery) -> Result<GitGraphPage> {
        Ok(open(worktree)?.commit_graph(query)?)
    }

    pub fn refs(worktree: &Path) -> Result<Vec<GitRef>> {
        Ok(open(worktree)?.refs()?)
    }

    /// Files changed from `from` to `to` (`None`: `to` against its first parent).
    pub fn changes(worktree: &Path, from: Option<&str>, to: &str) -> Result<Vec<GitChangedFile>> {
        Ok(open(worktree)?.changes(from, to)?)
    }

    /// Line diff of a file between two revisions (`to` `None`: the working tree).
    pub fn file_diff(
        worktree: &Path,
        from: Option<&str>,
        to: Option<&str>,
        path: &str,
    ) -> Result<GitDiff> {
        Ok(open(worktree)?.file_diff(from, to, path)?)
    }

    pub fn remotes(worktree: &Path) -> Result<Vec<GitRemote>> {
        Ok(open(worktree)?.remotes()?)
    }

    pub fn stashes(worktree: &Path) -> Result<Vec<GitStash>> {
        Ok(open(worktree)?.stashes()?)
    }

    /// The newest entry of the action journal (none while RepoTailor has not written one).
    pub fn last_action(worktree: &Path) -> Result<Option<GitUndoEntry>> {
        Ok(open(worktree)?.last_action()?)
    }

    pub fn working_copy(worktree: &Path) -> Result<GitWorkingCopy> {
        Ok(open(worktree)?.working_copy()?)
    }

    /// One folder of the file tree at `rev`, or (`None`) of the working tree.
    pub fn file_tree(worktree: &Path, rev: Option<&str>, dir: &str) -> Result<Vec<GitTreeEntry>> {
        Ok(open(worktree)?.file_tree(rev, dir)?)
    }

    /// A file at `rev`, or (`None`) in the working tree.
    pub fn blob(worktree: &Path, rev: Option<&str>, path: &str) -> Result<GitBlob> {
        Ok(open(worktree)?.blob(rev, path)?)
    }

    pub fn blame(worktree: &Path, rev: &str, path: &str) -> Result<GitBlame> {
        Ok(open(worktree)?.blame(rev, path)?)
    }

    pub fn search_history(worktree: &Path, query: &GitHistoryQuery) -> Result<GitHistoryPage> {
        Ok(open(worktree)?.search_history(query)?)
    }

    pub fn reflog(worktree: &Path, name: &str, limit: u32) -> Result<Vec<GitReflogEntry>> {
        Ok(open(worktree)?.reflog(name, limit)?)
    }

    pub fn commit_info(worktree: &Path, rev: &str) -> Result<GitCommitDetails> {
        Ok(open(worktree)?.commit_info(rev)?)
    }
}
