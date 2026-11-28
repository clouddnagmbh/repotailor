// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand A, gate points A-1, A-2, A-4 and A-5: pasted Git commands are split like
//! `sh` and never run in a shell; every form of `SUPPORTED` becomes its step and every option is
//! explained; every run is one operation with a snapshot before and an undo, rewriting forms
//! are planned as a dry run, `push --force` is refused; `command_for` knows every action and
//! `parse(command_for(a)) == a`; `Writer::plan` fills `GitPlan.command`. Real `git` builds the
//! fixtures and is the witness.

mod undo_support;

use std::path::{Path, PathBuf};

use rpt_app::dryrun::{DryRuns, GitDryRun, PlainRepos};
use rpt_app::gitcmd::{
    self, CommandKind, CommandParse, CommandStep, CommandView, ParsedCommand, SUPPORTED, Val,
};
use rpt_app::sync::Writer;
use serde_json::json;
use tk_git::NoCredentials;
use tk_git_types::actions::{GitAction, GitResetMode};
use undo_support::*;

fn writer() -> Writer<'static> {
    log();
    Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    }
}

fn parse(text: &str) -> CommandParse {
    gitcmd::parse(None, text).unwrap()
}

fn one(text: &str) -> ParsedCommand {
    let p = parse(text);
    assert_eq!(p.commands.len(), 1, "{text}: {:?}", p.commands);
    p.commands.into_iter().next().unwrap()
}

fn one_in(dir: &Path, text: &str) -> ParsedCommand {
    let p = gitcmd::parse(Some(dir), text).unwrap();
    assert_eq!(p.commands.len(), 1, "{text}: {:?}", p.commands);
    p.commands.into_iter().next().unwrap()
}

fn action(c: &ParsedCommand) -> GitAction {
    match &c.step {
        Some(CommandStep::Action { action }) => action.clone(),
        other => panic!("{:?}: no action but {other:?}", c.argv),
    }
}

fn refused(text: &str) -> String {
    let c = one(text);
    assert_eq!(c.kind, CommandKind::Unsupported, "{text}: {c:?}");
    assert!(c.step.is_none(), "{text}");
    c.reason.unwrap_or_else(|| panic!("{text}: no reason"))
}

/// A repository: `main` with two commits, `feature` with one more, tag `v1`, a bare remote
/// `origin` that has `main`, and the identity Ada in the local configuration.
struct Repo {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    dir: PathBuf,
}

fn repo() -> Repo {
    let tmp = tempfile::tempdir().unwrap();
    let root = tk_git::canonical(tmp.path()).unwrap();
    let dir = root.join("work");
    std::fs::create_dir_all(&dir).unwrap();
    git(&root, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    write(&dir, "a.txt", "one\n");
    write(&dir, "b.txt", "bee\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    write(&dir, "a.txt", "one\ntwo\n");
    git(&dir, &["commit", "-q", "-am", "second"]);
    git(&dir, &["tag", "v1"]);
    git(
        &dir,
        &[
            "remote",
            "add",
            "origin",
            &root.join("remote.git").to_string_lossy(),
        ],
    );
    git(&dir, &["push", "-q", "-u", "origin", "main"]);
    git(&dir, &["switch", "-q", "-c", "feature"]);
    write(&dir, "f.txt", "feature\n");
    git(&dir, &["add", "f.txt"]);
    git(&dir, &["commit", "-q", "-m", "feature work"]);
    git(&dir, &["switch", "-q", "main"]);
    Repo {
        _tmp: tmp,
        root,
        dir,
    }
}

// ---- A-1 -------------------------------------------------------------------------------------

#[test]
fn a1_pasted_text_splits_like_sh_and_never_runs() {
    // Quotes, backslash, comments.
    let c = one(r#"git commit -m 'it'"'"'s done'"#);
    assert_eq!(c.argv, ["git", "commit", "-m", "it's done"]);
    let c = one(r#"git commit -m "say \"hi\" for \$5 \\ now""#);
    assert_eq!(c.argv[3], r#"say "hi" for $5 \ now"#);
    let c = one(r"git add my\ file.txt");
    assert_eq!(
        c.step,
        Some(CommandStep::Stage {
            paths: vec!["/my file.txt".into()]
        })
    );
    let c = one("git status   # what changed");
    assert_eq!(c.argv, ["git", "status"]);
    assert!(parse("# only a comment\n\n").commands.is_empty());
    let c = one("git commit -m 'a # b'");
    assert_eq!(c.argv[3], "a # b");
    let c = one("git commit -m \"line one\nline two\"");
    assert_eq!(c.argv[3], "line one\nline two");
    let c = one("git commit \\\n  -m x");
    assert_eq!(c.argv, ["git", "commit", "-m", "x"]);
    let c = one("$ git status");
    assert_eq!(c.argv, ["git", "status"]);

    // Lines, `&&` and `;` are several commands, each its own.
    let p = parse("git status\ngit log && git diff; git show HEAD");
    let argvs: Vec<_> = p.commands.iter().map(|c| c.argv.join(" ")).collect();
    assert_eq!(
        argvs,
        ["git status", "git log", "git diff", "git show HEAD"]
    );
    assert!(p.commands.iter().all(|c| c.kind == CommandKind::Read));

    // Refused, each with its reason.
    for (text, says) in [
        ("git log --oneline | head", "Pipes"),
        ("git status || echo no", "||"),
        ("git push &", "background"),
        ("git log > log.txt", "Redirections"),
        ("git log 2>&1", "Redirections"),
        ("git apply < fix.patch", "Redirections"),
        (
            "git checkout $(git rev-parse HEAD~1)",
            "Command substitution",
        ),
        (
            "git checkout `git rev-parse HEAD~1`",
            "Command substitution",
        ),
        ("git commit -m \"$(date)\"", "Command substitution"),
        ("git checkout $BRANCH", "variables"),
        ("git commit -m \"on $USER\"", "variables"),
        ("git add *.js", "Wildcards"),
        ("git clone x ~/code/x", "home folder"),
        ("git commit -m 'unclosed", "quote is not closed"),
        ("(git status)", "Subshells"),
    ] {
        let p = parse(text);
        let c = &p.commands[0];
        assert_ne!(c.kind, CommandKind::Write, "{text}");
        assert!(c.step.is_none(), "{text}");
        let reason = c.reason.as_deref().unwrap_or_default();
        assert!(reason.contains(says), "{text}: {reason}");
    }
    // The words before a pipe are kept (the UI shows what was meant).
    assert_eq!(
        parse("git log --oneline | head").commands[0].argv,
        ["git", "log", "--oneline"]
    );
    assert!(refused("git -C ../other status").contains("-C"));
    assert!(refused("git -c user.name=Eve commit -m x").contains("-c"));
    assert!(refused("git --git-dir=/x status").contains("another repository"));
    assert!(refused("git co main").contains("alias"));
    assert!(refused("git bisect start").contains("terminal"));
    let other = one("npm install");
    assert_eq!(other.kind, CommandKind::NotGit);
    assert!(other.reason.unwrap().contains("Only git commands"));
    assert_eq!(one("rm -rf /").kind, CommandKind::NotGit);
    assert!(gitcmd::parse(None, &"x".repeat(gitcmd::MAX_INPUT + 1)).is_err());

    // An alias of the repository is named as such.
    let r = repo();
    git(&r.dir, &["config", "alias.co", "checkout"]);
    let c = one_in(&r.dir, "git co main");
    assert!(c.reason.unwrap().contains("your alias for \"checkout\""));

    // Nothing is ever run: parsing every kind of text leaves the repository byte for byte as it
    // was, and no file appears.
    let before = witness(&r.dir);
    let marker = r.root.join("ran");
    for text in [
        format!("git status; touch {}", marker.display()),
        format!("git log && echo x > {}", marker.display()),
        format!("git checkout $(touch {})", marker.display()),
        "git reset --hard HEAD~1\ngit branch -D feature\ngit push --force".to_owned(),
        "git commit -am wip && git rebase main".to_owned(),
    ] {
        gitcmd::parse(Some(&r.dir), &text).unwrap();
    }
    assert!(!marker.exists());
    assert_eq!(witness(&r.dir), before, "parsing changed the repository");
}

// ---- A-2 -------------------------------------------------------------------------------------

fn step(v: serde_json::Value) -> CommandStep {
    serde_json::from_value(v).unwrap()
}

fn act(v: serde_json::Value) -> CommandStep {
    step(json!({ "step": "action", "action": v }))
}

#[test]
fn a2_every_supported_form_has_a_step_and_explained_options() {
    let view = |v: serde_json::Value| step(json!({ "step": "view", "view": v }));
    let cases: Vec<(&str, CommandStep)> = vec![
        (
            "git switch feature",
            act(json!({"action": "switch", "target": "feature"})),
        ),
        (
            "git switch -c new",
            act(json!({"action": "create-branch", "name": "new", "start": "HEAD", "switch": true})),
        ),
        (
            "git switch -c new main",
            act(json!({"action": "create-branch", "name": "new", "start": "main", "switch": true})),
        ),
        (
            "git switch --create=new main",
            act(json!({"action": "create-branch", "name": "new", "start": "main", "switch": true})),
        ),
        (
            "git switch --detach v1",
            act(json!({"action": "switch", "target": "v1"})),
        ),
        (
            "git switch -t origin/topic",
            act(json!({"action": "switch", "target": "origin/topic"})),
        ),
        (
            "git switch -q main",
            act(json!({"action": "switch", "target": "main"})),
        ),
        (
            "git checkout feature",
            act(json!({"action": "switch", "target": "feature"})),
        ),
        (
            "git checkout -b new",
            act(json!({"action": "create-branch", "name": "new", "start": "HEAD", "switch": true})),
        ),
        (
            "git checkout -bnew v1",
            act(json!({"action": "create-branch", "name": "new", "start": "v1", "switch": true})),
        ),
        (
            "git checkout --detach main",
            act(json!({"action": "switch", "target": "main"})),
        ),
        (
            "git checkout --track origin/topic",
            act(json!({"action": "switch", "target": "origin/topic"})),
        ),
        (
            "git checkout -- a.txt",
            act(json!({"action": "discard", "paths": ["/a.txt"]})),
        ),
        (
            "git checkout HEAD~1 -- a.txt src",
            act(json!({"action": "restore-files", "rev": "HEAD~1", "paths": ["/a.txt", "/src"]})),
        ),
        ("git branch", view(json!({"view": "graph"}))),
        ("git branch -a", view(json!({"view": "graph"}))),
        ("git branch -r", view(json!({"view": "graph"}))),
        ("git branch --list", view(json!({"view": "graph"}))),
        ("git branch -vv", view(json!({"view": "graph"}))),
        ("git branch --show-current", view(json!({"view": "graph"}))),
        (
            "git branch topic",
            act(
                json!({"action": "create-branch", "name": "topic", "start": "HEAD", "switch": false}),
            ),
        ),
        (
            "git branch topic v1",
            act(
                json!({"action": "create-branch", "name": "topic", "start": "v1", "switch": false}),
            ),
        ),
        (
            "git branch -d topic",
            act(json!({"action": "delete-branch", "name": "topic", "force": false})),
        ),
        (
            "git branch -D topic",
            act(json!({"action": "delete-branch", "name": "topic", "force": true})),
        ),
        (
            "git branch -d -f topic",
            act(json!({"action": "delete-branch", "name": "topic", "force": true})),
        ),
        (
            "git branch --delete topic",
            act(json!({"action": "delete-branch", "name": "topic", "force": false})),
        ),
        (
            "git branch -m old new",
            act(json!({"action": "rename-branch", "from": "old", "to": "new"})),
        ),
        (
            "git branch -f topic v1",
            act(json!({"action": "restore-branch", "name": "topic", "target": "v1"})),
        ),
        (
            "git merge feature",
            act(json!({"action": "merge", "from": "feature"})),
        ),
        (
            "git merge --no-edit --ff feature",
            act(json!({"action": "merge", "from": "feature"})),
        ),
        ("git merge --abort", act(json!({"action": "abort"}))),
        ("git pull", act(json!({"action": "pull"}))),
        ("git pull --no-rebase", act(json!({"action": "pull"}))),
        ("git pull --ff", act(json!({"action": "pull"}))),
        ("git pull --rebase", act(json!({"action": "pull-rebase"}))),
        ("git pull -r", act(json!({"action": "pull-rebase"}))),
        ("git push", act(json!({"action": "push"}))),
        (
            "git push -u origin topic",
            act(json!({"action": "publish", "branch": "topic", "remote": "origin"})),
        ),
        (
            "git push --set-upstream origin topic",
            act(json!({"action": "publish", "branch": "topic", "remote": "origin"})),
        ),
        (
            "git push origin tag v1",
            act(json!({"action": "push-tag", "name": "v1", "remote": "origin"})),
        ),
        (
            "git push --force-with-lease",
            act(json!({"action": "force-push", "expect": ""})),
        ),
        (
            "git push --force-with-lease=topic:abc1234 --force-if-includes origin topic",
            act(json!({"action": "force-push", "branch": "topic", "expect": "abc1234"})),
        ),
        ("git fetch", act(json!({"action": "fetch"}))),
        (
            "git fetch origin",
            act(json!({"action": "fetch", "remote": "origin"})),
        ),
        (
            "git fetch --all --prune --tags",
            act(json!({"action": "fetch"})),
        ),
        ("git remote", view(json!({"view": "graph"}))),
        ("git remote -v", view(json!({"view": "graph"}))),
        (
            "git remote add up https://example.org/x.git",
            act(json!({"action": "add-remote", "name": "up", "url": "https://example.org/x.git"})),
        ),
        (
            "git remote remove up",
            act(json!({"action": "remove-remote", "name": "up"})),
        ),
        (
            "git remote rm up",
            act(json!({"action": "remove-remote", "name": "up"})),
        ),
        (
            "git remote rename up down",
            act(json!({"action": "rename-remote", "from": "up", "to": "down"})),
        ),
        (
            "git remote set-url up https://example.org/y.git",
            act(
                json!({"action": "set-remote-url", "name": "up", "url": "https://example.org/y.git"}),
            ),
        ),
        ("git stash", act(json!({"action": "stash"}))),
        ("git stash -u", act(json!({"action": "stash"}))),
        (
            "git stash push -m 'half done'",
            act(json!({"action": "stash", "message": "half done"})),
        ),
        (
            "git stash push --include-untracked -- a.txt",
            act(json!({"action": "stash", "paths": ["/a.txt"]})),
        ),
        (
            "git stash save half done",
            act(json!({"action": "stash", "message": "half done"})),
        ),
        (
            "git stash pop",
            act(json!({"action": "unstash", "index": 0, "keep": false})),
        ),
        (
            "git stash pop stash@{2}",
            act(json!({"action": "unstash", "index": 2, "keep": false})),
        ),
        (
            "git stash apply 1",
            act(json!({"action": "unstash", "index": 1, "keep": true})),
        ),
        (
            "git stash drop",
            act(json!({"action": "drop-stash", "index": 0})),
        ),
        ("git stash list", view(json!({"view": "graph"}))),
        (
            "git stash show stash@{1}",
            view(json!({"view": "commit", "rev": "stash@{1}"})),
        ),
        (
            "git revert HEAD",
            act(json!({"action": "revert", "commit": "HEAD"})),
        ),
        (
            "git revert --no-edit abc1234",
            act(json!({"action": "revert", "commit": "abc1234"})),
        ),
        ("git revert --abort", act(json!({"action": "abort"}))),
        (
            "git cherry-pick feature",
            act(json!({"action": "cherry-pick", "commit": "feature"})),
        ),
        ("git cherry-pick --abort", act(json!({"action": "abort"}))),
        (
            "git reset --hard HEAD~1",
            act(json!({"action": "reset", "target": "HEAD~1", "mode": "discard"})),
        ),
        (
            "git reset --hard",
            act(json!({"action": "reset", "target": "HEAD", "mode": "discard"})),
        ),
        (
            "git reset HEAD~1",
            act(json!({"action": "reset", "target": "HEAD~1", "mode": "keep-changes"})),
        ),
        (
            "git reset --mixed HEAD~1",
            act(json!({"action": "reset", "target": "HEAD~1", "mode": "keep-changes"})),
        ),
        (
            "git reset --soft HEAD~1",
            act(json!({"action": "reset", "target": "HEAD~1", "mode": "keep-changes"})),
        ),
        (
            "git reset -q HEAD~2",
            act(json!({"action": "reset", "target": "HEAD~2", "mode": "keep-changes"})),
        ),
        (
            "git reset",
            step(json!({"step": "unstage", "paths": ["/"]})),
        ),
        (
            "git reset HEAD a.txt",
            step(json!({"step": "unstage", "paths": ["/a.txt"]})),
        ),
        (
            "git reset -- a.txt b.txt",
            step(json!({"step": "unstage", "paths": ["/a.txt", "/b.txt"]})),
        ),
        (
            "git restore a.txt",
            act(json!({"action": "discard", "paths": ["/a.txt"]})),
        ),
        (
            "git restore .",
            act(json!({"action": "discard", "paths": []})),
        ),
        (
            "git restore -W ./src/../a.txt",
            act(json!({"action": "discard", "paths": ["/a.txt"]})),
        ),
        (
            "git restore --staged a.txt",
            step(json!({"step": "unstage", "paths": ["/a.txt"]})),
        ),
        (
            "git restore -S -- a.txt",
            step(json!({"step": "unstage", "paths": ["/a.txt"]})),
        ),
        (
            "git restore --source=HEAD~1 a.txt",
            act(json!({"action": "restore-files", "rev": "HEAD~1", "paths": ["/a.txt"]})),
        ),
        (
            "git restore -s v1 --staged --worktree a.txt",
            act(json!({"action": "restore-files", "rev": "v1", "paths": ["/a.txt"]})),
        ),
        ("git tag", view(json!({"view": "graph"}))),
        ("git tag -l", view(json!({"view": "graph"}))),
        ("git tag -n", view(json!({"view": "graph"}))),
        (
            "git tag v2",
            act(json!({"action": "create-tag", "name": "v2", "target": "HEAD"})),
        ),
        (
            "git tag v2 main",
            act(json!({"action": "create-tag", "name": "v2", "target": "main"})),
        ),
        (
            "git tag -a v2 -m 'Release 2'",
            act(
                json!({"action": "create-tag", "name": "v2", "target": "HEAD", "message": "Release 2"}),
            ),
        ),
        (
            "git tag --annotate --message=R2 v2",
            act(json!({"action": "create-tag", "name": "v2", "target": "HEAD", "message": "R2"})),
        ),
        (
            "git tag -d v1",
            act(json!({"action": "delete-tag", "name": "v1"})),
        ),
        (
            "git commit -m 'Add login'",
            act(json!({"action": "commit", "message": "Add login", "staged": true})),
        ),
        (
            "git commit -m Subject -m Body",
            act(json!({"action": "commit", "message": "Subject\n\nBody", "staged": true})),
        ),
        (
            "git commit -q -v --message=x",
            act(json!({"action": "commit", "message": "x", "staged": true})),
        ),
        (
            "git commit -m x -- a.txt",
            act(json!({"action": "commit", "message": "x", "paths": ["/a.txt"], "staged": false})),
        ),
        (
            "git commit -o -m x a.txt",
            act(json!({"action": "commit", "message": "x", "paths": ["/a.txt"], "staged": false})),
        ),
        (
            "git commit --amend --no-edit",
            act(json!({"action": "amend", "staged": true})),
        ),
        (
            "git commit --amend -m new",
            act(json!({"action": "amend", "message": "new", "staged": true})),
        ),
        (
            "git commit --amend --only -m new",
            act(json!({"action": "amend", "message": "new", "staged": false})),
        ),
        (
            "git commit --amend --no-edit -- a.txt",
            act(json!({"action": "amend", "paths": ["/a.txt"], "staged": false})),
        ),
        (
            "git rebase main",
            act(json!({"action": "rebase", "onto": "main"})),
        ),
        (
            "git rebase main topic",
            act(json!({"action": "rebase", "onto": "main", "branch": "topic"})),
        ),
        (
            "git rebase --onto main v1 topic",
            act(json!({"action": "rebase", "onto": "main", "upstream": "v1", "branch": "topic"})),
        ),
        (
            "git rebase --autosquash -m main",
            act(json!({"action": "rebase", "onto": "main", "autosquash": true})),
        ),
        (
            "git rebase --no-autosquash main",
            act(json!({"action": "rebase", "onto": "main"})),
        ),
        (
            "git rebase -i main",
            view(json!({"view": "rebase-editor", "onto": "main"})),
        ),
        (
            "git rebase --continue",
            act(json!({"action": "rebase-continue"})),
        ),
        ("git rebase --skip", act(json!({"action": "rebase-skip"}))),
        ("git rebase --abort", act(json!({"action": "abort"}))),
        (
            "git add a.txt src/b.txt",
            step(json!({"step": "stage", "paths": ["/a.txt", "/src/b.txt"]})),
        ),
        ("git add .", step(json!({"step": "stage", "paths": ["/"]}))),
        ("git add -A", step(json!({"step": "stage", "paths": ["/"]}))),
        (
            "git add --all -v -- src",
            step(json!({"step": "stage", "paths": ["/src"]})),
        ),
        (
            "git rm --cached a.txt",
            step(json!({"step": "untrack", "paths": ["/a.txt"]})),
        ),
        (
            "git rm -r --cached build",
            step(json!({"step": "untrack", "paths": ["/build"]})),
        ),
        (
            "git clone https://github.com/acme/app.git",
            step(json!({"step": "clone", "request": {"url": "https://github.com/acme/app.git"}})),
        ),
        (
            "git clone -b dev https://github.com/acme/app.git app2",
            step(
                json!({"step": "clone", "request": {"url": "https://github.com/acme/app.git", "name": "app2", "branch": "dev"}}),
            ),
        ),
        ("git log", view(json!({"view": "graph"}))),
        (
            "git log --oneline --graph --all --decorate -5 main",
            view(json!({"view": "graph", "rev": "main"})),
        ),
        (
            "git log -n 3 --stat -p --reverse --author=Ada --since=2.weeks --pretty=oneline --abbrev-commit --first-parent --no-merges",
            view(json!({"view": "graph"})),
        ),
        ("git status", view(json!({"view": "changes"}))),
        ("git status -sb", view(json!({"view": "changes"}))),
        (
            "git status --porcelain=v2 -u -v",
            view(json!({"view": "changes"})),
        ),
        ("git diff", view(json!({"view": "changes"}))),
        (
            "git diff --staged --stat -w",
            view(json!({"view": "changes"})),
        ),
        (
            "git diff main",
            view(json!({"view": "diff", "from": "main"})),
        ),
        (
            "git diff main feature -- a.txt",
            view(json!({"view": "diff", "from": "main", "to": "feature", "path": "/a.txt"})),
        ),
        (
            "git diff main..feature --name-only --word-diff --color",
            view(json!({"view": "diff", "from": "main", "to": "feature"})),
        ),
        ("git show", view(json!({"view": "commit", "rev": "HEAD"}))),
        (
            "git show --stat --oneline -s --format=%H HEAD~1",
            view(json!({"view": "commit", "rev": "HEAD~1"})),
        ),
        (
            "git show --name-only v1",
            view(json!({"view": "commit", "rev": "v1"})),
        ),
        (
            "git blame a.txt",
            view(json!({"view": "blame", "path": "/a.txt"})),
        ),
        (
            "git blame -w -e v1 -- a.txt",
            view(json!({"view": "blame", "path": "/a.txt", "rev": "v1"})),
        ),
    ];
    let mut covered = std::collections::BTreeSet::new();
    for (text, want) in &cases {
        let c = one(text);
        assert_eq!(c.step.as_ref(), Some(want), "{text}: {c:?}");
        assert!(!c.summary.is_empty(), "{text}");
        let expected_kind = match want {
            CommandStep::View { .. } => CommandKind::Read,
            _ => CommandKind::Write,
        };
        assert_eq!(c.kind, expected_kind, "{text}");
        assert_eq!(c.exact, c.difference.is_none(), "{text}");
        covered.insert(c.argv[1].clone());
        for f in &c.flags {
            assert!(!f.meaning.is_empty(), "{text}: {}", f.flag);
        }
    }
    for sub in SUPPORTED {
        assert!(covered.contains(*sub), "no example of git {sub}");
    }

    // Every option of every form is known and explained in plain words: an accepted one gives
    // its note, a refused one names itself and says why.
    for sub in SUPPORTED {
        let verb = match *sub {
            "remote" => "add ",
            "stash" => "push ",
            _ => "",
        };
        for opt in gitcmd::options(sub) {
            assert!(
                opt.meaning.ends_with('.'),
                "{sub} {:?}: {}",
                opt.names,
                opt.meaning
            );
            for name in opt.names {
                let value = if opt.value == Val::Yes { " x" } else { "" };
                let text = format!("git {sub} {verb}{name}{value} arg");
                let c = one(&text);
                if let Some(why) = opt.refuse {
                    assert_eq!(c.kind, CommandKind::Unsupported, "{text}");
                    let reason = c.reason.unwrap();
                    assert!(reason.starts_with(&format!("{name}: ")), "{text}: {reason}");
                    assert!(reason.contains(why), "{text}: {reason}");
                } else {
                    let note = c.flags.iter().find(|f| f.flag == *name);
                    assert_eq!(
                        note.map(|n| n.meaning.as_str()),
                        Some(opt.meaning),
                        "{text}: {c:?}"
                    );
                }
            }
        }
    }

    // An unknown option names exactly that option.
    for (text, flag) in [
        ("git switch --bogus main", "--bogus"),
        ("git commit -m x -Z", "-Z"),
        ("git push --frobnicate", "--frobnicate"),
        ("git log --wat=1", "--wat"),
    ] {
        let reason = refused(text);
        assert!(
            reason.contains(&format!("does not know the option {flag} of git")),
            "{text}: {reason}"
        );
    }
    // Commands that would open an editor or need more than one step say so.
    assert!(refused("git commit").contains("-m"));
    assert!(refused("git commit --amend").contains("--no-edit"));
    assert!(refused("git tag -a v3").contains("-m"));
    assert!(refused("git rm a.txt").contains("--cached"));
    assert!(refused("git cherry-pick a..b").contains("one commit"));
    assert!(refused("git merge a b").contains("one merge"));
    assert!(refused("git stash clear").contains("terminal"));
}

#[test]
fn a2_the_repository_fills_in_what_the_words_leave_open() {
    let r = repo();
    let d = &r.dir;
    // `git switch <name>` with only a remote branch: Git's guess, the tracking branch.
    git(d, &["push", "-q", "origin", "feature:topic"]);
    git(d, &["fetch", "-q", "origin"]);
    assert_eq!(
        action(&one_in(d, "git switch topic")),
        GitAction::Switch {
            target: "origin/topic".into()
        }
    );
    // `git checkout origin/topic` detaches in Git: RepoTailor switches to its commit.
    let tip = git(d, &["rev-parse", "origin/topic"]).trim().to_owned();
    assert_eq!(
        action(&one_in(d, "git checkout origin/topic")),
        GitAction::Switch {
            target: tip.clone()
        }
    );
    assert!(
        one_in(d, "git switch v1")
            .reason
            .unwrap()
            .contains("--detach")
    );
    // `-`: the previous branch.
    git(d, &["switch", "-q", "feature"]);
    git(d, &["switch", "-q", "main"]);
    assert_eq!(
        action(&one_in(d, "git switch -")),
        GitAction::Switch {
            target: "feature".into()
        }
    );
    // `commit -a`: the tracked files that changed; `-s`: the sign-off of the identity.
    write(d, "a.txt", "changed\n");
    write(d, "new.txt", "new\n");
    assert_eq!(
        action(&one_in(d, "git commit -a -s -m 'Fix it'")),
        GitAction::Commit {
            message: "Fix it\n\nSigned-off-by: Ada <ada@example.org>".into(),
            paths: vec!["/a.txt".into()],
            staged: false
        }
    );
    assert_eq!(
        one_in(d, "git add -u").step,
        Some(CommandStep::Stage {
            paths: vec!["/a.txt".into()]
        })
    );
    // `git stash` without -u says that it also parks new files only when there are some.
    let new_files = |c: gitcmd::ParsedCommand| c.difference.unwrap().contains("new files");
    assert!(new_files(one_in(d, "git stash")));
    std::fs::remove_file(d.join("new.txt")).unwrap();
    assert!(!new_files(one_in(d, "git stash")));
    // `--fixup`: the subject of the commit it fixes.
    assert_eq!(
        action(&one_in(d, "git commit --fixup HEAD~1")),
        GitAction::Commit {
            message: "fixup! init".into(),
            paths: Vec::new(),
            staged: true
        }
    );
    // `git pull` follows `pull.rebase`.
    git(d, &["config", "pull.rebase", "true"]);
    assert_eq!(action(&one_in(d, "git pull")), GitAction::PullRebase);
    assert_eq!(
        action(&one_in(d, "git pull origin main")),
        GitAction::PullRebase
    );
    assert!(
        one_in(d, "git pull origin feature")
            .reason
            .unwrap()
            .contains("upstream")
    );
    // `git push --force-with-lease`: the lease is the remote branch as last fetched.
    let origin_main = git(d, &["rev-parse", "origin/main"]).trim().to_owned();
    assert_eq!(
        action(&one_in(d, "git push --force-with-lease")),
        GitAction::ForcePush {
            branch: None,
            expect: origin_main
        }
    );
    // `git push origin <tag>` and `git push origin HEAD`.
    assert_eq!(
        action(&one_in(d, "git push origin v1")),
        GitAction::PushTag {
            name: "v1".into(),
            remote: "origin".into()
        }
    );
    assert_eq!(action(&one_in(d, "git push origin HEAD")), GitAction::Push);
    // A file named like nothing else: `git checkout a.txt` restores it.
    assert_eq!(
        action(&one_in(d, "git checkout a.txt")),
        GitAction::Discard {
            paths: vec!["/a.txt".into()]
        }
    );
    // Absolute paths inside the repository are fine, outside are not.
    let abs = d.join("a.txt");
    assert_eq!(
        one_in(d, &format!("git add {}", abs.display())).step,
        Some(CommandStep::Stage {
            paths: vec!["/a.txt".into()]
        })
    );
    assert!(
        one_in(d, "git add ../x")
            .reason
            .unwrap()
            .contains("outside")
    );
}

// ---- A-4 -------------------------------------------------------------------------------------

fn plan_and_run(r: &Repo, text: &str) -> (gitcmd::CommandPlan, rpt_app::oplog::OperationResult) {
    let w = writer();
    let runs = DryRuns::new();
    let repos = PlainRepos::default();
    let log = log();
    let dry = GitDryRun {
        runs: &runs,
        repos: &repos,
        log: log.as_ref(),
    };
    let c = one_in(&r.dir, text);
    let step = c.step.clone().unwrap_or_else(|| panic!("{text}: {c:?}"));
    let plan =
        gitcmd::plan(&w, Some(&dry), &r.dir, &step).unwrap_or_else(|e| panic!("{text}: {e}"));
    let done = gitcmd::run(&w, &r.dir, &step).unwrap_or_else(|e| panic!("{text}: {e}"));
    (plan, done)
}

/// Runs `text` as one operation and takes it back: one new log entry with a snapshot before,
/// tagged with the action, and its undo gives back the state before byte for byte.
fn one_operation(r: &Repo, text: &str, tag: &str) -> gitcmd::CommandPlan {
    let before = witness(&r.dir);
    let count = log().count(&r.dir);
    let (plan, done) = plan_and_run(r, text);
    assert_eq!(log().count(&r.dir), count + 1, "{text}: not one operation");
    let op = log().all(&r.dir).pop().unwrap();
    assert_eq!(op.id, done.operation.id, "{text}");
    assert_eq!(op.action, tag, "{text}");
    assert!(op.snapshot.is_some(), "{text}: no snapshot before");
    assert_ne!(witness(&r.dir), before, "{text}: changed nothing");
    writer().undo_operation(&r.dir, &op.id).unwrap();
    assert_eq!(diff(&witness(&r.dir), &before), "", "{text}: undo");
    plan
}

#[test]
fn a4_every_run_is_one_operation_rewriting_ones_have_a_dry_run() {
    let r = repo();
    let d = &r.dir;
    // Rewriting forms: the plan is a dry run.
    git(d, &["switch", "-q", "feature"]);
    for (text, tag) in [
        ("git reset --hard HEAD~1", "reset"),
        ("git reset HEAD~1", "reset"),
        ("git rebase --onto v1~1 v1", "rebase"),
        ("git commit --amend -m 'better words'", "amend"),
    ] {
        let plan = one_operation(&r, text, tag);
        let dry = plan.dry_run.unwrap_or_else(|| panic!("{text}: no dry run"));
        assert!(dry.blocked.is_none(), "{text}: {:?}", dry.blocked);
        assert!(!plan.plan.unwrap().command.is_empty(), "{text}");
    }
    git(d, &["switch", "-q", "main"]);
    let plan = one_operation(&r, "git branch -D feature", "delete-branch");
    assert!(plan.dry_run.is_some());

    // Other forms: a plan, and still one operation with undo each.
    let plan = one_operation(&r, "git merge feature", "merge");
    assert!(plan.dry_run.is_none() && plan.plan.is_some_and(|p| p.blocked.is_none()));
    // Another size than the committed "one\ntwo\n": an undo that writes the file back within
    // the same second must not look unchanged to a stat check.
    write(d, "a.txt", "changed here\n");
    write(d, "n.txt", "new\n");
    for (text, tag) in [
        ("git switch -c topic", "create-branch"),
        ("git switch feature", "switch-parked"),
        ("git branch topic v1", "create-branch"),
        ("git tag -a v2 -m 'Two'", "create-tag"),
        ("git add .", "stage"),
        ("git rm --cached b.txt", "untrack"),
        ("git stash -u", "stash"),
        ("git restore a.txt", "discard"),
        ("git commit -am 'Change a'", "commit"),
        ("git remote add up https://example.org/up.git", "add-remote"),
    ] {
        let plan = one_operation(&r, text, tag);
        assert!(plan.dry_run.is_none(), "{text}");
        let is_index = matches!(tag, "stage" | "untrack");
        assert_eq!(plan.plan.is_none(), is_index, "{text}");
        if let Some(p) = plan.plan {
            assert!(p.blocked.is_none(), "{text}: {:?}", p.blocked);
            assert!(!p.command.is_empty(), "{text}: no command");
        }
    }

    // `push --force-with-lease` on `main` (protected): the plan says so and the run changes
    // nothing (the unprotected case is `a4_force_with_lease_on_an_unprotected_branch`).
    git(d, &["commit", "-q", "-am", "local only"]);
    git(d, &["push", "-q"]);
    git(
        d,
        &["commit", "-q", "--amend", "-m", "local only, reworded"],
    );
    let remote = r.root.join("remote.git");
    let server = git(&remote, &["rev-parse", "main"]);
    let count = log().count(d);
    let w = writer();
    let step = one_in(d, "git push --force-with-lease").step.unwrap();
    let p = gitcmd::plan(&w, None, d, &step).unwrap().plan.unwrap();
    assert_eq!(
        p.blocked.as_ref().map(|b| b.reason),
        Some(tk_git_types::actions::GitBlockReason::Protected),
        "{:?}",
        p.blocked
    );
    let refused_run = gitcmd::run(&w, d, &step).unwrap_err().to_string();
    assert!(refused_run.contains("protected"), "{refused_run}");
    assert_eq!(log().count(d), count);
    assert_eq!(git(&remote, &["rev-parse", "main"]), server);
    // `push --force` without lease is refused with the way out.
    let reason = refused("git push --force");
    assert!(reason.contains("--force-with-lease"), "{reason}");
    assert!(refused("git push -f origin main").contains("--force-with-lease"));
    // A view or a clone is not run.
    let w = writer();
    let view = one("git log").step.unwrap();
    assert!(gitcmd::run(&w, d, &view).is_err());
}

#[test]
fn a4_force_with_lease_on_an_unprotected_branch() {
    let r = repo();
    let d = &r.dir;
    let remote = r.root.join("remote.git");
    git(d, &["switch", "-q", "feature"]);
    git(d, &["push", "-q", "-u", "origin", "feature"]);
    git(
        d,
        &["commit", "-q", "--amend", "-m", "feature work, reworded"],
    );
    let server = git(&remote, &["rev-parse", "feature"]);
    let count = log().count(d);
    let (plan, done) = plan_and_run(&r, "git push --force-with-lease");
    let p = plan.plan.unwrap();
    assert!(p.blocked.is_none(), "{:?}", p.blocked);
    assert_eq!(
        p.command,
        ["git push --force-with-lease --force-if-includes".to_owned()]
    );
    assert_eq!(log().count(d), count + 1);
    assert_eq!(done.operation.action, "force-push");
    assert_eq!(
        git(&remote, &["rev-parse", "feature"]),
        git(d, &["rev-parse", "feature"])
    );
    writer().undo_operation(d, &done.operation.id).unwrap();
    assert_eq!(git(&remote, &["rev-parse", "feature"]), server);
    // Someone else pushed since the lease: refused, nothing sent.
    let c = one_in(
        d,
        "git push --force-with-lease=feature:0000000000000000000000000000000000000001 origin feature",
    );
    let w = writer();
    assert!(gitcmd::run(&w, d, &c.step.unwrap()).is_err());
    assert_eq!(git(&remote, &["rev-parse", "feature"]), server);
}

// ---- A-5 -------------------------------------------------------------------------------------

/// One name per variant; the `match` has no wildcard, so a new kit action fails to compile here
/// until the fixtures below cover it.
fn variant(a: &GitAction) -> &'static str {
    use GitAction as A;
    match a {
        A::CreateBranch { .. } => "create-branch",
        A::Switch { .. } => "switch",
        A::RenameBranch { .. } => "rename-branch",
        A::DeleteBranch { .. } => "delete-branch",
        A::Merge { .. } => "merge",
        A::Pull => "pull",
        A::Push => "push",
        A::Publish { .. } => "publish",
        A::Fetch { .. } => "fetch",
        A::AddRemote { .. } => "add-remote",
        A::RemoveRemote { .. } => "remove-remote",
        A::RenameRemote { .. } => "rename-remote",
        A::SetRemoteUrl { .. } => "set-remote-url",
        A::Stash { .. } => "stash",
        A::Unstash { .. } => "unstash",
        A::DropStash { .. } => "drop-stash",
        A::Revert { .. } => "revert",
        A::CherryPick { .. } => "cherry-pick",
        A::Reset { .. } => "reset",
        A::Discard { .. } => "discard",
        A::CreateTag { .. } => "create-tag",
        A::DeleteTag { .. } => "delete-tag",
        A::PushTag { .. } => "push-tag",
        A::Amend { .. } => "amend",
        A::Abort => "abort",
        A::RestoreBranch { .. } => "restore-branch",
        A::RestoreFiles { .. } => "restore-files",
        A::Rewrite { .. } => "rewrite",
        A::Commit { .. } => "commit",
        A::Rebase { .. } => "rebase",
        A::RebaseContinue { .. } => "rebase-continue",
        A::RebaseSkip => "rebase-skip",
        A::PullRebase => "pull-rebase",
        A::ForcePush { .. } => "force-push",
    }
}

fn fixtures() -> Vec<GitAction> {
    let a = |v: serde_json::Value| -> GitAction { serde_json::from_value(v).unwrap() };
    vec![
        a(json!({"action": "create-branch", "name": "x", "start": "HEAD", "switch": true})),
        a(json!({"action": "create-branch", "name": "x", "start": "v1", "switch": false})),
        a(json!({"action": "switch", "target": "feature"})),
        a(json!({"action": "switch", "target": "abc1234"})),
        a(json!({"action": "switch", "target": "HEAD~2"})),
        a(json!({"action": "rename-branch", "from": "a", "to": "b"})),
        a(json!({"action": "delete-branch", "name": "a", "force": false})),
        a(json!({"action": "delete-branch", "name": "a", "force": true})),
        a(json!({"action": "merge", "from": "origin/main"})),
        a(json!({"action": "pull"})),
        a(json!({"action": "push"})),
        a(json!({"action": "publish", "branch": "feature/login", "remote": "origin"})),
        a(json!({"action": "fetch"})),
        a(json!({"action": "fetch", "remote": "upstream"})),
        a(json!({"action": "add-remote", "name": "up", "url": "git@example.org:a/b.git"})),
        a(json!({"action": "remove-remote", "name": "up"})),
        a(json!({"action": "rename-remote", "from": "up", "to": "down"})),
        a(json!({"action": "set-remote-url", "name": "up", "url": "https://example.org/a b.git"})),
        a(json!({"action": "stash"})),
        a(
            json!({"action": "stash", "message": "it's half done", "paths": ["/a.txt", "/src/x y.rs"]}),
        ),
        a(json!({"action": "unstash", "index": 0, "keep": false})),
        a(json!({"action": "unstash", "index": 3, "keep": true})),
        a(json!({"action": "drop-stash", "index": 0})),
        a(json!({"action": "drop-stash", "index": 2})),
        a(json!({"action": "revert", "commit": "HEAD~1"})),
        a(json!({"action": "cherry-pick", "commit": "feature"})),
        a(json!({"action": "reset", "target": "HEAD~1", "mode": "keep-changes"})),
        a(json!({"action": "reset", "target": "origin/main", "mode": "discard"})),
        a(json!({"action": "discard", "paths": ["/a.txt"]})),
        a(json!({"action": "discard", "paths": []})),
        a(json!({"action": "create-tag", "name": "v2", "target": "HEAD"})),
        a(
            json!({"action": "create-tag", "name": "v2", "target": "main", "message": "Release 2\n\nNotes."}),
        ),
        a(json!({"action": "delete-tag", "name": "v2"})),
        a(json!({"action": "push-tag", "name": "v2", "remote": "origin"})),
        a(json!({"action": "amend", "message": "new words"})),
        a(json!({"action": "amend", "staged": true})),
        a(json!({"action": "amend", "message": "m", "staged": true})),
        a(json!({"action": "amend", "paths": ["/a.txt"]})),
        a(json!({"action": "abort"})),
        a(json!({"action": "restore-branch", "name": "old", "target": "abc1234"})),
        a(json!({"action": "restore-files", "rev": "HEAD~1", "paths": ["/a.txt", "/b.txt"]})),
        a(json!({"action": "commit", "message": "Add login", "staged": true})),
        a(
            json!({"action": "commit", "message": "feat: x\n\nBody with 'quotes' and $dollar.", "paths": ["/a.txt"], "staged": false}),
        ),
        a(json!({"action": "rebase", "onto": "main"})),
        a(
            json!({"action": "rebase", "onto": "main", "upstream": "v1", "branch": "topic", "autosquash": true}),
        ),
        a(json!({"action": "rebase-continue"})),
        a(json!({"action": "rebase-skip"})),
        a(json!({"action": "pull-rebase"})),
        a(
            json!({"action": "force-push", "branch": "topic", "expect": "0123456789012345678901234567890123456789"}),
        ),
        a(json!({"action": "force-push", "expect": ""})),
    ]
}

#[test]
fn a5_command_for_round_trips_every_action() {
    let mut seen = std::collections::BTreeSet::new();
    for a in fixtures() {
        seen.insert(variant(&a));
        let lines = gitcmd::command_for(&a);
        assert!(!lines.is_empty(), "{a:?}");
        let text = lines.join("\n");
        let p = parse(&text);
        assert_eq!(p.commands.len(), 1, "{text}: {:?}", p.commands);
        let back = action(&p.commands[0]);
        // Discard is `git restore --source=HEAD --staged --worktree`, which reads back as the
        // general form (the same for tracked files; RepoTailor's Discard also deletes new files).
        let a = match a {
            GitAction::Discard { paths } => GitAction::RestoreFiles {
                rev: "HEAD".into(),
                paths: if paths.is_empty() {
                    vec!["/".into()]
                } else {
                    paths
                },
            },
            a => a,
        };
        assert_eq!(back, a, "{text}");
    }
    // Without a Git counterpart: one comment line that says so (it parses to nothing).
    let rewrite = GitAction::Rewrite {
        branch: "feature".into(),
        tip: "abc".into(),
        summary: "Dropped one commit".into(),
    };
    seen.insert(variant(&rewrite));
    let lines = gitcmd::command_for(&rewrite);
    assert!(lines[0].starts_with("# No single Git command"));
    assert!(parse(&lines.join("\n")).commands.is_empty());
    let all = [
        "create-branch",
        "switch",
        "rename-branch",
        "delete-branch",
        "merge",
        "pull",
        "push",
        "publish",
        "fetch",
        "add-remote",
        "remove-remote",
        "rename-remote",
        "set-remote-url",
        "stash",
        "unstash",
        "drop-stash",
        "revert",
        "cherry-pick",
        "reset",
        "discard",
        "create-tag",
        "delete-tag",
        "push-tag",
        "amend",
        "abort",
        "restore-branch",
        "restore-files",
        "rewrite",
        "commit",
        "rebase",
        "rebase-continue",
        "rebase-skip",
        "pull-rebase",
        "force-push",
    ];
    for v in all {
        assert!(seen.contains(v), "no fixture for {v}");
    }
    assert_eq!(seen.len(), all.len());

    // With the repository: a remote branch's tracking switch and the lease of the upstream.
    let r = repo();
    let d = &r.dir;
    git(d, &["push", "-q", "origin", "feature:topic"]);
    git(d, &["fetch", "-q", "origin"]);
    let tracking = GitAction::Switch {
        target: "origin/topic".into(),
    };
    let mut plan = writer().plan(d, &tracking).unwrap();
    assert_eq!(plan.command, ["git switch --track origin/topic"]);
    assert_eq!(action(&one_in(d, &plan.command[0])), tracking);
    let tip = git(d, &["rev-parse", "origin/main"]).trim().to_owned();
    let lease = GitAction::ForcePush {
        branch: None,
        expect: tip,
    };
    assert_eq!(action(&one_in(d, &gitcmd::command_for(&lease)[0])), lease);

    // `Writer::plan` fills `GitPlan.command`.
    let create = GitAction::CreateBranch {
        name: "x".into(),
        start: "v1".into(),
        switch: true,
    };
    assert_eq!(
        writer().plan(d, &create).unwrap().command,
        ["git switch -c x v1"]
    );
    git(d, &["switch", "-q", "feature"]);
    plan = writer()
        .plan(
            d,
            &GitAction::Switch {
                target: "v1".into(),
            },
        )
        .unwrap();
    assert_eq!(plan.command, ["git switch --detach v1"]);
    assert_eq!(
        writer()
            .plan(
                d,
                &GitAction::Reset {
                    target: "HEAD~1".into(),
                    mode: GitResetMode::Discard
                }
            )
            .unwrap()
            .command,
        ["git reset --hard HEAD~1"]
    );
    // An abort says what it stops.
    git_out(d, &["switch", "-q", "main"]);
    write(d, "a.txt", "conflict\n");
    git(d, &["commit", "-q", "-am", "main side"]);
    git(d, &["switch", "-q", "feature"]);
    write(d, "a.txt", "other\n");
    git(d, &["commit", "-q", "-am", "feature side"]);
    assert!(!git_out(d, &["cherry-pick", "main"]).status.success());
    assert_eq!(
        writer().plan(d, &GitAction::Abort).unwrap().command,
        ["git cherry-pick --abort"]
    );

    // Views have no action and so no command; the UI names them by their words.
    assert!(matches!(
        one("git log").step,
        Some(CommandStep::View {
            view: CommandView::Graph { .. }
        })
    ));
}
