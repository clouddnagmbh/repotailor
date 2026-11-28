// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Commit and sync (wave 1, strand F): every write of the Git views, on the kit's actions.
//!
//! What changes refs or working files runs through `GitApi.plan`/`apply` (undo contract of
//! wave 1): commit, amend, switch, create branch, pull and merge write a backup ref and a journal
//! entry, and `undo` takes them back. The thin forms of `GitApi` (`commit`, `checkout`,
//! `createBranch`, `push`, `pull`) are the same actions. Push and publish are undoable too
//! (`Repo::with_push_undo`, decided 27.11.2026): undo sets the branch on the remote back with a
//! lease, only while it still points at what was pushed, else it is refused and a revert commit
//! is the way out. Undoing a push to a protected branch (`main`, `release/*`) is refused unless
//! the repository allows it (`git config repotailor.undoProtectedPush true`).
//!
//! Every commit goes through [`SecretScanner`] (seam N2, `tk-scan`) first. The identity is
//! `profiles::commit_identity`: the profile's ([`ProfileLookup`], strand E) when one applies,
//! else the Git configuration's, else the one the user typed into the commit form
//! (`git-identity.json` in the config folder); with none, a commit is refused, never guessed. Signing comes from a [`SignerSource`]
//! (strand D). Credentials, review tokens: only the [`SecretStore`] (the OS keychain in the app).
//! The Git configuration is never written by this module (publish writes the upstream of the
//! new branch into `.git/config`, as `git push -u` does; its undo takes it back).
//!
//! Wave 2 (strand B): every write here runs as one operation in the operation log
//! (`crate::undo::record`: snapshot before, the kit step with its journal entry, the log entry);
//! a refused plan starts none. Resolving a conflict is journaled by the kit too
//! (`Repo::record`), and the kit's undo is journaled itself (`Repo::undo_recorded`), so every
//! undo can be undone (the redo).

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use tk_git::sign::Signing;
use tk_git::{ActionOptions, CredentialSource, Credentials, Repo};
use tk_git_types::actions::{GitAction, GitActionResult, GitBlockReason, GitPlan, GitUndoEntry};
use tk_git_types::index::GitStagedCommit;
use tk_git_types::{
    CommitScanner, GitCommit, GitConflict, GitError, GitIdentity, GitPullResult, GitResolution,
};
use tk_review::ReviewError;
pub use tk_review::{
    CiStatus, NewPullRequest, NewReviewComment, PullRequest, ReviewComment, ReviewRepo,
    ReviewSession,
};
pub use tk_scan::Finding;
pub use tk_secrets::{SecretError, SecretSlot, SecretStore};

use crate::AppError;
use crate::profiles::{Profile, ProfileLookup, ProfileReason, ResolvedProfile, commit_identity};

type Result<T> = std::result::Result<T, AppError>;

// ---- the secret scan (seam N2) -----------------------------------------------------------

/// A line with this marker is not scanned.
pub const SCAN_ALLOW: &str = "repotailor-scan:allow";
/// The line after one with this marker is not scanned.
pub const SCAN_ALLOW_NEXT_LINE: &str = "repotailor-scan:allow-next-line";

/// The secret finder every RepoTailor commit goes through: `tk-scan` with RepoTailor's markers.
pub fn scanner() -> tk_scan::Scanner<'static> {
    tk_scan::Scanner::new(SCAN_ALLOW, SCAN_ALLOW_NEXT_LINE)
}

/// The findings in `files` (path, bytes as committed); files the scanner skips (binary, over
/// 4 MiB) have none. Findings carry no secret (the snippet masks it).
pub fn findings(files: &[(&str, &[u8])]) -> Vec<tk_scan::Finding> {
    let texts: Vec<(&str, &str)> = files
        .iter()
        .filter_map(|(p, b)| Some((*p, tk_scan::text_of(b)?)))
        .collect();
    scanner().scan(&texts)
}

/// The commit scanner of RepoTailor (`CommitScanner`, seam N2): refuses a commit with a credential
/// in one of its files, naming the place (`path:line kind`), never the secret.
#[derive(Debug, Clone, Copy, Default)]
pub struct SecretScanner;

impl CommitScanner for SecretScanner {
    fn refusal(&self, files: &[(&str, &[u8])]) -> Option<String> {
        let found = findings(files);
        (!found.is_empty()).then(|| tk_scan::refusal(&found))
    }
}

/// What `GitApi.scan` answers: the findings in the working-tree files `paths` (as `status`
/// names them, no leading `/`; a leading `/` is accepted).
pub fn scan(worktree: &Path, paths: &[String]) -> Result<Vec<tk_scan::Finding>> {
    let root = crate::git::open(worktree)?.workdir().to_path_buf();
    let mut files = Vec::new();
    for p in paths {
        let rel = p.trim_start_matches('/');
        if rel.split('/').any(|part| part == ".." || part.is_empty()) {
            return Err(AppError::invalid(format!("invalid path {p}")));
        }
        match std::fs::read(root.join(rel)) {
            Ok(bytes) => files.push((rel.to_owned(), bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    let view: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect();
    Ok(findings(&view))
}

// ---- what a write needs ----------------------------------------------------------------------

/// Where signing comes from (strand D implements it in `rpt-sign`; tests use a fake): the kit's
/// `Signing` for this working tree and the profile that applies to it.
pub trait SignerSource: Send + Sync {
    fn signing(&self, worktree: &Path, profile: Option<&Profile>) -> Result<Signing>;
}

/// Credentials for HTTPS remotes, kept in the secret store (the OS keychain in the app), one
/// slot per host and field. Never in a file, never in a log.
pub struct StoredCredentials<'a> {
    pub store: &'a dyn SecretStore,
}

/// [`SecretSlot::space`] of HTTPS credentials.
pub const CREDENTIAL_SPACE: &str = "repotailor:git-credentials";

pub fn credential_slot(host: &str, field: &str) -> SecretSlot {
    SecretSlot {
        space: CREDENTIAL_SPACE.to_owned(),
        group: host.to_owned(),
        name: field.to_owned(),
    }
}

fn secret_error(e: tk_secrets::SecretError) -> AppError {
    AppError::Io {
        message: e.to_string(),
    }
}

impl CredentialSource for StoredCredentials<'_> {
    fn get(&self, host: &str) -> std::result::Result<Option<Credentials>, GitError> {
        let get = |field| {
            self.store
                .get(&credential_slot(host, field))
                .map_err(|e| GitError::Io(e.to_string()))
        };
        match (get("username")?, get("password")?) {
            (Some(username), Some(password)) if !password.is_empty() => {
                Ok(Some(Credentials { username, password }))
            }
            _ => Ok(None),
        }
    }
}

pub fn has_credentials(store: &dyn SecretStore, host: &str) -> Result<bool> {
    Ok(StoredCredentials { store }
        .get(host)
        .map_err(AppError::from)?
        .is_some())
}

pub fn set_credentials(
    store: &dyn SecretStore,
    host: &str,
    username: &str,
    password: &str,
) -> Result<()> {
    store
        .set(&credential_slot(host, "username"), username)
        .and_then(|()| store.set(&credential_slot(host, "password"), password))
        .map_err(secret_error)
}

pub fn delete_credentials(store: &dyn SecretStore, host: &str) -> Result<()> {
    store
        .delete(&credential_slot(host, "username"))
        .and_then(|()| store.delete(&credential_slot(host, "password")))
        .map_err(secret_error)
}

/// The OS keychain, under RepoTailor's service name: where the app keeps credentials and tokens.
pub fn keychain() -> tk_secrets::keychain::KeychainStore {
    tk_secrets::keychain::KeychainStore::new(crate::git::PRODUCT.name)
}

/// What every write of this module gets from the shell.
pub struct Writer<'a> {
    /// Which profile applies (strand E, `Profiles` in the app); `None`: none, the Git
    /// configuration decides.
    pub profiles: Option<&'a dyn ProfileLookup>,
    /// Called with the working tree after every commit made here (`commit`, `amend`): the app
    /// passes `Profiles::finish_commit`, which ends a "this once" profile choice.
    pub committed: Option<&'a (dyn Fn(&Path) + Sync)>,
    /// How commits are signed (strand D); `None`: unsigned.
    pub signer: Option<&'a dyn SignerSource>,
    pub credentials: &'a dyn CredentialSource,
    /// The identity the user gave the app when neither a profile nor the Git configuration had
    /// one (`setIdentity`, asked by the commit form). Without any, commits are refused: RepoTailor
    /// never guesses who commits.
    pub identity: Option<GitIdentity>,
    /// The app has unsaved edits (RepoTailor has none of its own: `false`).
    pub unsaved: bool,
}

/// Actions that write a commit (or an annotated tag) and so need an identity.
fn needs_identity(action: &GitAction) -> bool {
    matches!(
        action,
        GitAction::Commit { .. }
            | GitAction::Amend { .. }
            | GitAction::Merge { .. }
            | GitAction::Pull
            | GitAction::Revert { .. }
            | GitAction::CherryPick { .. }
            | GitAction::Rewrite { .. }
            | GitAction::Stash { .. }
            | GitAction::CreateTag { .. }
    )
}

impl Writer<'_> {
    /// The profile that applies to `worktree` and the identity a commit there carries: the
    /// profile's, else the Git configuration's, else the one the user gave the app, else none.
    fn who(&self, repo: &Repo, worktree: &Path) -> Result<(Option<Profile>, Option<GitIdentity>)> {
        let resolved = match self.profiles {
            Some(p) => p.resolve(worktree)?,
            None => ResolvedProfile {
                profile: None,
                reason: ProfileReason::None,
            },
        };
        let identity = commit_identity(&resolved, repo.config_identity())
            .identity
            .or_else(|| self.identity.clone());
        Ok((resolved.profile, identity))
    }

    /// The repository of `worktree`, set up for writing: scanner, push undo, the identity (see
    /// [`Writer::who`]) and signing.
    pub fn open(&self, worktree: &Path) -> Result<Repo> {
        Ok(self.open_as(worktree)?.0)
    }

    fn open_as(&self, worktree: &Path) -> Result<(Repo, Option<GitIdentity>)> {
        let repo = crate::git::open(worktree)?;
        let (profile, identity) = self.who(&repo, worktree)?;
        let mut repo = repo
            .with_scanner(Some(Arc::new(SecretScanner)))
            .with_push_undo(true)
            .with_author(identity.clone());
        if let Some(s) = self.signer {
            repo = repo.with_signing(s.signing(worktree, profile.as_ref())?);
        }
        Ok((repo, identity))
    }

    /// The identity a commit in `worktree` would carry (`GitApi.identity`); `None`: the form
    /// asks for one.
    pub fn identity(&self, worktree: &Path) -> Result<Option<GitIdentity>> {
        let repo = crate::git::open(worktree)?;
        Ok(self.who(&repo, worktree)?.1)
    }

    fn options(&self) -> ActionOptions<'_> {
        ActionOptions {
            unsaved: self.unsaved,
            credentials: self.credentials,
            identity: self.identity.as_ref(),
        }
    }

    /// What `action` would do (reads only).
    pub fn plan(&self, worktree: &Path, action: &GitAction) -> Result<GitPlan> {
        let repo = self.open(worktree)?;
        let mut plan = repo.plan(action, self.unsaved)?;
        // Wave 2, strand E: a switch with local changes parks them instead of being blocked.
        crate::parking::adjust_plan(&repo, action, &mut plan)?;
        // Wave 4: the team rules of `.repotailor.yml` (strand D), then the equivalent Git command
        // (strand A, `GitPlan.command`).
        crate::team::adjust_plan(worktree, action, &mut plan)?;
        crate::gitcmd::annotate(action, &mut plan);
        if matches!(action, GitAction::Push | GitAction::Publish { .. })
            && let Some(branch) = pushed_branch(&repo, action)
            && is_protected(&repo, &branch)
            && !protected_undo_allowed(&repo)
        {
            plan.warnings.push(format!(
                "{branch} is protected: undoing this push needs `git config repotailor.undoProtectedPush true` first; a revert commit always works."
            ));
        }
        Ok(plan)
    }

    /// Runs `action` (plans again first and refuses what is blocked) as one operation in the
    /// operation log (wave 2, strand B: snapshot before, the kit step, the log entry; its undo
    /// is `undo::Writer::undo_operation`).
    pub fn apply(&self, worktree: &Path, action: &GitAction) -> Result<GitActionResult> {
        // Wave 2, strand E: a switch with parking (it calls `apply_unhooked` itself).
        if let Some(done) = crate::parking::intercept(self, worktree, action)? {
            return Ok(done);
        }
        // Wave 3, strand F: the hooks `git` runs first (a failing one leaves no operation, and
        // `commit-msg` may change the message); the seam inside `apply_unhooked` then stands by.
        let changed = crate::hooks::before_action(worktree, action)?;
        let action = changed.as_ref().unwrap_or(action);
        crate::hooks::prepared(|| {
            self.logged(worktree, action, || self.apply_unhooked(worktree, action))
        })
    }

    /// Runs `run` (the kit action `action`) as one operation: refused before the operation
    /// starts when the plan is blocked (nothing changes, nothing is logged).
    fn logged(
        &self,
        worktree: &Path,
        action: &GitAction,
        run: impl FnOnce() -> Result<GitActionResult>,
    ) -> Result<GitActionResult> {
        if crate::undo::operation_log().is_none() {
            return run();
        }
        let plan = self.plan(worktree, action)?;
        if let Some(b) = &plan.blocked {
            return Err(plain(GitError::Failed(b.message.clone())));
        }
        let tag = action_tag(action);
        let summary = plan.steps.first().cloned().unwrap_or_else(|| tag.clone());
        let (done, _) = crate::undo::record(
            worktree,
            &tag,
            &summary,
            None,
            |rec| {
                let done = run()?;
                rec.step(done.undo.as_ref())?;
                Ok(done)
            },
            |done| done.message.clone(),
        )?;
        Ok(done)
    }

    /// Runs `change` (no `GitAction`: resolving a conflict) as one operation, journaled by the
    /// kit ([`Repo::record`]) so its undo takes it back exactly.
    fn recorded(
        &self,
        worktree: &Path,
        tag: &str,
        summary: &str,
        change: impl FnOnce(&Repo) -> std::result::Result<(), GitError>,
    ) -> Result<()> {
        let repo = self.open(worktree)?;
        if crate::undo::operation_log().is_none() {
            return Ok(change(&repo)?);
        }
        crate::undo::record(
            worktree,
            tag,
            summary,
            None,
            |rec| {
                let (_, entry) = repo.record(tag, summary, true, change)?;
                rec.step(entry.as_ref())
            },
            |_| summary.to_owned(),
        )?;
        Ok(())
    }

    /// [`Writer::apply`] without the seams of wave 2 (for the strands that implement them).
    pub fn apply_unhooked(&self, worktree: &Path, action: &GitAction) -> Result<GitActionResult> {
        let (repo, identity) = self.open_as(worktree)?;
        if identity.is_none() && needs_identity(action) {
            return Err(AppError::invalid(
                "Set your name and email first: no profile applies here and the Git configuration has none.",
            ));
        }
        let action = &*self.before_kit(&repo, worktree, action)?;
        let left = crate::back::is_switch(action)
            .then(|| crate::back::before_switch(worktree))
            .flatten();
        let done = repo.apply(action, &self.options()).map_err(plain)?;
        if let Some(left) = &left {
            crate::back::after_switch(worktree, left);
        }
        // Wave 3, strand C: a renamed or deleted branch keeps the stack metadata consistent.
        crate::stacks::after_action(worktree, action);
        crate::hooks::after_action(worktree, action, &done);
        if matches!(action, GitAction::Commit { .. } | GitAction::Amend { .. })
            && let Some(f) = self.committed
        {
            f(worktree);
        }
        Ok(done)
    }

    /// The seams before every kit step (waves 2 and 3): no secret leaves with a push, however it
    /// is asked for (`rescue::check_push`, strand F of wave 2); a push uploads its LFS objects
    /// first (`lfs::before_push`, wave 3 E); then the hooks `git` runs before the action
    /// (`hooks::before_action`, wave 3 F), which may hand back the action to run instead.
    fn before_kit<'x>(
        &self,
        repo: &Repo,
        worktree: &Path,
        action: &'x GitAction,
    ) -> Result<Cow<'x, GitAction>> {
        // Wave 4, strand D: a `block` rule of `.repotailor.yml` refuses before anything changes.
        crate::team::before_action(worktree, action)?;
        if matches!(action, GitAction::Push | GitAction::Publish { .. }) {
            crate::rescue::check_push(repo, worktree, action)?;
            crate::lfs::before_push(worktree, action)?;
        }
        Ok(match crate::hooks::before_action(worktree, action)? {
            Some(other) => Cow::Owned(other),
            None => Cow::Borrowed(action),
        })
    }

    /// `GitApi.undo` of the journal entry `id` (the command `git_undo`), as an operation: the
    /// undo of the operation that holds the entry (wave 2, `undo::Writer::undo_operation`);
    /// for an entry no operation holds, the kit's undo of it in an operation of its own. Without
    /// an operation log it is [`Writer::undo`].
    pub fn undo_entry(&self, worktree: &Path, id: &str) -> Result<GitActionResult> {
        if crate::undo::operation_log().is_none() {
            return self.undo(worktree, id);
        }
        if let Some(op) = crate::undo::operation_of(worktree, id)? {
            return self
                .undo_operation(worktree, &op.id)
                .map(crate::undo::as_action_result);
        }
        let what = self.open(worktree)?.action(id)?.map(|e| e.summary);
        let summary = format!("Undid: {}", what.unwrap_or_else(|| id.to_owned()));
        let (done, _) = crate::undo::record(
            worktree,
            "undo",
            &summary,
            None,
            |rec| {
                let done = self.undo(worktree, id)?;
                rec.step(done.undo.as_ref())?;
                Ok(done)
            },
            |done| done.message.clone(),
        )?;
        Ok(done)
    }

    /// Takes back the journal entry `id` in the kit, journaled itself (its undo is the redo),
    /// within whatever operation runs (no log entry of its own); a push only while the remote
    /// still is what was pushed, and on a protected branch only where the repository allows it.
    pub fn undo(&self, worktree: &Path, id: &str) -> Result<GitActionResult> {
        let repo = self.open(worktree)?;
        if let Some(message) = protected_push_refusal(&repo, id)? {
            return Err(AppError::Git { message });
        }
        Ok(repo.undo_recorded(id, self.unsaved, self.credentials)?)
    }

    /// `GitApi.commit`: the action `commit` of exactly `paths` (relative to the repository root,
    /// with or without a leading `/`), answered with the new commit.
    pub fn commit(&self, worktree: &Path, message: &str, paths: &[String]) -> Result<GitCommit> {
        self.commit_action(
            worktree,
            GitAction::Commit {
                message: message.to_owned(),
                paths: paths.to_vec(),
                staged: false,
            },
        )
    }

    /// `GitApi.commitStaged`: the action `commit` of what the index holds.
    pub fn commit_staged(&self, worktree: &Path, commit: &GitStagedCommit) -> Result<GitCommit> {
        self.commit_action(
            worktree,
            GitAction::Commit {
                message: commit.message.clone(),
                paths: Vec::new(),
                staged: true,
            },
        )
    }

    fn commit_action(&self, worktree: &Path, action: GitAction) -> Result<GitCommit> {
        self.apply(worktree, &action)?;
        crate::git::read::log(worktree, 1)?
            .into_iter()
            .next()
            .ok_or_else(|| AppError::Git {
                message: "the commit was not written".into(),
            })
    }

    /// `GitApi.checkout`: the action `switch`.
    pub fn checkout(&self, worktree: &Path, branch: &str) -> Result<()> {
        self.apply(
            worktree,
            &GitAction::Switch {
                target: branch.to_owned(),
            },
        )
        .map(|_| ())
    }

    /// `GitApi.createBranch`: the action `create-branch` at `HEAD`.
    pub fn create_branch(&self, worktree: &Path, name: &str, checkout: bool) -> Result<()> {
        self.apply(
            worktree,
            &GitAction::CreateBranch {
                name: name.to_owned(),
                start: "HEAD".into(),
                switch: checkout,
            },
        )
        .map(|_| ())
    }

    /// `GitApi.push`: the action `push`, fast-forward only; a branch without upstream is
    /// published to `origin` first (`publish`). Never force.
    pub fn push(&self, worktree: &Path) -> Result<GitActionResult> {
        let repo = self.open(worktree)?;
        let plan = repo.plan(&GitAction::Push, self.unsaved)?;
        let action = match &plan.blocked {
            Some(b) if b.reason == GitBlockReason::NoUpstream => {
                let branch =
                    crate::git::read::status(worktree)?
                        .branch
                        .ok_or_else(|| AppError::Git {
                            message: b.message.clone(),
                        })?;
                GitAction::Publish {
                    branch,
                    remote: "origin".into(),
                }
            }
            _ => GitAction::Push,
        };
        // Waves 2 and 3: secret scan, LFS upload, hooks (`Writer::before_kit`).
        let action = self.before_kit(&repo, worktree, &action)?.into_owned();
        self.logged(worktree, &action, || {
            let done = repo.apply(&action, &self.options()).map_err(plain)?;
            crate::hooks::after_action(worktree, &action, &done);
            Ok(done)
        })
    }

    /// `GitApi.pull`: the action `pull` (fetch, then fast-forward or a merge commit; conflicts
    /// stop the merge for the conflict views).
    pub fn pull(&self, worktree: &Path) -> Result<GitPullResult> {
        // Wave 3, strand A: `pull.rebase` / `branch.<name>.rebase` pull with a rebase.
        if crate::rebase::pull_mode(worktree)? == crate::rebase::PullMode::Rebase {
            return crate::rebase::pull(self, worktree);
        }
        let r = self.apply(worktree, &GitAction::Pull)?;
        Ok(r.outcome.unwrap_or(GitPullResult::UpToDate))
    }

    pub fn conflict(&self, worktree: &Path, path: &str) -> Result<GitConflict> {
        Ok(self.open(worktree)?.conflict(path)?)
    }

    /// Picks a side for a conflicted file; the commit that follows concludes the merge (and is
    /// undoable), `abort` takes the whole merge back.
    pub fn resolve(&self, worktree: &Path, path: &str, resolution: GitResolution) -> Result<()> {
        let side = match resolution {
            GitResolution::Ours => "your side",
            GitResolution::Theirs => "their side",
        };
        let shown = path.trim_start_matches('/');
        self.recorded(
            worktree,
            "resolve",
            &format!("Resolved {shown} with {side}."),
            |r| r.resolve(path, resolution),
        )
    }

    pub fn resolve_text(&self, worktree: &Path, path: &str, text: &str) -> Result<()> {
        let shown = path.trim_start_matches('/');
        self.recorded(worktree, "resolve", &format!("Resolved {shown}."), |r| {
            r.resolve_text(path, text)
        })
    }
}

/// The kit's tag of `action` (`commit`, `switch`, …), the operation's `action`.
pub fn action_tag(action: &GitAction) -> String {
    serde_json::to_value(action)
        .ok()
        .and_then(|v| v.get("action")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| "action".into())
}

/// A refused push in plain words: the server has commits this branch lacks.
fn plain(e: GitError) -> AppError {
    match &e {
        GitError::Failed(m) if m.contains("pull first") => AppError::Git {
            message: "The server has commits you do not have yet. Pull first, then push again."
                .into(),
        },
        _ => e.into(),
    }
}

/// Whether `branch` (short name) is protected in `repo` (wave 3, strand B: the repository's
/// `[protected]` patterns of `.git/repotailor/config`, by default `main`, `master` and
/// `release/*`; `crate::lease::ProtectedBranches`). `repo` comes from `git::open`, which hands
/// the kit the patterns.
pub fn is_protected(repo: &Repo, branch: &str) -> bool {
    repo.protected_pattern(branch).is_some()
}

/// Why the undo of the journal entry `id` is refused on a protected branch (a push or publish
/// there, unless the repository allows it); `None` when it is not.
pub(crate) fn protected_push_refusal(repo: &Repo, id: &str) -> Result<Option<String>> {
    let Some((_, remote_ref)) = repo.pushed_ref(id)? else {
        return Ok(None);
    };
    let branch = remote_ref
        .strip_prefix("refs/heads/")
        .unwrap_or(&remote_ref);
    Ok((is_protected(repo, branch) && !protected_undo_allowed(repo)).then(|| {
        format!(
            "{branch} is a protected branch, so RepoTailor does not take a push back there. Make a commit that reverts it, or allow it with `git config repotailor.undoProtectedPush true`."
        )
    }))
}

fn protected_undo_allowed(repo: &Repo) -> bool {
    repo.config_value("repotailor.undoProtectedPush")
        .is_some_and(|v| matches!(v.trim(), "true" | "yes" | "on" | "1"))
}

/// The branch a push or publish would set on the remote.
fn pushed_branch(repo: &Repo, action: &GitAction) -> Option<String> {
    match action {
        GitAction::Publish { branch, .. } => Some(branch.clone()),
        _ => {
            let status = repo.status().ok()?;
            let up = status.upstream?;
            up.split_once('/').map(|(_, b)| b.to_owned())
        }
    }
}

// ---- identity and configuration -----------------------------------------------------------------

/// The app's own identity (`git-identity.json` in `config_dir`), the last fallback of a commit.
pub fn app_identity(config_dir: Option<&Path>) -> Option<GitIdentity> {
    tk_git::identity::load(config_dir).ok().flatten()
}

/// `GitApi.setIdentity`: the app's own identity (never the Git configuration); the previous file
/// is kept as `git-identity.json.bak`.
pub fn set_identity(config_dir: &Path, identity: &GitIdentity) -> Result<()> {
    let file = config_dir.join(tk_git::identity::FILE);
    if file.exists() {
        std::fs::copy(&file, backup_path(&file))?;
    }
    Ok(tk_git::identity::save(Some(config_dir), identity)?)
}

fn backup_path(file: &Path) -> PathBuf {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    file.with_file_name(name)
}

/// A key `config` answers that Git does not have: the text of the file `commit.template` names
/// (`~/` and paths relative to the repository root resolved), for the commit form.
pub const COMMIT_TEMPLATE_TEXT: &str = "repotailor.commit.templatetext";

/// `GitApi.config`: the effective value of `key` (repository, then global and system
/// configuration), and [`COMMIT_TEMPLATE_TEXT`].
pub fn config(worktree: &Path, key: &str, home: Option<&Path>) -> Result<Option<String>> {
    let repo = crate::git::open(worktree)?;
    if key != COMMIT_TEMPLATE_TEXT {
        return Ok(repo.config_value(key));
    }
    // Wave 4, strand D: the template of `.repotailor.yml` wins over `commit.template`.
    if let Some(text) = crate::team::commit_template(worktree)? {
        return Ok(Some(text));
    }
    let Some(path) = repo.config_value("commit.template") else {
        return Ok(None);
    };
    let path = path.trim();
    let file = match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ if Path::new(path).is_absolute() => PathBuf::from(path),
        _ => repo.workdir().join(path),
    };
    match std::fs::read_to_string(&file) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// The newest journal entry (for tests and the CLI; the app reads it with `git_last_action`).
pub fn last_action(worktree: &Path) -> Result<Option<GitUndoEntry>> {
    crate::git::read::last_action(worktree)
}

// ---- pull requests (GitHub) ------------------------------------------------------------------------

fn review_error(e: ReviewError, host: &str) -> AppError {
    match e {
        ReviewError::NoToken(h) => AppError::GitAuth { message: h },
        ReviewError::Auth(_) => AppError::GitAuth {
            message: host.to_owned(),
        },
        ReviewError::NotFound(m) => AppError::not_found(m),
        other => AppError::Git {
            message: other.to_string(),
        },
    }
}

/// The Git host and project of `origin`; `None` for a remote that is on no host the app knows.
pub fn review_repo(worktree: &Path) -> Result<Option<ReviewRepo>> {
    let remotes = crate::git::read::remotes(worktree)?;
    Ok(remotes
        .iter()
        .find(|r| r.name == "origin")
        .and_then(|r| crate::hosts::detect(&r.url)))
}

pub fn has_token(store: &dyn SecretStore, host: &str) -> Result<bool> {
    Ok(store
        .get(&tk_review::token_slot(host))
        .map_err(secret_error)?
        .is_some_and(|t| !t.trim().is_empty()))
}

/// Keeps the token in the store; an empty one deletes it.
pub fn set_token(store: &dyn SecretStore, host: &str, token: &str) -> Result<()> {
    let token = token.trim();
    let slot = tk_review::token_slot(host);
    if token.is_empty() {
        store.delete(&slot)
    } else {
        store.set(&slot, token)
    }
    .map_err(secret_error)
}

pub fn delete_token(store: &dyn SecretStore, host: &str) -> Result<()> {
    store
        .delete(&tk_review::token_slot(host))
        .map_err(secret_error)
}

/// [`create_pull_request`] for the repository of `worktree`: an empty description is filled
/// with the pull request template of `.repotailor.yml` (wave 4, strand D).
pub fn create_pull_request_in(
    worktree: &Path,
    repo: &ReviewRepo,
    store: &dyn SecretStore,
    pull: &NewPullRequest,
) -> Result<PullRequest> {
    if pull.body.trim().is_empty()
        && let Some(template) = crate::team::pull_request_template(worktree)?
    {
        let filled = NewPullRequest {
            body: template,
            ..pull.clone()
        };
        return create_pull_request(repo, store, &filled);
    }
    create_pull_request(repo, store, pull)
}

/// Opens a pull request on `repo` (GitHub; `tk-review` does GitLab as well) with the token from
/// the store, from a branch that is on the remote already. Runs its own small runtime: call it on
/// a blocking thread.
pub fn create_pull_request(
    repo: &ReviewRepo,
    store: &dyn SecretStore,
    pull: &NewPullRequest,
) -> Result<PullRequest> {
    let token = store
        .get(&tk_review::token_slot(&repo.host))
        .map_err(secret_error)?
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| AppError::GitAuth {
            message: repo.host.clone(),
        })?;
    if pull.title.trim().is_empty() || pull.head.trim().is_empty() || pull.base.trim().is_empty() {
        return Err(AppError::invalid(
            "a pull request needs a title, a branch and a target branch",
        ));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let transport =
            tk_net::transport::native::NativeTransport::new().map_err(|e| AppError::Git {
                message: format!("the Git host could not be reached: {e}"),
            })?;
        // Wave 3, strand H: the hosts of `rpt-hosts` next to the kit's.
        let provider = crate::hosts::provider(&transport, repo, &token);
        provider
            .create(pull)
            .await
            .map_err(|e| review_error(e, &repo.host))
    })
}

// ---- reviewing pull requests (wave 7 follow-up) ------------------------------------------------------

/// The longest text of a comment sent to a Git host.
const MAX_COMMENT_BYTES: usize = 64 * 1024;

/// What a call to a Git host's review API needs: the user's token, the kit's transport and a
/// small runtime for the provider's futures.
struct ReviewSessionParts {
    token: String,
    transport: tk_net::transport::native::NativeTransport,
    runtime: tokio::runtime::Runtime,
}

fn review_parts(repo: &ReviewRepo, store: &dyn SecretStore) -> Result<ReviewSessionParts> {
    let token = store
        .get(&tk_review::token_slot(&repo.host))
        .map_err(secret_error)?
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| AppError::GitAuth {
            message: repo.host.clone(),
        })?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let transport =
        tk_net::transport::native::NativeTransport::new().map_err(|e| AppError::Git {
            message: format!("the Git host could not be reached: {e}"),
        })?;
    Ok(ReviewSessionParts {
        token,
        transport,
        runtime,
    })
}

/// The open pull requests of `repo`, most recently updated first (read-only). Like the other
/// review calls it runs its own small runtime: call it on a blocking thread.
pub fn review_list(repo: &ReviewRepo, store: &dyn SecretStore) -> Result<Vec<PullRequest>> {
    let parts = review_parts(repo, store)?;
    let provider = crate::hosts::provider(&parts.transport, repo, &parts.token);
    parts
        .runtime
        .block_on(provider.list())
        .map_err(|e| review_error(e, &repo.host))
}

/// Opens pull request `number` for review: asks the host for it, then fetches its head (and the
/// tip of its target branch) into RepoTailor's own review refs, `refs/repotailor/review/<host kind>/<n>`
/// and its base ref, like `tk_git::review::Repo::fetch_review`. No checkout, no branch, no
/// working file changes; both refs are ours and are overwritten by the next open. Read-only for
/// the user's repository.
pub fn review_open(
    worktree: &Path,
    repo: &ReviewRepo,
    store: &dyn SecretStore,
    number: u64,
) -> Result<ReviewSession> {
    let parts = review_parts(repo, store)?;
    let provider = crate::hosts::provider(&parts.transport, repo, &parts.token);
    // The same provider answers `head_ref`: hosts without a ref per pull request name the source
    // branch of the pull request read last.
    let (pull, remote_head) = parts
        .runtime
        .block_on(async {
            let pull = provider.get(number).await?;
            let remote_head = provider.head_ref(number);
            Ok((pull, remote_head))
        })
        .map_err(|e| review_error(e, &repo.host))?;
    let creds = tk_git::review::TokenCredentials {
        host: &repo.host,
        kind: repo.kind,
        token: &parts.token,
    };
    let git = crate::git::open(worktree)?;
    let fetched = git.fetch_review(repo.kind, number, &remote_head, &pull.target, &creds)?;
    Ok(ReviewSession {
        pull,
        head_ref: fetched.head_ref,
        merge_base: fetched.merge_base,
    })
}

/// The comments of pull request `number` (read-only).
pub fn review_comments(
    repo: &ReviewRepo,
    store: &dyn SecretStore,
    number: u64,
) -> Result<Vec<ReviewComment>> {
    let parts = review_parts(repo, store)?;
    let provider = crate::hosts::provider(&parts.transport, repo, &parts.token);
    parts
        .runtime
        .block_on(provider.comments(number))
        .map_err(|e| review_error(e, &repo.host))
}

/// The CI status of the head of pull request `number` (read-only).
pub fn review_ci(repo: &ReviewRepo, store: &dyn SecretStore, number: u64) -> Result<CiStatus> {
    let parts = review_parts(repo, store)?;
    let provider = crate::hosts::provider(&parts.transport, repo, &parts.token);
    parts
        .runtime
        .block_on(async {
            let pull = provider.get(number).await?;
            provider.ci(&pull).await
        })
        .map_err(|e| review_error(e, &repo.host))
}

/// Posts one line comment on pull request `number`, at its head. **Outward-facing**: it is
/// visible to others on the Git host and cannot be taken back from here (undo class `Remote`),
/// so only the user's own action in the review view may call it, never a background job or an
/// add-on on its own. A leading `/` of the path (our repository-relative form) is dropped, the
/// host's paths have none. The text must not be empty and at most 64 KiB.
pub fn review_comment(
    repo: &ReviewRepo,
    store: &dyn SecretStore,
    number: u64,
    comment: &NewReviewComment,
) -> Result<ReviewComment> {
    let path = comment.path.trim().trim_start_matches('/');
    if comment.body.trim().is_empty() {
        return Err(AppError::invalid("a comment needs some text"));
    }
    if comment.body.len() > MAX_COMMENT_BYTES {
        return Err(AppError::invalid("the comment is too long"));
    }
    if path.is_empty() || comment.line == 0 {
        return Err(AppError::invalid(
            "a comment needs a file and a line (lines start at 1)",
        ));
    }
    let comment = NewReviewComment {
        path: path.to_owned(),
        line: comment.line,
        body: comment.body.clone(),
    };
    let parts = review_parts(repo, store)?;
    let provider = crate::hosts::provider(&parts.transport, repo, &parts.token);
    parts
        .runtime
        .block_on(async {
            let pull = provider.get(number).await?;
            provider.comment(&pull, &comment).await
        })
        .map_err(|e| review_error(e, &repo.host))
}
