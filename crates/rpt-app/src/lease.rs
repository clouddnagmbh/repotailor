// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Force push with lease and protected branches (wave 3, strand B).
//!
//! - A force push is always `--force-with-lease=<ref>:<expect>` plus `--force-if-includes`:
//!   `expect` is the remote tip the user saw in the plan ([`ForcePushPlan::expect`]), not
//!   whatever the background fetch moved the tracking ref to since. There is no force push
//!   without a lease. The kit's `GitAction::ForcePush` (tailor-kit `w3/force-push`) runs it with
//!   `Repo::with_force_push(true)`; a backup ref keeps the overwritten remote tip, undo sets it
//!   back with a lease against the pushed value.
//! - Protected branches ([`ProtectedBranches`]) live in `.git/repotailor/config`:
//!   `[protected] branch = <pattern>` (several; they replace the default), `[protected] none =
//!   true` (nothing protected). A force push there, and a rebase of their published commits, is
//!   refused (`GitBlockReason::Protected`). The kit gets the patterns with `Repo::with_protected`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tk_git::{ActionOptions, Repo};
use tk_git_types::GitCommit;
use tk_git_types::actions::{GitAction, GitActionResult, GitBlockReason, GitPlan};

use crate::AppError;
use crate::oplog::{OperationResult, SETTINGS_FILE};
use crate::sync::Writer;

/// Protected when nothing else is configured (Technische Leitplanken).
pub const DEFAULT_PROTECTED: &[&str] = &["main", "master", "release/*"];
/// `git config -f .git/repotailor/config --get-all protected.branch`.
pub const CONFIG_BRANCH: &str = "protected.branch";
/// `protected.none = true`: no branch is protected.
pub const CONFIG_NONE: &str = "protected.none";
/// The operation-log tag (the kit's action tag).
pub const ACTION: &str = "force-push";

/// Where the patterns came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProtectedSource {
    /// [`DEFAULT_PROTECTED`].
    Default,
    /// `.git/repotailor/config`.
    Repository,
}

/// The protected branches of a repository. `*` matches any characters but `/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtectedBranches {
    pub patterns: Vec<String>,
    pub source: ProtectedSource,
}

impl ProtectedBranches {
    /// The default set.
    pub fn default_set() -> Self {
        Self {
            patterns: DEFAULT_PROTECTED.iter().map(|p| (*p).to_owned()).collect(),
            source: ProtectedSource::Default,
        }
    }

    /// Whether `branch` (short name) matches one of the patterns.
    pub fn matches(&self, branch: &str) -> bool {
        self.patterns.iter().any(|p| glob(p, branch))
    }
}

/// `*` stands for any run of characters without `/`; everything else is literal (the kit's
/// rule, so the app and `Repo::with_protected` always agree).
fn glob(pattern: &str, name: &str) -> bool {
    tk_git::protected_glob(pattern, name)
}

/// A force push as the app asks for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForcePushRequest {
    /// `None`: the current branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The remote tip the user saw in the plan (full id).
    pub expect: String,
}

/// What a force push would do (reads only; no network beyond what the last fetch brought).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForcePushPlan {
    pub branch: String,
    pub remote: String,
    /// `refs/heads/<branch>` on the remote.
    pub remote_ref: String,
    /// The remote tip as last fetched: the lease, to send back in [`ForcePushRequest::expect`].
    pub expect: String,
    /// The local tip that is sent.
    pub local: String,
    /// Commits on the remote that the push takes away (the backup ref keeps them).
    pub overwritten: Vec<GitCommit>,
    /// The remote tip was integrated locally (`--force-if-includes`); `false` blocks.
    pub integrated: bool,
    /// The kit's plan (steps, refs, warnings, blocked: `protected`, `rejected`).
    pub plan: GitPlan,
}

/// What the app, the CLI and the MCP server call (strand B). Not `Send + Sync`: the one
/// implementation, [`GitForcePush`], works on a [`Writer`] the shell builds per command.
pub trait ForcePushService {
    fn protected(&self, worktree: &Path) -> Result<ProtectedBranches, AppError>;
    /// Writes `.git/repotailor/config`; [`ProtectedSource::Default`] removes the entries.
    fn set_protected(
        &self,
        worktree: &Path,
        protected: &ProtectedBranches,
    ) -> Result<ProtectedBranches, AppError>;
    fn plan(&self, worktree: &Path, request: &ForcePushRequest) -> Result<ForcePushPlan, AppError>;
    /// One operation; refused (nothing sent) when the remote moved since `expect`.
    fn push(
        &self,
        worktree: &Path,
        request: &ForcePushRequest,
    ) -> Result<OperationResult, AppError>;
}

// ---- protected branches (`.git/repotailor/config`, Git's config format) ----------------------

const SECTION: &str = "protected";

fn settings_path(repo: &Repo) -> PathBuf {
    repo.own_common_dir().join(SETTINGS_FILE)
}

fn damaged(e: impl std::fmt::Display) -> AppError {
    AppError::invalid(format!("cannot read .git/repotailor/config: {e}"))
}

impl ProtectedBranches {
    /// The protected branches of `repo`: `[protected]` of `.git/repotailor/config`, else the
    /// default set. `none = true` wins over `branch` entries.
    pub fn of(repo: &Repo) -> Result<Self, AppError> {
        let path = settings_path(repo);
        if !path.is_file() {
            return Ok(Self::default_set());
        }
        let file = gix::config::File::from_path_no_includes(path, gix::config::Source::Local)
            .map_err(damaged)?;
        let none = file
            .boolean(CONFIG_NONE)
            .map_err(|e| AppError::invalid(format!("[protected] none: {e}")))?
            .unwrap_or(false);
        if none {
            return Ok(Self {
                patterns: Vec::new(),
                source: ProtectedSource::Repository,
            });
        }
        let mut patterns: Vec<String> = Vec::new();
        for p in file.strings(CONFIG_BRANCH).unwrap_or_default() {
            let p = p.to_string().trim().to_owned();
            if !p.is_empty() && !patterns.contains(&p) {
                patterns.push(p);
            }
        }
        if patterns.is_empty() {
            return Ok(Self::default_set());
        }
        Ok(Self {
            patterns,
            source: ProtectedSource::Repository,
        })
    }
}

/// The patterns `git::open` hands the kit (`Repo::with_protected`). A damaged file protects the
/// default set: never less than the rules say.
pub fn patterns(repo: &Repo) -> Vec<String> {
    let mut patterns = ProtectedBranches::of(repo)
        .unwrap_or_else(|_| ProtectedBranches::default_set())
        .patterns;
    // Wave 4, strand D: the team file adds its branches; locally they cannot be lifted.
    for p in crate::team::protected_patterns(repo.workdir()) {
        if !patterns.contains(&p) {
            patterns.push(p);
        }
    }
    patterns
}

/// The protected branches of the repository of `worktree`.
pub fn protected(worktree: &Path) -> Result<ProtectedBranches, AppError> {
    ProtectedBranches::of(&crate::git::open(worktree)?)
}

/// A pattern as `.git/repotailor/config` can hold it unquoted: a branch name where `*` may
/// stand for a part.
fn check_pattern(p: &str) -> Result<(), AppError> {
    let bad = |why: &str| {
        Err(AppError::invalid(format!(
            "\"{p}\" cannot be a pattern: {why}."
        )))
    };
    if p.is_empty() {
        return bad("it is empty");
    }
    if p.chars()
        .any(|c| c.is_control() || c.is_whitespace() || "\"\\#;~^:?[".contains(c))
    {
        return bad("it must not contain spaces or any of \" \\ # ; ~ ^ : ? [");
    }
    if p.starts_with('/') || p.ends_with('/') || p.contains("//") || p.contains("..") {
        return bad("it must not start or end with \"/\" or contain \"//\" or \"..\"");
    }
    Ok(())
}

/// Splits a config file into the lines of `[section]` (case-insensitive, no subsection) and
/// the rest, in order.
fn without_section(text: &str, section: &str) -> Vec<String> {
    let (mut inside, mut rest) = (false, Vec::new());
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            let name = t
                .trim_start_matches('[')
                .split(']')
                .next()
                .unwrap_or("")
                .trim();
            inside = name.eq_ignore_ascii_case(section);
            if inside {
                continue;
            }
        }
        if !inside {
            rest.push(line.to_owned());
        }
    }
    rest
}

/// Writes `[protected]` of `.git/repotailor/config` (atomically; the other sections stay):
/// [`ProtectedSource::Default`] removes it, a repository set without patterns is `none = true`.
/// Answers what the file says now.
pub fn set_protected(
    worktree: &Path,
    protected: &ProtectedBranches,
) -> Result<ProtectedBranches, AppError> {
    let repo = crate::git::open(worktree)?;
    let mut patterns: Vec<String> = Vec::new();
    for p in &protected.patterns {
        let p = p.trim();
        check_pattern(p)?;
        if !patterns.iter().any(|q| q == p) {
            patterns.push(p.to_owned());
        }
    }
    let path = settings_path(&repo);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => {
            // Never overwrite a file Git could not read either.
            gix::config::File::from_bytes_no_includes(
                t.as_bytes(),
                gix::config::file::Metadata::from(gix::config::Source::Local),
                Default::default(),
            )
            .map_err(damaged)?;
            t
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let mut out = String::new();
    for line in without_section(&text, SECTION) {
        if line.trim().is_empty() && out.is_empty() {
            continue;
        }
        out.push_str(&line);
        out.push('\n');
    }
    if protected.source == ProtectedSource::Repository {
        out.push_str(&format!("[{SECTION}]\n"));
        if patterns.is_empty() {
            out.push_str("\tnone = true\n");
        }
        for p in &patterns {
            out.push_str(&format!("\tbranch = {p}\n"));
        }
    }
    std::fs::create_dir_all(repo.own_common_dir())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, out)?;
    std::fs::rename(&tmp, &path)?;
    ProtectedBranches::of(&repo)
}

// ---- plan and push -------------------------------------------------------------------------

/// The repository of `worktree` as `writer` writes to it, with force push allowed.
fn open(writer: &Writer<'_>, worktree: &Path) -> Result<Repo, AppError> {
    Ok(writer.open(worktree)?.with_force_push(true))
}

fn options<'a>(writer: &'a Writer<'_>) -> ActionOptions<'a> {
    ActionOptions {
        unsaved: writer.unsaved,
        credentials: writer.credentials,
        identity: writer.identity.as_ref(),
    }
}

/// What a force push of `request` would do (reads only, no network): the kit's plan of
/// `GitAction::ForcePush` with the lease. `request.expect` empty: the remote tip as last
/// fetched (the lease the plan offers; empty again when the branch is not on the remote).
pub fn plan(
    writer: &Writer<'_>,
    worktree: &Path,
    request: &ForcePushRequest,
) -> Result<ForcePushPlan, AppError> {
    let repo = open(writer, worktree)?;
    let target = repo.force_push_target(request.branch.as_deref())?;
    let expect = match (request.expect.trim(), &target) {
        ("", Some(t)) => t.tracked.clone().unwrap_or_default(),
        (e, _) => e.to_owned(),
    };
    let action = GitAction::ForcePush {
        branch: request.branch.clone(),
        expect: expect.clone(),
    };
    let kit = repo.plan(&action, writer.unsaved)?;
    let Some(t) = target else {
        let branch = match &request.branch {
            Some(b) => b.clone(),
            None => repo.status()?.branch.unwrap_or_default(),
        };
        return Ok(ForcePushPlan {
            branch,
            remote: String::new(),
            remote_ref: String::new(),
            expect,
            local: String::new(),
            overwritten: Vec::new(),
            integrated: true,
            plan: kit,
        });
    };
    let local = t.local.clone().unwrap_or_default();
    let (overwritten, integrated) = if expect.is_empty() || local.is_empty() {
        (Vec::new(), true)
    } else {
        (
            repo.overwritten_by(&local, &expect)?,
            repo.integrated(&t.branch, &expect)?,
        )
    };
    Ok(ForcePushPlan {
        branch: t.branch,
        remote: t.remote,
        remote_ref: t.remote_ref,
        expect,
        local,
        overwritten,
        integrated,
        plan: kit,
    })
}

/// The action `RepoTailor`'s push seams know that sends the same commits (the secret scan,
/// the LFS upload and the `pre-push` hook look at what leaves): `Push` for the current branch,
/// else `Publish` of the branch to its remote.
fn seam_action(repo: &Repo, plan: &ForcePushPlan) -> Result<GitAction, AppError> {
    let current = repo.status()?.branch;
    Ok(if current.as_deref() == Some(plan.branch.as_str()) {
        GitAction::Push
    } else {
        GitAction::Publish {
            branch: plan.branch.clone(),
            remote: plan.remote.clone(),
        }
    })
}

/// A planned force push, checked and ready: refused here (nothing sent, no operation) when
/// the plan is blocked or the seams before a push say no.
struct Ready {
    action: GitAction,
    seam: GitAction,
}

fn prepare(
    writer: &Writer<'_>,
    worktree: &Path,
    request: &ForcePushRequest,
) -> Result<Option<Ready>, AppError> {
    let repo = open(writer, worktree)?;
    let planned = plan(writer, worktree, request)?;
    if let Some(b) = &planned.plan.blocked {
        if b.reason == GitBlockReason::NothingToDo {
            return Ok(None);
        }
        return Err(AppError::Git {
            message: b.message.clone(),
        });
    }
    let seam = seam_action(&repo, &planned)?;
    crate::rescue::check_push(&repo, worktree, &seam)?;
    crate::lfs::before_push(worktree, &seam)?;
    crate::hooks::before_action(worktree, &seam)?;
    Ok(Some(Ready {
        action: GitAction::ForcePush {
            branch: request.branch.clone(),
            expect: request.expect.trim().to_owned(),
        },
        seam,
    }))
}

fn send(writer: &Writer<'_>, worktree: &Path, ready: &Ready) -> Result<GitActionResult, AppError> {
    let repo = open(writer, worktree)?;
    let done = repo.apply(&ready.action, &options(writer))?;
    crate::hooks::after_action(worktree, &ready.seam, &done);
    Ok(done)
}

/// One checked force push inside an operation someone else holds (strand C's stack push): the
/// same plan, refusal and seams before a push (secret scan, LFS upload, `pre-push`) as
/// [`push`], without an operation of its own. `None`: the remote already has it.
pub(crate) fn push_step(
    writer: &Writer<'_>,
    worktree: &Path,
    request: &ForcePushRequest,
) -> Result<Option<GitActionResult>, AppError> {
    match prepare(writer, worktree, request)? {
        Some(ready) => send(writer, worktree, &ready).map(Some),
        None => Ok(None),
    }
}

/// Force pushes `request` with its lease as one operation (snapshot before, the kit step with
/// its journal entry, the log entry; undo sets the remote back with a lease). Refused before
/// anything is sent when the plan is blocked (protected, someone pushed, nothing to do).
pub fn push(
    writer: &Writer<'_>,
    worktree: &Path,
    request: &ForcePushRequest,
) -> Result<OperationResult, AppError> {
    push_many(writer, worktree, std::slice::from_ref(request))
}

/// Force pushes several branches as **one** operation with one undo (strand C's "push the
/// stack"), in the order given, each with its own lease. Every plan is checked first: when one
/// is blocked nothing is sent; branches the remote already has are left out. A lease the
/// remote refuses stops there: what was sent before stays sent, the operation is logged as
/// failed and its undo takes those back.
pub fn push_many(
    writer: &Writer<'_>,
    worktree: &Path,
    requests: &[ForcePushRequest],
) -> Result<OperationResult, AppError> {
    let mut ready = Vec::new();
    for r in requests {
        if r.expect.trim().is_empty()
            && let Some(t) = open(writer, worktree)?.force_push_target(r.branch.as_deref())?
            && t.tracked.is_some()
        {
            return Err(AppError::invalid(format!(
                "Plan the force push of {} first: the lease is the tip of {}/{} you saw.",
                t.branch,
                t.remote,
                t.remote_ref.trim_start_matches("refs/heads/")
            )));
        }
        if let Some(x) = prepare(writer, worktree, r)? {
            ready.push(x);
        }
    }
    if ready.is_empty() {
        return Err(AppError::Git {
            message: "Nothing to send: the server has all your commits.".into(),
        });
    }
    let names: Vec<String> = ready
        .iter()
        .map(|r| match &r.action {
            GitAction::ForcePush {
                branch: Some(b), ..
            } => b.clone(),
            _ => crate::git::read::status(worktree)
                .ok()
                .and_then(|s| s.branch)
                .unwrap_or_else(|| "the current branch".into()),
        })
        .collect();
    let summary = match names.as_slice() {
        [one] => format!("Force pushed {one} with lease"),
        many => format!("Force pushed {} with lease", many.join(", ")),
    };
    let (messages, operation) = crate::undo::record(
        worktree,
        ACTION,
        &summary,
        None,
        |rec| {
            let mut messages = Vec::new();
            for r in &ready {
                let done = send(writer, worktree, r)?;
                rec.step(done.undo.as_ref())?;
                messages.push(done.message);
            }
            Ok(messages)
        },
        |m| m.join(" "),
    )?;
    let operation = operation.ok_or_else(|| AppError::Git {
        message: "The force push was made but not logged.".into(),
    })?;
    Ok(OperationResult {
        message: messages.join(" "),
        operation,
        reload: true,
        outcome: None,
    })
}

/// [`ForcePushService`] on a [`Writer`] (the app builds one per command).
pub struct GitForcePush<'a> {
    pub writer: &'a Writer<'a>,
}

impl ForcePushService for GitForcePush<'_> {
    fn protected(&self, worktree: &Path) -> Result<ProtectedBranches, AppError> {
        protected(worktree)
    }
    fn set_protected(
        &self,
        worktree: &Path,
        protected: &ProtectedBranches,
    ) -> Result<ProtectedBranches, AppError> {
        set_protected(worktree, protected)
    }
    fn plan(&self, worktree: &Path, request: &ForcePushRequest) -> Result<ForcePushPlan, AppError> {
        plan(self.writer, worktree, request)
    }
    fn push(
        &self,
        worktree: &Path,
        request: &ForcePushRequest,
    ) -> Result<OperationResult, AppError> {
        push(self.writer, worktree, request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_like_the_rules_say() {
        let p = ProtectedBranches::default_set();
        assert!(p.matches("main"));
        assert!(p.matches("master"));
        assert!(p.matches("release/1.0"));
        assert!(!p.matches("release/1.0/hotfix"));
        assert!(!p.matches("feature/main"));
        assert!(!p.matches("mainline"));
        let own = ProtectedBranches {
            patterns: vec!["prod-*".into(), "*/stable".into()],
            source: ProtectedSource::Repository,
        };
        assert!(own.matches("prod-eu"));
        assert!(own.matches("team/stable"));
        assert!(!own.matches("a/b/stable"));
    }
}
