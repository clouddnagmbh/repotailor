// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Planning and running a translated step. Every step that changes something is one operation
//! (snapshot before, the kit step with its journal entry, the log entry under the action's own
//! tag), through the same code the app's buttons use: `Writer::apply`, `rebase::run`,
//! `lease::push`, `staging`. Rewriting steps are planned as a dry run.

use std::path::Path;

use gix::bstr::{BStr, ByteSlice as _};
use tk_git_types::GitFileState;
use tk_git_types::actions::{GitAction, GitActionResult};

use super::forms::under;
use super::{CommandPlan, CommandStep, annotate};
use crate::AppError;
use crate::dryrun::DryRunService;
use crate::lease::ForcePushRequest;
use crate::oplog::{Operation, OperationResult, OperationSource};
use crate::sync::Writer;

type Result<T> = std::result::Result<T, AppError>;

/// The operation-log tag of `git rm --cached` (the index command of its own).
pub const ACTION_UNTRACK: &str = "untrack";

/// Steps that replace commits or move a branch backwards: they are planned as a dry run
/// (`reset`, `rebase`, `commit --amend`, `branch -D`, `branch -f`, a history rewrite).
pub fn rewrites(step: &CommandStep) -> bool {
    matches!(
        step,
        CommandStep::Action {
            action: GitAction::Reset { .. }
                | GitAction::Rebase { .. }
                | GitAction::Amend { .. }
                | GitAction::DeleteBranch { force: true, .. }
                | GitAction::Rewrite { .. }
        }
    )
}

/// A step whose plan is a dry run (rewriting, and the kit can preview it in memory).
pub fn needs_dry_run(step: &CommandStep) -> bool {
    match step {
        CommandStep::Action { action } => rewrites(step) && tk_git::dry_run_supported(action),
        _ => false,
    }
}

/// The plan of a rewriting step: the dry run, its plan with the command.
pub fn plan_dry(
    dry: &dyn DryRunService,
    worktree: &Path,
    step: &CommandStep,
) -> Result<CommandPlan> {
    let CommandStep::Action { action } = step else {
        return Ok(CommandPlan::default());
    };
    let mut d = dry.run(worktree, action)?;
    if let Some(p) = d.plan.as_mut() {
        annotate(action, p);
    }
    Ok(CommandPlan {
        plan: d.plan.clone(),
        dry_run: Some(d),
    })
}

fn lease_request(
    writer: &Writer<'_>,
    worktree: &Path,
    branch: &Option<String>,
    expect: &str,
) -> Result<ForcePushRequest> {
    let mut request = ForcePushRequest {
        branch: branch.clone(),
        expect: expect.to_owned(),
    };
    // `--force-with-lease` without a value: the remote branch as last fetched, like Git.
    if request.expect.is_empty() {
        request.expect = crate::lease::plan(writer, worktree, &request)?.expect;
    }
    Ok(request)
}

pub fn plan(
    writer: &Writer<'_>,
    dry: Option<&dyn DryRunService>,
    worktree: &Path,
    step: &CommandStep,
) -> Result<CommandPlan> {
    let CommandStep::Action { action } = step else {
        return Ok(CommandPlan::default());
    };
    if let GitAction::ForcePush { branch, expect } = action {
        let request = lease_request(writer, worktree, branch, expect)?;
        let mut p = crate::lease::plan(writer, worktree, &request)?.plan;
        annotate(&p.action.clone(), &mut p);
        return Ok(CommandPlan {
            plan: Some(p),
            dry_run: None,
        });
    }
    if needs_dry_run(step)
        && let Some(dry) = dry
    {
        return plan_dry(dry, worktree, step);
    }
    Ok(CommandPlan {
        plan: Some(writer.plan(worktree, action)?),
        dry_run: None,
    })
}

/// The newest operation of `worktree` (to hand back the one a step just logged).
fn newest(worktree: &Path) -> Option<Operation> {
    let log = crate::undo::operation_log()?;
    log.list(worktree, None, 1).ok()?.into_iter().next()
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Without an operation log (nothing installed it): what the kit's journal entry says.
fn unlogged(tag: &str, done: &GitActionResult) -> Operation {
    Operation {
        id: done.undo.as_ref().map(|u| u.id.clone()).unwrap_or_default(),
        action: tag.to_owned(),
        summary: done.message.clone(),
        time: now(),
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

/// The operation a step logged: the newest one, when it is new.
fn logged(worktree: &Path, before: Option<&str>, tag: &str, done: &GitActionResult) -> Operation {
    match newest(worktree) {
        Some(op) if Some(op.id.as_str()) != before => op,
        _ => unlogged(tag, done),
    }
}

pub fn run(writer: &Writer<'_>, worktree: &Path, step: &CommandStep) -> Result<OperationResult> {
    let before = newest(worktree).map(|o| o.id);
    let before = before.as_deref();
    match step {
        CommandStep::Action { action } => run_action(writer, worktree, action, before),
        CommandStep::Stage { paths } => {
            let files = expand(worktree, paths, Side::Stage)?;
            crate::staging::stage(worktree, &files)?;
            Ok(index_result(
                worktree,
                before,
                "stage",
                format!("Staged {}.", count(&files)),
            ))
        }
        CommandStep::Unstage { paths } => {
            let files = expand(worktree, paths, Side::Unstage)?;
            crate::staging::unstage(worktree, &files)?;
            Ok(index_result(
                worktree,
                before,
                "unstage",
                format!("Unstaged {}.", count(&files)),
            ))
        }
        CommandStep::Untrack { paths } => {
            let summary = untrack(worktree, paths)?;
            Ok(index_result(worktree, before, ACTION_UNTRACK, summary))
        }
        CommandStep::Clone { .. } => Err(AppError::invalid(
            "A clone opens the clone dialog; it does not run here.",
        )),
        CommandStep::View { .. } => Err(AppError::invalid(
            "This command opens a view; it changes nothing.",
        )),
    }
}

fn run_action(
    writer: &Writer<'_>,
    worktree: &Path,
    action: &GitAction,
    before: Option<&str>,
) -> Result<OperationResult> {
    match action {
        GitAction::ForcePush { branch, expect } => {
            let request = lease_request(writer, worktree, branch, expect)?;
            crate::lease::push(writer, worktree, &request)
        }
        GitAction::Rebase { .. }
        | GitAction::RebaseContinue { .. }
        | GitAction::RebaseSkip
        | GitAction::PullRebase => Ok(crate::rebase::run(writer, worktree, action)?.result),
        GitAction::Abort if crate::rebase::progress(worktree)?.is_some() => {
            Ok(crate::rebase::run(writer, worktree, action)?.result)
        }
        _ => {
            let done = writer.apply(worktree, action)?;
            let operation = logged(worktree, before, &crate::sync::action_tag(action), &done);
            Ok(OperationResult {
                message: done.message,
                operation,
                reload: done.reload,
                outcome: done.outcome,
            })
        }
    }
}

fn count(files: &[String]) -> String {
    match files {
        [one] => one.trim_start_matches('/').to_owned(),
        many => format!("{} files", many.len()),
    }
}

fn index_result(
    worktree: &Path,
    before: Option<&str>,
    tag: &str,
    message: String,
) -> OperationResult {
    let done = GitActionResult {
        message: message.clone(),
        undo: None,
        outcome: None,
        reload: true,
    };
    OperationResult {
        message,
        operation: logged(worktree, before, tag, &done),
        reload: true,
        outcome: None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Stage,
    Unstage,
}

/// The files a path of `git add` / `git reset` stands for: a changed file itself, every changed
/// file in a folder (`/`: all), like Git's pathspec of a file or folder.
fn expand(worktree: &Path, paths: &[String], side: Side) -> Result<Vec<String>> {
    let files = crate::git::read::working_copy(worktree)?.files;
    let mut out: Vec<String> = Vec::new();
    let mut add = |p: &str| {
        if !out.iter().any(|o| o == p) {
            out.push(p.to_owned());
        }
    };
    for p in paths {
        let mut matched = false;
        for f in &files {
            let relevant = match side {
                Side::Stage => {
                    f.unstaged
                        || f.state == GitFileState::Untracked
                        || f.state == GitFileState::Conflicted
                }
                Side::Unstage => f.staged.is_some(),
            };
            if !relevant {
                continue;
            }
            for path in std::iter::once(&f.path).chain(f.from.iter()) {
                if under(path, p) {
                    add(path);
                    matched = true;
                }
            }
        }
        if !matched {
            let on_disk = worktree.join(p.trim_start_matches('/'));
            if on_disk.is_file() {
                // A file without changes: staging it changes nothing, as in Git.
                continue;
            }
            if !on_disk.exists() && side == Side::Stage {
                return Err(AppError::invalid(format!(
                    "{} matches no file.",
                    p.trim_start_matches('/')
                )));
            }
        }
    }
    if out.is_empty() {
        return Err(AppError::invalid(match side {
            Side::Stage => "Nothing to stage: those files have no changes.",
            Side::Unstage => "Nothing to unstage: nothing of that is staged.",
        }));
    }
    Ok(out)
}

/// `git rm --cached`: takes the paths (files, or everything in a folder) out of the index; the
/// files stay. One operation, journaled by the kit so undo puts the entries back exactly.
fn untrack(worktree: &Path, paths: &[String]) -> Result<String> {
    let rels: Vec<String> = paths
        .iter()
        .map(|p| p.trim_start_matches('/').to_owned())
        .collect();
    let inside = |entry: &BStr| -> bool {
        rels.iter().any(|r| {
            r.is_empty()
                || entry == r.as_bytes().as_bstr()
                || entry.starts_with(format!("{r}/").as_bytes())
        })
    };
    let index_path = |w: &Path| -> Result<gix::index::File> {
        let repo =
            gix::open_opts(w, gix::open::Options::isolated()).map_err(|e| AppError::Git {
                message: format!("cannot open the repository: {e}"),
            })?;
        Ok(repo
            .index_or_empty()
            .map_err(|e| AppError::Git {
                message: format!("cannot read the index: {e}"),
            })?
            .into_owned_or_cloned())
    };
    let found: Vec<String> = {
        let index = index_path(worktree)?;
        let mut names: Vec<String> = index
            .entries()
            .iter()
            .map(|e| e.path(&index))
            .filter(|p| inside(p))
            .map(|p| format!("/{p}"))
            .collect();
        names.dedup();
        names
    };
    for (r, p) in rels.iter().zip(paths) {
        if !found.iter().any(|f| under(f, p)) {
            return Err(AppError::invalid(format!(
                "{} is not tracked: nothing to remove from the index.",
                if r.is_empty() { "." } else { r.as_str() }
            )));
        }
    }
    let summary = format!("Stopped tracking {} (the files stay).", count(&found));
    let change = |_: &tk_git::Repo| -> std::result::Result<(), tk_git_types::GitError> {
        let fail = |e: String| tk_git_types::GitError::Failed(e);
        let mut index = index_path(worktree).map_err(|e| fail(e.to_string()))?;
        index.remove_entries(|_, p, _| inside(p));
        index.remove_tree();
        index
            .write(gix::index::write::Options::default())
            .map_err(|e| fail(format!("cannot write the index: {e}")))
    };
    let repo = crate::git::open(worktree)?;
    if crate::undo::operation_log().is_none() {
        change(&repo)?;
        return Ok(summary);
    }
    crate::undo::record(
        worktree,
        ACTION_UNTRACK,
        &summary,
        None,
        |rec| {
            let (_, entry) = repo.record(ACTION_UNTRACK, &summary, false, change)?;
            rec.step(entry.as_ref())
        },
        |_| summary.clone(),
    )?;
    Ok(summary)
}
