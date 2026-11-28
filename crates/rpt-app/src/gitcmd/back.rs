// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The other way round: the Git command line(s) for a [`GitAction`] ("every action shows its
//! command"). [`command_for`] knows only the action; [`annotate`] also reads the kit's plan
//! (which ref is created, what is in progress) where the action alone leaves it open.

use tk_git_types::actions::{GitAction, GitPlan, GitResetMode};

use super::shell::join;

fn line(words: &[&str]) -> String {
    let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    join(&words)
}

fn with(mut base: Vec<String>, more: &[String]) -> Vec<String> {
    base.extend(more.iter().cloned());
    base
}

fn words(ws: &[&str]) -> Vec<String> {
    ws.iter().map(|w| (*w).to_owned()).collect()
}

/// Paths as Git takes them from the repository root (no leading `/`; the root is `.`).
fn git_paths(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .map(|p| match p.trim_start_matches('/') {
            "" => ".".to_owned(),
            rel => rel.to_owned(),
        })
        .collect()
}

/// Looks like a commit id or a revision expression (not a branch name).
fn is_commitish(target: &str) -> bool {
    let hex = target.len() >= 7 && target.chars().all(|c| c.is_ascii_hexdigit());
    hex || target.contains(['~', '^', '@', ':'])
}

fn stash_ref(index: u32) -> String {
    format!("stash@{{{index}}}")
}

/// The Git command line(s) that do what `action` does. Every variant is matched (a new kit
/// action must be added here). An action without a Git counterpart answers with one comment
/// line (`# …`) that says so.
pub fn command_for(action: &GitAction) -> Vec<String> {
    use GitAction as A;
    let one = |ws: Vec<String>| vec![join(&ws)];
    match action {
        A::CreateBranch {
            name,
            start,
            switch,
        } => {
            let mut ws = if *switch {
                words(&["git", "switch", "-c", name])
            } else {
                words(&["git", "branch", name])
            };
            if start != "HEAD" {
                ws.push(start.clone());
            }
            one(ws)
        }
        A::Switch { target } => {
            if is_commitish(target) {
                vec![line(&["git", "switch", "--detach", target])]
            } else {
                vec![line(&["git", "switch", target])]
            }
        }
        A::RenameBranch { from, to } => vec![line(&["git", "branch", "-m", from, to])],
        A::DeleteBranch { name, force } => {
            vec![line(&[
                "git",
                "branch",
                if *force { "-D" } else { "-d" },
                name,
            ])]
        }
        A::Merge { from } => vec![line(&["git", "merge", from])],
        A::Pull => vec![line(&["git", "pull", "--no-rebase"])],
        A::Push => vec![line(&["git", "push"])],
        A::Publish { branch, remote } => vec![line(&["git", "push", "-u", remote, branch])],
        A::Fetch { remote } => match remote {
            Some(r) => vec![line(&["git", "fetch", r])],
            None => vec![line(&["git", "fetch"])],
        },
        A::AddRemote { name, url } => vec![line(&["git", "remote", "add", name, url])],
        A::RemoveRemote { name } => vec![line(&["git", "remote", "remove", name])],
        A::RenameRemote { from, to } => vec![line(&["git", "remote", "rename", from, to])],
        A::SetRemoteUrl { name, url } => vec![line(&["git", "remote", "set-url", name, url])],
        A::Stash { message, paths } => {
            let mut ws = words(&["git", "stash", "push", "-u"]);
            if let Some(m) = message {
                ws.extend(words(&["-m", m]));
            }
            if !paths.is_empty() {
                ws.push("--".into());
                ws.extend(git_paths(paths));
            }
            one(ws)
        }
        A::Unstash { index, keep } => {
            let verb = if *keep { "apply" } else { "pop" };
            let mut ws = words(&["git", "stash", verb]);
            if *index != 0 {
                ws.push(stash_ref(*index));
            }
            one(ws)
        }
        A::DropStash { index } => {
            let mut ws = words(&["git", "stash", "drop"]);
            if *index != 0 {
                ws.push(stash_ref(*index));
            }
            one(ws)
        }
        A::Revert { commit } => vec![line(&["git", "revert", "--no-edit", commit])],
        A::CherryPick { commit } => vec![line(&["git", "cherry-pick", commit])],
        A::Reset { target, mode } => {
            let m = match mode {
                GitResetMode::KeepChanges => "--mixed",
                GitResetMode::Discard => "--hard",
            };
            vec![line(&["git", "reset", m, target])]
        }
        A::Discard { paths } => {
            let paths = if paths.is_empty() {
                vec![".".to_owned()]
            } else {
                git_paths(paths)
            };
            one(with(
                words(&[
                    "git",
                    "restore",
                    "--source=HEAD",
                    "--staged",
                    "--worktree",
                    "--",
                ]),
                &paths,
            ))
        }
        A::CreateTag {
            name,
            target,
            message,
        } => {
            let mut ws = words(&["git", "tag"]);
            if let Some(m) = message {
                ws.extend(words(&["-a", "-m", m]));
            }
            ws.push(name.clone());
            if target != "HEAD" {
                ws.push(target.clone());
            }
            one(ws)
        }
        A::DeleteTag { name } => vec![line(&["git", "tag", "-d", name])],
        A::PushTag { name, remote } => vec![line(&["git", "push", remote, "tag", name])],
        A::Amend {
            message,
            paths,
            staged,
        } => {
            let mut ws = words(&["git", "commit", "--amend"]);
            match message {
                Some(m) => ws.extend(words(&["-m", m])),
                None => ws.push("--no-edit".into()),
            }
            if !*staged && paths.is_empty() {
                ws.push("--only".into());
            }
            if !paths.is_empty() {
                ws.push("--".into());
                ws.extend(git_paths(paths));
            }
            one(ws)
        }
        A::Abort => vec![line(&["git", "merge", "--abort"])],
        A::RestoreBranch { name, target } => vec![line(&["git", "branch", "-f", name, target])],
        A::RestoreFiles { rev, paths } => {
            // The working files only (the kit leaves the index as it is).
            let source = format!("--source={rev}");
            one(with(
                words(&["git", "restore", &source, "--"]),
                &git_paths(paths),
            ))
        }
        A::Rewrite {
            branch, summary, ..
        } => vec![format!(
            "# No single Git command: RepoTailor's history editor rewrites {branch} ({summary}); in Git that is git rebase -i."
        )],
        A::Commit {
            message,
            paths,
            staged,
        } => {
            let mut ws = words(&["git", "commit", "-m", message]);
            if !*staged || !paths.is_empty() {
                ws.push("--".into());
                ws.extend(git_paths(paths));
            }
            one(ws)
        }
        A::Rebase {
            branch,
            onto,
            upstream,
            steps,
            autosquash,
            ..
        } => {
            let mut ws = words(&["git", "rebase"]);
            if !steps.is_empty() {
                ws.push("-i".into());
            }
            if *autosquash {
                ws.push("--autosquash".into());
            }
            match upstream {
                Some(u) => ws.extend(words(&["--onto", onto, u])),
                None => ws.push(onto.clone()),
            }
            if let Some(b) = branch {
                ws.push(b.clone());
            }
            let mut out = vec![join(&ws)];
            if !steps.is_empty() {
                out.push("# with the todo list from RepoTailor's rebase editor".into());
            }
            out
        }
        A::RebaseContinue { .. } => vec![line(&["git", "rebase", "--continue"])],
        A::RebaseSkip => vec![line(&["git", "rebase", "--skip"])],
        A::PullRebase => vec![line(&["git", "pull", "--rebase"])],
        A::ForcePush { branch, expect } => {
            let mut ws = words(&["git", "push"]);
            match (branch, expect.is_empty()) {
                (Some(b), false) => ws.push(format!("--force-with-lease={b}:{expect}")),
                _ => ws.push("--force-with-lease".into()),
            }
            ws.push("--force-if-includes".into());
            if let Some(b) = branch {
                ws.extend(words(&["origin", b]));
            }
            one(ws)
        }
    }
}

/// Seam in `crate::sync::Writer::plan`: sets `GitPlan.command` from [`command_for`], refined
/// by what the plan knows (the branch a switch creates, what an abort stops, the remote of a
/// force push).
pub fn annotate(action: &GitAction, plan: &mut GitPlan) {
    let mut lines = command_for(action);
    match action {
        GitAction::Switch { target } => {
            let creates = plan
                .refs
                .iter()
                .any(|m| m.name.starts_with("refs/heads/") && m.before.is_none());
            let detached = plan
                .warnings
                .iter()
                .any(|w| w.ends_with("is not a branch."));
            if creates {
                lines = vec![line(&["git", "switch", "--track", target])];
            } else if detached {
                lines = vec![line(&["git", "switch", "--detach", target])];
            } else if let Some(s) = plan.steps.first()
                && let Some(rest) = s.strip_prefix("Switches to your branch ")
                && let Some((name, _)) = rest.split_once(' ')
            {
                lines = vec![line(&["git", "switch", name])];
            }
        }
        GitAction::Abort => {
            let step = plan.steps.first().map(String::as_str).unwrap_or_default();
            let sub = ["rebase", "cherry-pick", "revert"]
                .into_iter()
                .find(|s| step.starts_with(&format!("Stops the {s}")))
                .unwrap_or("merge");
            lines = vec![line(&["git", sub, "--abort"])];
        }
        GitAction::ForcePush {
            branch: Some(b), ..
        } => {
            if let Some(remote) = plan.refs.iter().find_map(|m| {
                m.name
                    .strip_prefix("refs/remotes/")
                    .and_then(|r| r.strip_suffix(&format!("/{b}")))
            }) && remote != "origin"
            {
                lines = lines
                    .into_iter()
                    .map(|l| l.replace(&format!(" origin {b}"), &format!(" {remote} {b}")))
                    .collect();
            }
        }
        _ => {}
    }
    plan.command = lines;
}
