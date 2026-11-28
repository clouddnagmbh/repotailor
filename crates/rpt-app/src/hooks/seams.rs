// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Which hooks `git` runs for which action, with which arguments, stdin and environment, and the
//! two seams `crate::sync::Writer` calls. The order and the arguments were taken from real
//! `git` (`tests/hooks.rs` compares them with marker hooks).

use std::cell::Cell;
use std::path::Path;

use tk_git::Repo;
use tk_git_types::GitPullResult;
use tk_git_types::actions::{GitAction, GitActionResult};

use super::HookName;
use super::engine::{Ctx, Spec, recall_head, remember_head, run, take_skip};
use crate::AppError;

const ZEROS: &str = "0000000000000000000000000000000000000000";

thread_local! {
    static PREPARED: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` with the hooks of its action already done (`Writer::apply` runs them before the
/// operation starts, so a failing hook leaves no operation behind): `before_action` inside `f`
/// does nothing.
pub fn prepared<T>(f: impl FnOnce() -> T) -> T {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            PREPARED.with(|p| p.set(self.0));
        }
    }
    let _reset = Reset(PREPARED.with(|p| p.replace(true)));
    f()
}

fn what(tag: &str) -> &str {
    match tag {
        "commit" => "commit",
        "amend" => "amend",
        "merge" | "pull" => "merge",
        "push" | "publish" | "push-tag" => "push",
        "rewrite" => "rebase",
        other => other,
    }
}

/// Runs a hook that may stop the action: a failed or cancelled one becomes the error.
fn gate(ctx: &Ctx, spec: Spec<'_>) -> Result<(), AppError> {
    let Some(r) = run(ctx, &spec)? else {
        return Ok(());
    };
    if r.succeeded() {
        return Ok(());
    }
    let tail: String = {
        let t = r.output.trim_end();
        let start = t.len().saturating_sub(1500);
        let start = (start..t.len())
            .find(|i| t.is_char_boundary(*i))
            .unwrap_or(t.len());
        t[start..].to_owned()
    };
    let how = if r.cancelled {
        "was cancelled".to_owned()
    } else {
        match r.exit_code {
            Some(c) => format!("failed (exit code {c})"),
            None => "was stopped".to_owned(),
        }
    };
    let shown = if tail.is_empty() {
        String::new()
    } else {
        format!("\n{tail}")
    };
    Err(AppError::Git {
        message: format!(
            "The {} hook {how}, so the {} did not happen. Nothing was changed.{shown}",
            r.name.file(),
            what(&r.action)
        ),
    })
}

fn spec<'a>(name: HookName, tag: &'a str, args: &[&str], env: &[(String, String)]) -> Spec<'a> {
    Spec {
        name,
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        stdin: None,
        env: env.to_vec(),
        action: tag,
    }
}

/// What `git commit` puts in the editor message file, back to the message of the commit
/// (whitespace cleanup: trailing blanks off, blank runs squeezed, no blank edges).
fn cleanup(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() && out.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        out.push(line);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out.join("\n")
}

fn commit_env(ctx: &Ctx) -> Vec<(String, String)> {
    vec![
        ("GIT_INDEX_FILE".into(), ctx.index_file()),
        ("GIT_EDITOR".into(), ":".into()),
    ]
}

/// `prepare-commit-msg` and `commit-msg` around `message`, which `git` keeps in `file` of the
/// git dir meanwhile. Returns the message afterwards (the hooks may have rewritten it).
/// Where the message lives while the hooks run and how `git` names its source.
struct Msg<'a> {
    file: &'a str,
    source: &'a [&'a str],
    /// `git commit` ends the file with a newline, `git merge -m` does not.
    newline: bool,
}

fn message_hooks(
    ctx: &Ctx,
    tag: &str,
    message: &str,
    msg: &Msg<'_>,
    skip: bool,
    env: &[(String, String)],
) -> Result<String, AppError> {
    let Msg {
        file,
        source,
        newline,
    } = *msg;
    let run_commit_msg = !skip && ctx.exists(HookName::CommitMsg);
    if !ctx.exists(HookName::PrepareCommitMsg) && !run_commit_msg {
        return Ok(message.to_owned());
    }
    let path = ctx.git_dir.join(file);
    let shown = if ctx.git_dir == ctx.worktree.join(".git") {
        format!(".git/{file}")
    } else {
        path.to_string_lossy().into_owned()
    };
    let text = if newline {
        format!("{message}\n")
    } else {
        message.to_owned()
    };
    std::fs::write(&path, text)?;
    let mut args = vec![shown.as_str()];
    args.extend_from_slice(source);
    gate(ctx, spec(HookName::PrepareCommitMsg, tag, &args, env))?;
    if run_commit_msg {
        gate(ctx, spec(HookName::CommitMsg, tag, &[shown.as_str()], env))?;
    }
    let after = std::fs::read_to_string(&path)?;
    let after = cleanup(&after);
    if after.is_empty() {
        return Err(AppError::Git {
            message: "The commit message is empty after the hooks ran, so nothing was committed."
                .into(),
        });
    }
    Ok(if after == cleanup(message) {
        message.to_owned()
    } else {
        after
    })
}

/// Seam before every kit step of `crate::sync::Writer`: runs the hooks `git` runs before
/// `action` (`pre-commit`, `prepare-commit-msg`, `commit-msg`, `pre-merge-commit`, `pre-push`).
/// `Some`: the action to run instead (a message `commit-msg` changed). A failing hook is an
/// error and nothing changes. `skip_next` leaves out the skippable ones, once.
pub fn before_action(worktree: &Path, action: &GitAction) -> Result<Option<GitAction>, AppError> {
    if PREPARED.with(Cell::get) {
        return Ok(None);
    }
    let bears = matches!(
        action,
        GitAction::Commit { .. }
            | GitAction::Amend { .. }
            | GitAction::Merge { .. }
            | GitAction::Pull
            | GitAction::Push
            | GitAction::Publish { .. }
            | GitAction::PushTag { .. }
            | GitAction::Switch { .. }
            | GitAction::CreateBranch { .. }
    );
    if !bears {
        return Ok(None);
    }
    let skippable = !matches!(
        action,
        GitAction::Pull | GitAction::Switch { .. } | GitAction::CreateBranch { .. }
    );
    let skip = skippable && take_skip(worktree);
    let ctx = Ctx::open(worktree)?;
    let repo = crate::git::open(worktree)?;
    remember_head(worktree, repo.head_oid()?);
    let tag = crate::sync::action_tag(action);
    match action {
        GitAction::Commit {
            message,
            paths,
            staged,
        } => {
            let env = commit_env(&ctx);
            if !skip {
                gate(&ctx, spec(HookName::PreCommit, &tag, &[], &env))?;
            }
            let new = message_hooks(
                &ctx,
                &tag,
                message,
                &Msg {
                    file: "COMMIT_EDITMSG",
                    source: &["message"],
                    newline: true,
                },
                skip,
                &env,
            )?;
            Ok((new != *message).then(|| GitAction::Commit {
                message: new,
                paths: paths.clone(),
                staged: *staged,
            }))
        }
        GitAction::Amend {
            message,
            paths,
            staged,
        } => {
            let env = commit_env(&ctx);
            if !skip {
                gate(&ctx, spec(HookName::PreCommit, &tag, &[], &env))?;
            }
            let (current, source): (String, &[&str]) = match message {
                Some(m) => (m.clone(), &["message"]),
                None => (head_message(&repo).unwrap_or_default(), &["commit", "HEAD"]),
            };
            let new = message_hooks(
                &ctx,
                &tag,
                &current,
                &Msg {
                    file: "COMMIT_EDITMSG",
                    source,
                    newline: true,
                },
                skip,
                &env,
            )?;
            Ok((new != current).then(|| GitAction::Amend {
                message: Some(new),
                paths: paths.clone(),
                staged: *staged,
            }))
        }
        GitAction::Merge { from } => {
            if !ctx.any(&[
                HookName::PreMergeCommit,
                HookName::PrepareCommitMsg,
                HookName::CommitMsg,
            ]) {
                return Ok(None);
            }
            let plan = repo.plan(action, false)?;
            let Some(preview) = plan.merge.as_ref().filter(|m| {
                plan.blocked.is_none()
                    && !m.fast_forward
                    && m.files.iter().all(|f| f.conflicts.is_empty())
            }) else {
                return Ok(None);
            };
            let _ = preview;
            let env = commit_env(&ctx);
            if !skip {
                gate(&ctx, spec(HookName::PreMergeCommit, &tag, &[], &env))?;
            }
            let into = repo.status().ok().and_then(|s| s.branch);
            let message = match into {
                Some(b) => format!("Merge {from} into {b}"),
                None => format!("Merge {from}"),
            };
            // `git merge` keeps this message in MERGE_MSG; what the hooks make of it cannot
            // change the merge commit the kit writes, but a failing hook stops it.
            message_hooks(
                &ctx,
                &tag,
                &message,
                &Msg {
                    file: "MERGE_MSG",
                    source: &["merge"],
                    newline: false,
                },
                skip,
                &env,
            )?;
            let _ = std::fs::remove_file(ctx.git_dir.join("MERGE_MSG"));
            Ok(None)
        }
        GitAction::Push | GitAction::Publish { .. } | GitAction::PushTag { .. } => {
            if skip || !ctx.exists(HookName::PrePush) {
                return Ok(None);
            }
            let Some((remote, url, stdin)) = push_info(&repo, action) else {
                return Ok(None);
            };
            let mut s = spec(HookName::PrePush, &tag, &[&remote, &url], &[]);
            s.stdin = Some(stdin.into_bytes());
            gate(&ctx, s)?;
            Ok(None)
        }
        _ => Ok(None),
    }
}

fn head_message(repo: &Repo) -> Option<String> {
    let id = repo.head_oid().ok()??;
    repo.commit_info(&id).ok().map(|c| c.message)
}

/// The arguments and stdin `git` gives `pre-push`: the remote's name and URL, and one line
/// `<local ref> <local sha> <remote ref> <remote sha>` for each ref pushed.
fn push_info(repo: &Repo, action: &GitAction) -> Option<(String, String, String)> {
    let sha = |name: &str| repo.rev_parse(name).ok();
    let (remote, local_ref, remote_ref) = match action {
        GitAction::Publish { branch, remote } => (
            remote.clone(),
            format!("refs/heads/{branch}"),
            format!("refs/heads/{branch}"),
        ),
        GitAction::PushTag { name, remote } => (
            remote.clone(),
            format!("refs/tags/{name}"),
            format!("refs/tags/{name}"),
        ),
        _ => {
            let status = repo.status().ok()?;
            let branch = status.branch?;
            let remote = repo
                .config_value(&format!("branch.{branch}.remote"))
                .or_else(|| {
                    status
                        .upstream
                        .as_deref()
                        .and_then(|u| u.split_once('/'))
                        .map(|(r, _)| r.to_owned())
                })?;
            let merge = repo
                .config_value(&format!("branch.{branch}.merge"))
                .unwrap_or_else(|| format!("refs/heads/{branch}"));
            (remote, format!("refs/heads/{branch}"), merge)
        }
    };
    let url = repo
        .config_value(&format!("remote.{remote}.pushurl"))
        .or_else(|| repo.config_value(&format!("remote.{remote}.url")))
        .unwrap_or_else(|| remote.clone());
    let local = sha(&local_ref)?;
    let tracking = remote_ref
        .strip_prefix("refs/heads/")
        .map(|b| format!("refs/remotes/{remote}/{b}"));
    let remote_sha = tracking
        .and_then(|t| sha(&t))
        .unwrap_or_else(|| ZEROS.into());
    if local == remote_sha {
        return None;
    }
    Some((
        remote,
        url,
        format!("{local_ref} {local} {remote_ref} {remote_sha}\n"),
    ))
}

/// Seam after every kit step of `crate::sync::Writer` that went through: the `post-*` hooks
/// (`post-commit`, `post-merge`, `post-checkout`, `post-rewrite`); their exit codes change
/// nothing.
pub fn after_action(worktree: &Path, action: &GitAction, done: &GitActionResult) {
    let _ = after(worktree, action, done);
}

fn after(worktree: &Path, action: &GitAction, done: &GitActionResult) -> Result<(), AppError> {
    let bears = matches!(
        action,
        GitAction::Commit { .. }
            | GitAction::Amend { .. }
            | GitAction::Merge { .. }
            | GitAction::Pull
            | GitAction::Switch { .. }
            | GitAction::CreateBranch { .. }
    );
    if !bears {
        return Ok(());
    }
    let ctx = Ctx::open(worktree)?;
    let tag = crate::sync::action_tag(action);
    let quiet = |name, args: &[&str], stdin: Option<String>, env: &[(String, String)]| {
        let mut s = spec(name, &tag, args, env);
        s.stdin = stdin.map(String::into_bytes);
        let _ = run(&ctx, &s);
    };
    match action {
        GitAction::Commit { .. } | GitAction::Amend { .. } => {
            let env = commit_env(&ctx);
            quiet(HookName::PostCommit, &[], None, &env);
            if matches!(action, GitAction::Amend { .. })
                && let Some(pair) = moved_branch(done)
            {
                post_rewrite(worktree, "amend", &[pair])?;
            }
        }
        GitAction::Merge { .. } | GitAction::Pull => {
            let merged = !matches!(
                done.outcome,
                Some(GitPullResult::UpToDate | GitPullResult::Conflicts { .. })
            );
            if merged {
                quiet(HookName::PostMerge, &["0"], None, &[]);
            }
        }
        GitAction::Switch { .. } | GitAction::CreateBranch { switch: true, .. } => {
            let old = recall_head(worktree);
            let new = crate::git::open(worktree)?.head_oid()?;
            if let (Some(old), Some(new)) = (old, new) {
                post_checkout(worktree, &old, &new, true)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// The branch the action moved, as `(old, new)` ids.
fn moved_branch(done: &GitActionResult) -> Option<(String, String)> {
    done.undo
        .as_ref()?
        .refs
        .iter()
        .find_map(|m| match (&m.before, &m.after) {
            (Some(b), Some(a)) if m.name.starts_with("refs/heads/") && a != b => {
                Some((b.clone(), a.clone()))
            }
            _ => None,
        })
}

/// `post-checkout <old> <new> <1 for a branch checkout, 0 for files>`; for the other strands
/// that check things out (rebase, worktrees). Its exit code changes nothing.
pub fn post_checkout(worktree: &Path, old: &str, new: &str, branch: bool) -> Result<(), AppError> {
    let ctx = Ctx::open(worktree)?;
    let flag = if branch { "1" } else { "0" };
    let _ = run(
        &ctx,
        &spec(HookName::PostCheckout, "switch", &[old, new, flag], &[]),
    )?;
    Ok(())
}

/// `post-rewrite <kind>` (`amend` or `rebase`) with the `old new` pairs on stdin; for amend
/// and for the rebase strand. Its exit code changes nothing.
pub fn post_rewrite(
    worktree: &Path,
    kind: &str,
    pairs: &[(String, String)],
) -> Result<(), AppError> {
    let ctx = Ctx::open(worktree)?;
    let mut s = spec(HookName::PostRewrite, kind, &[kind], &[]);
    s.stdin = Some(
        pairs
            .iter()
            .map(|(o, n)| format!("{o} {n}\n"))
            .collect::<String>()
            .into_bytes(),
    );
    let _ = run(&ctx, &s)?;
    Ok(())
}

/// `pre-rebase <upstream> [<branch>]` before a rebase starts, for the rebase strand; skipped
/// once by `skip_next` is not offered for it (`--no-verify` does not skip it either). A failing
/// hook is an error and nothing has changed.
pub fn pre_rebase(worktree: &Path, upstream: &str, branch: Option<&str>) -> Result<(), AppError> {
    let ctx = Ctx::open(worktree)?;
    let mut args = vec![upstream];
    args.extend(branch);
    gate(&ctx, spec(HookName::PreRebase, "rebase", &args, &[]))
}
