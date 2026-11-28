// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Rebase (wave 3, strand A; interface): interactive rebase as picks in memory, continue, skip,
//! abort, pull with rebase. The engine is the kit's `GitAction::Rebase` (tailor-kit `w3/rebase`,
//! `tk_git_types::rebase`); RepoTailor owns the editor's model ([`RebaseTodo`]), the request the
//! app, the CLI and the MCP server send ([`RebaseRequest`]) and the commands around it.
//!
//! Rules (docs/wellen/welle-3.md, decisions 1 and 2):
//! - Every command that writes is one operation (`crate::undo::record`, snapshot before); the
//!   branch moves once, at the end, with a backup ref; undo puts everything back.
//! - [`RebaseService::preview`] is the dry run (`crate::dryrun::DryRun`, accepted with
//!   `dryrun_accept`): nothing in `.git` changes.
//! - A step that stops leaves Git's own `.git/rebase-merge/` behind, so `git status` and
//!   `git rebase --continue/--abort` agree with the app, and a rebase `git rebase` started is
//!   continued here the same way.
//! - Replacing published commits needs `allow_published`; on a protected branch (strand B) it is
//!   refused.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::GitPullResult;
use tk_git_types::actions::{GitAction, GitActionResult, GitBlockReason};
use tk_git_types::rebase::{GitRebaseState, GitRebaseStep, GitRebaseStepKind, GitRebaseStop};

use crate::AppError;
use crate::dryrun::{DryRun, DryRunService};
use crate::hooks::HookName;
use crate::oplog::{Operation, OperationResult, OperationSource};
use crate::sync::Writer;

/// What a step does with its commit (the words of `git rebase -i`; the kit's
/// `GitRebaseStepKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RebaseStepKind {
    Pick,
    Reword,
    Edit,
    Squash,
    Fixup,
    Drop,
}

/// One line of the todo, applied in order (oldest first); the kit's `GitRebaseStep`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseStep {
    pub kind: RebaseStepKind,
    /// Full commit id.
    pub commit: String,
    /// `reword`, `squash`: the new message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// A rebase as the app asks for it: `git rebase [-i] [--autosquash] [--onto <onto>] <upstream>
/// <branch>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseRequest {
    /// The branch that moves; `None`: the current one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// What the commits are replayed on (branch, tag, commit).
    pub onto: String,
    /// Replay the commits after this one; `None`: after the merge base of `branch` and `onto`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    /// The todo; empty: pick every commit (with `autosquash` reordered as Git does).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<RebaseStep>,
    #[serde(default)]
    pub autosquash: bool,
    /// The user confirmed replacing commits that are on a remote (a force push follows).
    #[serde(default)]
    pub allow_published: bool,
}

/// One line of the editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseTodoItem {
    pub step: RebaseStep,
    pub subject: String,
    pub author: String,
    /// Unix seconds (author time).
    pub time: i64,
    /// The commit this `fixup!`/`squash!`/`amend!` commit folds into with autosquash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixup_of: Option<String>,
    /// The commit is on a remote-tracking branch (replacing it rewrites shared history).
    #[serde(default)]
    pub published: bool,
}

/// What the editor starts from (`RebaseService::todo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseTodo {
    /// The branch that moves (short name).
    pub branch: String,
    /// The commit the steps are replayed on.
    pub onto: String,
    /// The last commit not replayed.
    pub base: String,
    /// Oldest first.
    pub items: Vec<RebaseTodoItem>,
    /// Why the branch cannot be rewritten (protected), plain words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected: Option<String>,
}

/// Why a rebase in progress stopped (the kit's `GitRebaseStop`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RebaseStop {
    Conflict,
    Edit,
    /// A reword or squash waits for its message.
    Message,
    /// Stopped by someone else (`git rebase` on the command line, `break`, `exec`).
    Other,
}

/// A rebase in progress (`.git/rebase-merge/`, also one `git rebase` started).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseProgress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub onto: String,
    /// The branch's tip before the rebase (abort goes back there).
    pub orig_head: String,
    pub done: Vec<RebaseStep>,
    pub todo: Vec<RebaseStep>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_at: Option<String>,
    pub stop: RebaseStop,
    /// Repository-relative, leading `/`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
    /// The message the stopped step proposes (reword, squash).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// The answer of start, continue, skip and pull: the operation, and where it stopped if it did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebaseOutcome {
    pub result: OperationResult,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped: Option<RebaseProgress>,
}

/// How `git_pull` integrates the upstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PullMode {
    Merge,
    Rebase,
}

/// The operation-log tags of the rebase commands (the kit's action tags where there is one).
pub const ACTION_REBASE: &str = "rebase";
pub const ACTION_CONTINUE: &str = "rebase-continue";
pub const ACTION_SKIP: &str = "rebase-skip";
pub const ACTION_ABORT: &str = "abort";
pub const ACTION_PULL: &str = "pull-rebase";
/// Git's own folder of a stopped interactive rebase.
pub const REBASE_MERGE_DIR: &str = "rebase-merge";

/// What the app, the CLI and the MCP server call (strand A). All act on `worktree`.
pub trait RebaseService {
    /// The editor's starting point (reads only).
    fn todo(&self, worktree: &Path, request: &RebaseRequest) -> Result<RebaseTodo, AppError>;
    /// The dry run: result graph, files, conflicts; kept for `dryrun_accept`.
    fn preview(&self, worktree: &Path, request: &RebaseRequest) -> Result<DryRun, AppError>;
    fn start(&self, worktree: &Path, request: &RebaseRequest) -> Result<RebaseOutcome, AppError>;
    fn progress(&self, worktree: &Path) -> Result<Option<RebaseProgress>, AppError>;
    fn continue_rebase(
        &self,
        worktree: &Path,
        message: Option<&str>,
    ) -> Result<RebaseOutcome, AppError>;
    fn skip(&self, worktree: &Path) -> Result<RebaseOutcome, AppError>;
    /// Back to where the rebase started (also one `git rebase` started).
    fn abort(&self, worktree: &Path) -> Result<OperationResult, AppError>;
    /// Fetch, then rebase the current branch onto its upstream.
    fn pull(&self, worktree: &Path) -> Result<RebaseOutcome, AppError>;
}

// ---- the kit's types --------------------------------------------------------------------------

fn to_kit(kind: RebaseStepKind) -> GitRebaseStepKind {
    match kind {
        RebaseStepKind::Pick => GitRebaseStepKind::Pick,
        RebaseStepKind::Reword => GitRebaseStepKind::Reword,
        RebaseStepKind::Edit => GitRebaseStepKind::Edit,
        RebaseStepKind::Squash => GitRebaseStepKind::Squash,
        RebaseStepKind::Fixup => GitRebaseStepKind::Fixup,
        RebaseStepKind::Drop => GitRebaseStepKind::Drop,
    }
}

fn from_kit(kind: GitRebaseStepKind) -> RebaseStepKind {
    match kind {
        GitRebaseStepKind::Pick => RebaseStepKind::Pick,
        GitRebaseStepKind::Reword => RebaseStepKind::Reword,
        GitRebaseStepKind::Edit => RebaseStepKind::Edit,
        GitRebaseStepKind::Squash => RebaseStepKind::Squash,
        GitRebaseStepKind::Fixup => RebaseStepKind::Fixup,
        GitRebaseStepKind::Drop => RebaseStepKind::Drop,
    }
}

fn step_from_kit(s: &GitRebaseStep) -> RebaseStep {
    RebaseStep {
        kind: from_kit(s.kind),
        commit: s.commit.clone(),
        message: s.message.clone(),
    }
}

fn stop_from_kit(s: GitRebaseStop) -> RebaseStop {
    match s {
        GitRebaseStop::Conflict => RebaseStop::Conflict,
        GitRebaseStop::Edit => RebaseStop::Edit,
        GitRebaseStop::Message => RebaseStop::Message,
        GitRebaseStop::Other => RebaseStop::Other,
    }
}

impl RebaseRequest {
    /// The kit's action for this request.
    pub fn action(&self) -> GitAction {
        GitAction::Rebase {
            branch: self.branch.clone(),
            onto: self.onto.clone(),
            upstream: self.upstream.clone(),
            steps: self
                .steps
                .iter()
                .map(|s| GitRebaseStep {
                    kind: to_kit(s.kind),
                    commit: s.commit.clone(),
                    message: s.message.clone(),
                })
                .collect(),
            autosquash: self.autosquash,
            allow_published: self.allow_published,
        }
    }

    /// `git rebase --onto <onto> <upstream> <branch>` as one request (the restack of strand C
    /// runs it as one step inside its own operation, `Writer::apply_unhooked`).
    pub fn onto(onto: &str, upstream: &str, branch: &str) -> Self {
        Self {
            branch: Some(branch.to_owned()),
            onto: onto.to_owned(),
            upstream: Some(upstream.to_owned()),
            steps: Vec::new(),
            autosquash: false,
            allow_published: false,
        }
    }
}

impl RebaseProgress {
    fn from_kit(s: GitRebaseState, message: Option<String>) -> Self {
        Self {
            branch: s.branch,
            onto: s.onto,
            orig_head: s.orig_head,
            done: s.done.iter().map(step_from_kit).collect(),
            todo: s.todo.iter().map(step_from_kit).collect(),
            stopped_at: s.stopped_at,
            stop: stop_from_kit(s.stop),
            conflicts: s.conflicts,
            message,
        }
    }
}

// ---- the service ------------------------------------------------------------------------------

/// [`RebaseService`] on the kit: writes through `writer` (profile, identity, signing; each
/// command one operation in the log), previews through `dry` (the dry runs `dryrun_accept`
/// accepts).
pub struct GitRebase<'a> {
    pub writer: &'a Writer<'a>,
    pub dry: Option<&'a dyn DryRunService>,
}

impl RebaseService for GitRebase<'_> {
    fn todo(&self, worktree: &Path, request: &RebaseRequest) -> Result<RebaseTodo, AppError> {
        todo(self.writer, worktree, request)
    }

    fn preview(&self, worktree: &Path, request: &RebaseRequest) -> Result<DryRun, AppError> {
        let dry = self
            .dry
            .ok_or_else(|| AppError::unsupported("There is no dry run here."))?;
        dry.run(worktree, &request.action())
    }

    fn start(&self, worktree: &Path, request: &RebaseRequest) -> Result<RebaseOutcome, AppError> {
        run(self.writer, worktree, &request.action())
    }

    fn progress(&self, worktree: &Path) -> Result<Option<RebaseProgress>, AppError> {
        progress(worktree)
    }

    fn continue_rebase(
        &self,
        worktree: &Path,
        message: Option<&str>,
    ) -> Result<RebaseOutcome, AppError> {
        run(
            self.writer,
            worktree,
            &GitAction::RebaseContinue {
                message: message.map(str::to_owned),
            },
        )
    }

    fn skip(&self, worktree: &Path) -> Result<RebaseOutcome, AppError> {
        run(self.writer, worktree, &GitAction::RebaseSkip)
    }

    fn abort(&self, worktree: &Path) -> Result<OperationResult, AppError> {
        if progress(worktree)?.is_none() {
            return Err(AppError::invalid("No rebase is in progress."));
        }
        Ok(run(self.writer, worktree, &GitAction::Abort)?.result)
    }

    fn pull(&self, worktree: &Path) -> Result<RebaseOutcome, AppError> {
        run(self.writer, worktree, &GitAction::PullRebase)
    }
}

/// The rebase in progress in `worktree`, with the message its stopped step proposes.
pub fn progress(worktree: &Path) -> Result<Option<RebaseProgress>, AppError> {
    let repo = crate::git::open(worktree)?;
    let Some(state) = repo.rebase_state()? else {
        return Ok(None);
    };
    let message = repo.rebase_message()?;
    Ok(Some(RebaseProgress::from_kit(state, message)))
}

/// The editor's starting point: the plan's resolved todo with author, time, whether each commit
/// is on a remote, and which commit a `fixup!`/`squash!`/`amend!` commit folds into.
pub fn todo(
    writer: &Writer<'_>,
    worktree: &Path,
    request: &RebaseRequest,
) -> Result<RebaseTodo, AppError> {
    let plan = writer.plan(worktree, &request.action())?;
    let Some(preview) = plan.rebase.clone() else {
        let message = plan
            .blocked
            .map(|b| b.message)
            .unwrap_or_else(|| "There is nothing to rebase.".into());
        return Err(AppError::invalid(message));
    };
    let protected = plan
        .blocked
        .as_ref()
        .filter(|b| b.reason == GitBlockReason::Protected)
        .map(|b| b.message.clone());
    // Where autosquash would fold each commit: into the last commit it does not fold.
    let mut folds_into: HashMap<String, String> = HashMap::new();
    let auto = RebaseRequest {
        steps: Vec::new(),
        autosquash: true,
        ..request.clone()
    };
    if let Some(p) = writer.plan(worktree, &auto.action())?.rebase {
        let mut owner: Option<String> = None;
        for s in &p.steps {
            match s.step.kind {
                GitRebaseStepKind::Squash | GitRebaseStepKind::Fixup => {
                    if let Some(o) = &owner
                        && is_fixupish(&s.subject)
                    {
                        folds_into.insert(s.step.commit.clone(), o.clone());
                    }
                }
                _ => owner = Some(s.step.commit.clone()),
            }
        }
    }
    let gix = gix::open(worktree).map_err(|e| AppError::Git {
        message: format!("cannot open the repository: {e}"),
    })?;
    let ids: Vec<String> = preview
        .steps
        .iter()
        .map(|s| s.step.commit.clone())
        .collect();
    let published = published(&gix, &ids, &preview.base)?;
    let mut items = Vec::with_capacity(preview.steps.len());
    for s in &preview.steps {
        let (author, time) = author_of(&gix, &s.step.commit);
        items.push(RebaseTodoItem {
            step: step_from_kit(&s.step),
            subject: s.subject.clone(),
            author,
            time,
            fixup_of: folds_into.get(&s.step.commit).cloned(),
            published: published.contains(&s.step.commit),
        });
    }
    Ok(RebaseTodo {
        branch: preview.branch,
        onto: preview.onto,
        base: preview.base,
        items,
        protected,
    })
}

fn is_fixupish(subject: &str) -> bool {
    ["fixup!", "squash!", "amend!"]
        .iter()
        .any(|p| subject.starts_with(p))
}

fn author_of(repo: &gix::Repository, id: &str) -> (String, i64) {
    let found = gix::ObjectId::from_hex(id.as_bytes())
        .ok()
        .and_then(|oid| repo.find_commit(oid).ok());
    let Some(commit) = found else {
        return (String::new(), 0);
    };
    match commit.author() {
        Ok(a) => (a.name.to_string(), a.time().map(|t| t.seconds).unwrap_or(0)),
        Err(_) => (String::new(), 0),
    }
}

/// Which of `ids` a remote-tracking branch has (walking from every remote tip down to `base`).
fn published(
    repo: &gix::Repository,
    ids: &[String],
    base: &str,
) -> Result<HashSet<String>, AppError> {
    let fail = |e: &dyn std::fmt::Display| AppError::Git {
        message: format!("cannot read the remote branches: {e}"),
    };
    let mut tips = Vec::new();
    let refs = repo.references().map_err(|e| fail(&e))?;
    for r in refs.remote_branches().map_err(|e| fail(&e))? {
        let Ok(mut r) = r else { continue };
        if let Ok(id) = r.peel_to_id() {
            tips.push(id.detach());
        }
    }
    if tips.is_empty() || ids.is_empty() {
        return Ok(HashSet::new());
    }
    let wanted: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut walk = repo.rev_walk(tips);
    if let Ok(b) = gix::ObjectId::from_hex(base.as_bytes()) {
        walk = walk.with_hidden([b]);
    }
    let mut out = HashSet::new();
    for info in walk.all().map_err(|e| fail(&e))? {
        let info = info.map_err(|e| fail(&e))?;
        let id = info.id.to_string();
        if wanted.contains(id.as_str()) {
            out.insert(id);
        }
    }
    Ok(out)
}

/// Runs the kit action `action` through `writer` as one operation (snapshot before, the kit
/// step, the log entry); refused before anything changes when its plan is blocked. Answers
/// with the operation and, when a step stopped, where.
///
/// Hooks (strand F) as `git rebase` runs them: `pre-rebase <upstream> [<branch>]` before a
/// rebase starts (a failing one stops it, nothing changed; for a pull after the fetch, with the
/// fetched upstream, as `git pull --rebase`), `post-checkout <orig-head> <onto> 1` once the
/// branch's commits are replayed onto `onto`, `post-rewrite rebase` with the `old new` pairs when
/// the rebase finishes. `prepare-commit-msg` and `post-commit`, which `git` runs for every
/// replayed commit, do not run: the kit replays in memory and writes the branch once.
pub fn run(
    writer: &Writer<'_>,
    worktree: &Path,
    action: &GitAction,
) -> Result<RebaseOutcome, AppError> {
    let starts = matches!(action, GitAction::Rebase { .. } | GitAction::PullRebase);
    if matches!(action, GitAction::PullRebase) && has_hook(worktree, HookName::PreRebase) {
        // `git pull --rebase` fetches before `pre-rebase` runs; the fetch moves only
        // `refs/remotes/*` (not undoable, like the background fetch), the pull's own fetch then
        // finds nothing new.
        if progress(worktree)?.is_none() {
            writer.apply_unhooked(worktree, &GitAction::Fetch { remote: None })?;
        }
    }
    let plan = writer.plan(worktree, action)?;
    if let Some(b) = &plan.blocked {
        return Err(AppError::Git {
            message: b.message.clone(),
        });
    }
    let before = Head::read(worktree);
    // What the run replays (the resolved todo; for a continue or skip also the steps done
    // before the stop), for `post-rewrite`.
    let replays: Vec<(GitRebaseStepKind, String, bool)> = plan
        .rebase
        .iter()
        .flat_map(|p| &p.steps)
        .map(|s| (s.step.kind, s.step.commit.clone(), s.empty))
        .collect();
    if starts && let Some(p) = &plan.rebase {
        let (upstream, branch) = match action {
            GitAction::Rebase {
                upstream,
                onto,
                branch,
                ..
            } => (
                upstream.clone().unwrap_or_else(|| onto.clone()),
                branch.clone(),
            ),
            _ => (p.onto.clone(), None),
        };
        crate::hooks::pre_rebase(worktree, &upstream, branch.as_deref())?;
    }
    let tag = crate::sync::action_tag(action);
    let summary = plan.steps.first().cloned().unwrap_or_else(|| tag.clone());
    let (done, operation): (GitActionResult, Option<Operation>) = crate::undo::record(
        worktree,
        &tag,
        &summary,
        None,
        |rec| {
            let done = writer.apply_unhooked(worktree, action)?;
            rec.step(done.undo.as_ref())?;
            Ok(done)
        },
        |done| done.message.clone(),
    )?;
    let operation = operation.unwrap_or_else(|| unlogged(&tag, &done));
    let stopped = progress(worktree)?;
    after_hooks(
        worktree,
        starts,
        &plan,
        &before,
        &replays,
        stopped.is_none(),
    );
    Ok(RebaseOutcome {
        result: OperationResult {
            message: done.message,
            operation,
            reload: done.reload,
            outcome: done.outcome,
        },
        stopped,
    })
}

fn has_hook(worktree: &Path, name: HookName) -> bool {
    use crate::hooks::HookService;
    crate::hooks::Hooks
        .list(worktree)
        .is_ok_and(|l| l.iter().any(|h| h.name == name && h.runnable))
}

/// `HEAD` before a run: its commit and whether it is on the branch being rebased.
struct Head {
    id: Option<String>,
    branch: Option<String>,
}

impl Head {
    fn read(worktree: &Path) -> Self {
        let repo = gix::open(worktree).ok();
        let id = repo
            .as_ref()
            .and_then(|r| r.head_id().ok())
            .map(|i| i.to_string());
        let branch = repo
            .as_ref()
            .and_then(|r| r.head_name().ok().flatten())
            .map(|n| n.as_bstr().to_string());
        Self { id, branch }
    }
}

/// The `post-*` hooks of a run that went through; their exit codes change nothing.
fn after_hooks(
    worktree: &Path,
    starts: bool,
    plan: &tk_git_types::actions::GitPlan,
    before: &Head,
    replays: &[(GitRebaseStepKind, String, bool)],
    finished: bool,
) {
    let Some(p) = &plan.rebase else { return };
    let current = before
        .branch
        .as_deref()
        .is_some_and(|b| b == p.branch || b.strip_prefix("refs/heads/") == Some(&p.branch))
        || before.branch.is_none();
    // Like `git rebase`, picks of commits already on `onto` are skipped: `onto` moves past them
    // (that is what `post-checkout` names) and they are not rewritten.
    let (onto, skipped) = skip_unnecessary_picks(worktree, &p.onto, replays);
    if starts
        && current
        && let Some(old) = &before.id
    {
        let _ = crate::hooks::post_checkout(worktree, old, &onto, true);
    }
    if !finished {
        return;
    }
    let full = if p.branch.starts_with("refs/") {
        p.branch.clone()
    } else {
        format!("refs/heads/{}", p.branch)
    };
    let tip = if before.branch.is_none() {
        Head::read(worktree).id
    } else {
        gix::open(worktree).ok().and_then(|r| {
            let mut found = r.find_reference(full.as_str()).ok()?;
            found.peel_to_id().ok().map(|i| i.to_string())
        })
    };
    let Some(tip) = tip else { return };
    let pairs = rewritten(worktree, &onto, &tip, &replays[skipped..]);
    if !pairs.is_empty() {
        let _ = crate::hooks::post_rewrite(worktree, "rebase", &pairs);
    }
}

/// Where `git rebase` really starts: past the leading picks whose commit already sits on
/// `onto` (its only parent is `onto`, then the one before). Returns the new `onto` and how many
/// steps that skips.
fn skip_unnecessary_picks(
    worktree: &Path,
    onto: &str,
    replays: &[(GitRebaseStepKind, String, bool)],
) -> (String, usize) {
    let mut at = onto.to_owned();
    let Ok(repo) = gix::open(worktree) else {
        return (at, 0);
    };
    let mut n = 0;
    for (kind, commit, _) in replays {
        if *kind != GitRebaseStepKind::Pick {
            break;
        }
        let parents: Vec<String> = gix::ObjectId::from_hex(commit.as_bytes())
            .ok()
            .and_then(|id| repo.find_commit(id).ok())
            .map(|c| c.parent_ids().map(|p| p.to_string()).collect())
            .unwrap_or_default();
        if parents.len() != 1 || parents[0] != at {
            break;
        }
        at = commit.clone();
        n += 1;
    }
    (at, n)
}

/// The `old new` pairs `git rebase` hands `post-rewrite`: every replayed commit (also one kept
/// as it was) with the commit it became; the commits of a squash or fixup chain all with the
/// chain's last. Empty when the new commits do not line up with the steps (nothing then is
/// better than wrong pairs).
fn rewritten(
    worktree: &Path,
    onto: &str,
    tip: &str,
    replays: &[(GitRebaseStepKind, String, bool)],
) -> Vec<(String, String)> {
    let Ok(repo) = gix::open(worktree) else {
        return Vec::new();
    };
    let (Ok(tip), Ok(onto)) = (
        gix::ObjectId::from_hex(tip.as_bytes()),
        gix::ObjectId::from_hex(onto.as_bytes()),
    ) else {
        return Vec::new();
    };
    let Ok(walk) = repo.rev_walk([tip]).with_hidden([onto]).all() else {
        return Vec::new();
    };
    let mut new: Vec<String> = walk
        .filter_map(|i| i.ok())
        .map(|i| i.id.to_string())
        .collect();
    new.reverse();
    // Which new commit each step lands in (`None`: dropped).
    let mut at: Vec<Option<usize>> = Vec::with_capacity(replays.len());
    let mut count: usize = 0;
    let mut chain: Option<usize> = None;
    for (kind, _, empty) in replays {
        match kind {
            GitRebaseStepKind::Drop => at.push(None),
            GitRebaseStepKind::Squash | GitRebaseStepKind::Fixup => match chain {
                Some(i) => at.push(Some(i)),
                None => at.push(None),
            },
            _ if *empty => at.push(None),
            _ => {
                chain = Some(count);
                at.push(Some(count));
                count += 1;
            }
        }
    }
    if count != new.len() {
        return Vec::new();
    }
    replays
        .iter()
        .zip(at)
        .filter_map(|((_, old, _), i)| Some((old.clone(), new.get(i?)?.clone())))
        .collect()
}

/// The operation of a run without an installed log (tests, tools): the kit's journal entry is
/// its undo.
fn unlogged(tag: &str, done: &GitActionResult) -> Operation {
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Operation {
        id: done.undo.as_ref().map(|u| u.id.clone()).unwrap_or_default(),
        action: tag.to_owned(),
        summary: done.message.clone(),
        time,
        source: OperationSource::current(),
        actor: crate::oplog::current_actor(),
        worktree: crate::oplog::MAIN_WORKTREE.into(),
        refs: done
            .undo
            .as_ref()
            .map(|u| u.refs.clone())
            .unwrap_or_default(),
        files: Vec::new(),
        snapshot: None,
        kit_undo: done.undo.iter().map(|u| u.id.clone()).collect(),
        undoes: None,
        undoable: done.undo.is_some(),
        interrupted: false,
        stale: None,
    }
}

/// Seam in `Writer::pull`: how this repository pulls (`branch.<name>.rebase`, then
/// `pull.rebase`; `true`, `interactive`, `merges` count as rebase, as for `git pull`).
pub fn pull_mode(worktree: &Path) -> Result<PullMode, AppError> {
    let repo = crate::git::open(worktree)?;
    let branch = gix::open(worktree)
        .ok()
        .and_then(|g| g.head_name().ok().flatten())
        .map(|n| n.shorten().to_string());
    let value = branch
        .and_then(|b| repo.config_value(&format!("branch.{b}.rebase")))
        .or_else(|| repo.config_value("pull.rebase"));
    Ok(
        match value.as_deref().map(|v| v.trim().to_ascii_lowercase()) {
            Some(v)
                if matches!(
                    v.as_str(),
                    "true"
                        | "yes"
                        | "on"
                        | "1"
                        | "interactive"
                        | "i"
                        | "merges"
                        | "m"
                        | "preserve"
                        | "p"
                ) =>
            {
                PullMode::Rebase
            }
            _ => PullMode::Merge,
        },
    )
}

/// Seam in `Writer::pull` for [`PullMode::Rebase`]: fetch, then rebase the current branch onto
/// its upstream, as one operation (conflicts stop the rebase for the conflict views).
pub fn pull(writer: &Writer<'_>, worktree: &Path) -> Result<GitPullResult, AppError> {
    let done = run(writer, worktree, &GitAction::PullRebase)?;
    Ok(done.result.outcome.unwrap_or(GitPullResult::UpToDate))
}
