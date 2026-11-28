// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Cleaning up branches: the dry run and the one operation that deletes them.

use std::collections::BTreeSet;
use std::path::Path;

use tk_git_types::actions::{GitAction, GitRefMove};
use tk_git_types::graph::GitGraphQuery;

use super::branches::{exclusive, locals, open, other_tips, report};
use super::{ACTION_CLEANUP, BranchCandidate, CleanupRequest, KeptReason, gx};
use crate::AppError;
use crate::dryrun::DryRun;
use crate::oplog::OperationResult;
use crate::sync::Writer;

fn plural(n: usize) -> String {
    if n == 1 {
        "1 branch".into()
    } else {
        format!("{n} branches")
    }
}

/// The candidates `request` names, in request order; refuses what is not one, with the reason.
fn chosen(worktree: &Path, request: &CleanupRequest) -> Result<Vec<BranchCandidate>, AppError> {
    if request.branches.is_empty() {
        return Err(AppError::invalid("Choose at least one branch to delete."));
    }
    let report = report(worktree, None, crate::timemachine::unix_now())?;
    let mut out: Vec<BranchCandidate> = Vec::new();
    for name in &request.branches {
        if out.iter().any(|c| &c.name == name) {
            continue;
        }
        if let Some(c) = report.candidates.iter().find(|c| &c.name == name) {
            out.push(c.clone());
        } else if let Some(k) = report.kept.iter().find(|k| &k.name == name) {
            return Err(AppError::invalid(match k.why {
                KeptReason::Protected => format!("{name} is protected and is never deleted here."),
                KeptReason::Current => format!("{name} is checked out; switch away first."),
                KeptReason::CheckedOut => {
                    format!("{name} is checked out in another working tree.")
                }
            }));
        } else {
            return Err(AppError::invalid(format!(
                "{name} is not a branch that needs cleaning up."
            )));
        }
    }
    Ok(out)
}

pub fn plan(worktree: &Path, request: &CleanupRequest) -> Result<DryRun, AppError> {
    let picked = chosen(worktree, request)?;
    let repo = open(worktree)?;
    let skip: BTreeSet<String> = picked
        .iter()
        .map(|c| format!("refs/heads/{}", c.name))
        .collect();
    let refs: Vec<GitRefMove> = picked
        .iter()
        .map(|c| GitRefMove {
            name: format!("refs/heads/{}", c.name),
            before: Some(c.tip.clone()),
            after: None,
        })
        .collect();
    // The graph as it will be: what the remaining refs reach, without the deleted names.
    let remaining: Vec<String> = repo
        .references()
        .map_err(gx)?
        .all()
        .map_err(gx)?
        .filter_map(Result::ok)
        .map(|r| r.name().as_bstr().to_string())
        .filter(|n| {
            !skip.contains(n)
                && !n.starts_with("refs/repotailor/")
                && !n.starts_with("refs/requesttailor/")
        })
        .collect();
    let mut graph = crate::git::read::graph(
        worktree,
        &GitGraphQuery {
            skip: 0,
            limit: 50,
            refs: Some(remaining),
        },
    )?;
    graph.refs.retain(|r| !skip.contains(&r.full));
    for c in &mut graph.commits {
        c.refs.retain(|r| !skip.contains(r));
    }
    let tips: Vec<gix::ObjectId> = locals(&repo)?
        .into_iter()
        .filter(|l| skip.contains(&format!("refs/heads/{}", l.name)))
        .map(|l| l.tip)
        .collect();
    let left_behind = exclusive(&repo, &tips, &other_tips(&repo, &skip)?)?
        .into_iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>();
    let mut warnings = Vec::new();
    for c in &picked {
        if c.unique_commits > 0 {
            warnings.push(format!(
                "{} has {} on no other branch; the backup keeps {} for Undo.",
                c.name,
                if c.unique_commits == 1 {
                    "1 commit".to_owned()
                } else {
                    format!("{} commits", c.unique_commits)
                },
                if c.unique_commits == 1 { "it" } else { "them" },
            ));
        }
    }
    Ok(DryRun {
        id: String::new(),
        summary: format!(
            "Deletes {} ({}). Nothing else changes; Undo brings every one back at its tip.",
            plural(picked.len()),
            picked
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        plan: None,
        refs,
        graph,
        left_behind,
        files: Vec::new(),
        conflicts: Vec::new(),
        warnings,
        blocked: None,
        exact: true,
    })
}

pub fn run(
    writer: &Writer<'_>,
    worktree: &Path,
    request: &CleanupRequest,
) -> Result<OperationResult, AppError> {
    if crate::undo::operation_log().is_none() {
        return Err(AppError::unsupported(
            "There is no operation log, so this action would have no undo.",
        ));
    }
    let picked = chosen(worktree, request)?;
    let summary = format!("Delete {}", plural(picked.len()));
    let (_, op) = crate::undo::record(
        worktree,
        ACTION_CLEANUP,
        &summary,
        None,
        |rec| {
            for c in &picked {
                // `force`: the branch may hold commits no other branch has; the backup ref and
                // the snapshot keep them, and the plan above said so.
                let done = writer.apply_unhooked(
                    worktree,
                    &GitAction::DeleteBranch {
                        name: c.name.clone(),
                        force: true,
                    },
                )?;
                rec.step(done.undo.as_ref())?;
            }
            Ok(())
        },
        |()| format!("Deleted {}", plural(picked.len())),
    )?;
    let operation = op.ok_or_else(|| AppError::unsupported("the operation was not logged"))?;
    Ok(OperationResult {
        message: format!("Deleted {}.", plural(picked.len())),
        operation,
        reload: true,
        outcome: None,
    })
}
