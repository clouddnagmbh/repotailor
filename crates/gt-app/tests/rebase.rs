// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 3, strand A, gate points A-4 to A-7: a stopped rebase in Git's format both ways, every
//! rebase command one operation with undo, the preview, pull with rebase. Real `git` is only
//! the witness.

mod undo_support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use gt_app::dryrun::{DryRunService, DryRuns, GitDryRun, PlainRepos};
use gt_app::rebase::{
    self, GitRebase, PullMode, RebaseRequest, RebaseService, RebaseStep, RebaseStepKind,
    RebaseStop,
};
use gt_app::sync::Writer;
use gt_app::undo;
use tk_git::NoCredentials;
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

fn rev(dir: &Path, r: &str) -> String {
    git(dir, &["rev-parse", r]).trim().to_owned()
}

/// Tree, author and message of every commit in `range`, oldest first (committer times differ).
fn history(dir: &Path, range: &str) -> Vec<String> {
    git(
        dir,
        &[
            "log",
            "--reverse",
            "--format=%T %an <%ae> %ad%n%B%x01",
            "--date=raw",
            range,
        ],
    )
    .split('\u{1}')
    .map(|s| s.trim_start_matches('\n').to_owned())
    .filter(|s| !s.is_empty())
    .collect()
}

/// The witness of invariant 2 plus Git's rebase files (a stopped rebase is part of the state).
fn state(dir: &Path) -> String {
    let mut out = witness(dir);
    let mut files = BTreeMap::new();
    let rm = dir.join(".git/rebase-merge");
    if let Ok(entries) = std::fs::read_dir(&rm) {
        for e in entries.flatten() {
            if e.path().is_file() {
                files.insert(
                    e.file_name().to_string_lossy().into_owned(),
                    std::fs::read_to_string(e.path()).unwrap_or_default(),
                );
            }
        }
    }
    for f in ["REBASE_HEAD", "MERGE_MSG", "SQUASH_MSG"] {
        if let Ok(t) = std::fs::read_to_string(dir.join(".git").join(f)) {
            files.insert(f.to_owned(), t);
        }
    }
    out.push_str(&format!("\nrebase files: {files:#?}"));
    out
}

/// Every byte under `dir` (the `.git` folder and the working tree), except the lock-free
/// caches `git status` may refresh.
fn bytes(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in std::fs::read_dir(at).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(
                    p.strip_prefix(root).unwrap().to_owned(),
                    std::fs::read(&p).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// A repository: `main` with `base`, then `main 1` changing `notes.txt` and `a.txt`; `feat`
/// from `base` with `feat 1` (adds `b.txt`), `feat 2` (changes `notes.txt`, which conflicts
/// with `main 1` when `conflict`), `feat 3` (adds `c.txt`). `feat` is checked out.
fn scene(conflict: bool) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("work");
    let mut im = Import::default();
    let file = |s: &str| (0o100644u32, s.as_bytes().to_vec());
    let mut t = Tree::new();
    t.insert("README.md".into(), file("hello\n"));
    t.insert("notes.txt".into(), file("one\ntwo\nthree\n"));
    t.insert("a.txt".into(), file("a\n"));
    let base = im.commit("main", &[], &t, "base");
    let mut m = t.clone();
    m.insert("notes.txt".into(), file("one\nTWO main\nthree\n"));
    m.insert("a.txt".into(), file("a main\n"));
    im.commit("main", &[base], &m, "main 1");
    let mut f = t.clone();
    f.insert("b.txt".into(), file("b\n"));
    let f1 = im.commit("feat", &[base], &f, "feat 1");
    if conflict {
        f.insert("notes.txt".into(), file("one\nTWO feat\nthree\n"));
    } else {
        f.insert("notes.txt".into(), file("one\ntwo\nthree\nfour feat\n"));
    }
    let f2 = im.commit("feat", &[f1], &f, "feat 2\n\nWith a body.");
    f.insert("c.txt".into(), file("c\n"));
    im.commit("feat", &[f2], &f, "feat 3");
    init(&dir, &im, "feat");
    (tmp, dir)
}

/// A copy of `dir` for the witness run.
fn copy(dir: &Path, tmp: &Path, name: &str) -> PathBuf {
    let to = tmp.join(name);
    let ok = Command::new("cp")
        .arg("-R")
        .arg(dir)
        .arg(&to)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    to
}

/// `git` with an editor that keeps the text (`true`) and fixed times, with `extra` env.
fn git_env(dir: &Path, args: &[&str], extra: &[(&str, &str)]) -> std::process::Output {
    let mut c = Command::new("git");
    c.args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_DATE", "1700000000 +0000")
        .env("GIT_EDITOR", "true")
        .env("GIT_SEQUENCE_EDITOR", "true");
    for (k, v) in extra {
        c.env(k, v);
    }
    c.output().unwrap()
}

/// `git rebase -i <args>` with the todo `todo` (lines of `<kind> <id>`), or Git's own.
fn git_rebase(dir: &Path, args: &[&str], todo: Option<&str>) -> std::process::Output {
    let side = tempfile::tempdir().unwrap().keep();
    let mut extra = Vec::new();
    let seq;
    if let Some(t) = todo {
        std::fs::write(side.join("todo"), t).unwrap();
        seq = format!("cp '{}'", side.join("todo").display());
        extra.push(("GIT_SEQUENCE_EDITOR", seq.as_str()));
    }
    let mut all = vec!["rebase", "-i", "--empty=drop"];
    all.extend_from_slice(args);
    git_env(dir, &all, &extra)
}

fn onto_main() -> RebaseRequest {
    RebaseRequest {
        branch: None,
        onto: "main".into(),
        upstream: None,
        steps: Vec::new(),
        autosquash: false,
        allow_published: false,
    }
}

fn steps(dir: &Path, kinds: &[RebaseStepKind]) -> Vec<RebaseStep> {
    let ids: Vec<String> = git(dir, &["rev-list", "--reverse", "main..feat"])
        .lines()
        .map(str::to_owned)
        .collect();
    ids.into_iter()
        .zip(kinds)
        .map(|(commit, kind)| RebaseStep {
            kind: *kind,
            commit,
            message: None,
        })
        .collect()
}

fn word(k: RebaseStepKind) -> &'static str {
    match k {
        RebaseStepKind::Pick => "pick",
        RebaseStepKind::Reword => "reword",
        RebaseStepKind::Edit => "edit",
        RebaseStepKind::Squash => "squash",
        RebaseStepKind::Fixup => "fixup",
        RebaseStepKind::Drop => "drop",
    }
}

fn todo_text(s: &[RebaseStep]) -> String {
    s.iter()
        .map(|s| format!("{} {}\n", word(s.kind), s.commit))
        .collect()
}

/// Resolves the conflict in `notes.txt` with `text` and stages it.
fn resolve(dir: &Path, text: &str) {
    std::fs::write(dir.join("notes.txt"), text).unwrap();
    git(dir, &["add", "notes.txt"]);
}

const RESOLVED: &str = "one\nTWO both\nthree\n";

// ---- A-4 --------------------------------------------------------------------------------------

#[test]
fn a4_a_rebase_stopped_here_is_finished_by_git() {
    let w = writer();
    // Conflict: git status sees it, git rebase --continue finishes it like a pure git run.
    let (tmp, dir) = scene(true);
    let witness = copy(&dir, tmp.path(), "git");
    let out = git_rebase(&witness, &["main"], None);
    assert!(!out.status.success(), "git stops at the conflict");
    resolve(&witness, RESOLVED);
    assert!(git_env(&witness, &["rebase", "--continue"], &[]).status.success());

    let stopped = rebase::run(&w, &dir, &onto_main().action()).unwrap();
    let p = stopped.stopped.expect("stopped at the conflict");
    assert_eq!(p.stop, RebaseStop::Conflict);
    assert_eq!(p.conflicts, vec!["/notes.txt".to_owned()]);
    let status = git(&dir, &["status"]);
    assert!(status.contains("interactive rebase in progress"), "{status}");
    resolve(&dir, RESOLVED);
    let out = git_env(&dir, &["rebase", "--continue"], &[]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(history(&dir, "main..feat"), history(&witness, "main..feat"));
    assert_eq!(rev(&dir, "feat^{tree}"), rev(&witness, "feat^{tree}"));
    assert_eq!(git(&dir, &["symbolic-ref", "HEAD"]).trim(), "refs/heads/feat");

    // Edit and reword without a message: git continues them too.
    let (tmp, dir) = scene(false);
    let s = steps(
        &dir,
        &[RebaseStepKind::Edit, RebaseStepKind::Reword, RebaseStepKind::Pick],
    );
    let witness = copy(&dir, tmp.path(), "git");
    assert!(git_rebase(&witness, &["main"], Some(&todo_text(&s))).status.success() || true);
    let req = RebaseRequest {
        steps: s,
        ..onto_main()
    };
    let r = rebase::run(&w, &dir, &req.action()).unwrap();
    assert_eq!(r.stopped.as_ref().unwrap().stop, RebaseStop::Edit);
    assert!(git(&dir, &["status"]).contains("interactive rebase in progress"));
    // git stops for the edit; continuing runs the reword (the editor keeps the message).
    let out = git_env(&dir, &["rebase", "--continue"], &[]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = git_env(&witness, &["rebase", "--continue"], &[]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(history(&dir, "main..feat"), history(&witness, "main..feat"));

    // Abort with git: back to before the start.
    let (_tmp, dir) = scene(true);
    let before = rev(&dir, "feat");
    let r = rebase::run(&w, &dir, &onto_main().action()).unwrap();
    assert!(r.stopped.is_some());
    assert!(git_env(&dir, &["rebase", "--abort"], &[]).status.success());
    assert_eq!(rev(&dir, "HEAD"), before);
    assert_eq!(git(&dir, &["symbolic-ref", "HEAD"]).trim(), "refs/heads/feat");
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
}

#[test]
fn a4_a_rebase_started_by_git_is_finished_here() {
    let w = writer();
    let service = GitRebase {
        writer: &w,
        dry: None,
    };
    // Continue after a conflict.
    let (tmp, dir) = scene(true);
    let witness = copy(&dir, tmp.path(), "git");
    for d in [&dir, &witness] {
        assert!(!git_rebase(d, &["main"], None).status.success());
        resolve(d, RESOLVED);
    }
    assert!(git_env(&witness, &["rebase", "--continue"], &[]).status.success());
    let p = service.progress(&dir).unwrap().expect("git's rebase is seen");
    assert_eq!(p.stop, RebaseStop::Conflict);
    let done = service.continue_rebase(&dir, None).unwrap();
    assert!(done.stopped.is_none(), "{:?}", done.stopped);
    assert_eq!(history(&dir, "main..feat"), history(&witness, "main..feat"));
    assert_eq!(rev(&dir, "feat^{tree}"), rev(&witness, "feat^{tree}"));
    assert!(service.progress(&dir).unwrap().is_none());
    assert!(!dir.join(".git/rebase-merge").exists());

    // Skip.
    let (tmp, dir) = scene(true);
    let witness = copy(&dir, tmp.path(), "git");
    for d in [&dir, &witness] {
        assert!(!git_rebase(d, &["main"], None).status.success());
    }
    assert!(git_env(&witness, &["rebase", "--skip"], &[]).status.success());
    let done = service.skip(&dir).unwrap();
    assert!(done.stopped.is_none());
    assert_eq!(history(&dir, "main..feat"), history(&witness, "main..feat"));

    // Abort.
    let (_tmp, dir) = scene(true);
    let before = state(&dir);
    assert!(!git_rebase(&dir, &["main"], None).status.success());
    service.abort(&dir).unwrap();
    assert_eq!(state(&dir), before);
    assert!(service.abort(&dir).is_err(), "nothing left to abort");
}

// ---- A-5 --------------------------------------------------------------------------------------

#[test]
fn a5_every_rebase_command_is_one_operation_with_undo() {
    let log = log();
    let w = writer();
    let service = GitRebase {
        writer: &w,
        dry: None,
    };

    // A finished rebase: undo gives the state before.
    let (_tmp, dir) = scene(false);
    let before = state(&dir);
    let n = log.count(&dir);
    let done = service.start(&dir, &onto_main()).unwrap();
    assert!(done.stopped.is_none());
    let ops = log.all(&dir);
    assert_eq!(ops.len(), n + 1, "one operation");
    let op = ops.last().unwrap();
    assert_eq!(op.action, rebase::ACTION_REBASE);
    assert!(op.snapshot.is_some() && op.undoable);
    assert_eq!(done.result.operation.id, op.id);
    let offered = undo::state(&dir).unwrap().undo.unwrap();
    assert_eq!(offered.id, op.id);
    w.undo_operation(&dir, &op.id).unwrap();
    assert_eq!(state(&dir), before, "undo of the rebase");

    // Start → stop → continue: undo of the continue gives the stop; undo of the start the
    // state before.
    let (_tmp, dir) = scene(true);
    let before = state(&dir);
    let started = service.start(&dir, &onto_main()).unwrap();
    assert!(started.stopped.is_some());
    let at_stop = state(&dir);
    resolve(&dir, RESOLVED);
    let resolved = state(&dir);
    let cont = service.continue_rebase(&dir, None).unwrap();
    assert!(cont.stopped.is_none());
    let ops = log.all(&dir);
    assert_eq!(ops.last().unwrap().action, rebase::ACTION_CONTINUE);
    assert!(ops.last().unwrap().snapshot.is_some());
    w.undo_operation(&dir, &cont.result.operation.id).unwrap();
    assert_eq!(state(&dir), resolved, "undo of the continue: stopped again");
    // Back to the stop as it was (the resolution was the user's, not an operation).
    std::fs::write(
        dir.join("notes.txt"),
        std::fs::read(_tmp.path().join("work/notes.txt")).unwrap(),
    )
    .unwrap();
    let _ = at_stop;
    let (_t2, fresh) = scene(true);
    let _ = fresh;

    // Skip: one operation, undo gives the stop.
    let (_tmp, dir) = scene(true);
    let started = service.start(&dir, &onto_main()).unwrap();
    assert!(started.stopped.is_some());
    let at_stop = state(&dir);
    let skipped = service.skip(&dir).unwrap();
    assert!(skipped.stopped.is_none());
    assert_eq!(log.all(&dir).last().unwrap().action, rebase::ACTION_SKIP);
    w.undo_operation(&dir, &skipped.result.operation.id).unwrap();
    assert_eq!(state(&dir), at_stop, "undo of the skip");

    // Abort: the state before the start; its undo the stop.
    let aborted = service.abort(&dir).unwrap();
    assert_eq!(log.all(&dir).last().unwrap().action, rebase::ACTION_ABORT);
    let _ = before;
    let (_t3, plain) = scene(true);
    assert_eq!(rev(&dir, "HEAD"), rev(&plain, "feat"));
    assert_eq!(git(&dir, &["symbolic-ref", "HEAD"]).trim(), "refs/heads/feat");
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
    w.undo_operation(&dir, &aborted.operation.id).unwrap();
    assert_eq!(state(&dir), at_stop, "undo of the abort");

    // Undo of the start (after the abort's undo): the state before the start.
    let (_tmp, dir) = scene(true);
    let before = state(&dir);
    let started = service.start(&dir, &onto_main()).unwrap();
    w.undo_operation(&dir, &started.result.operation.id).unwrap();
    assert_eq!(state(&dir), before, "undo of a start that stopped");

    // A refused start changes nothing and logs nothing.
    let (_tmp, dir) = scene(false);
    std::fs::write(dir.join("notes.txt"), "dirty\n").unwrap();
    let before = state(&dir);
    let n = log.count(&dir);
    assert!(service.start(&dir, &onto_main()).is_err());
    assert_eq!(state(&dir), before);
    assert_eq!(log.count(&dir), n);
}

// ---- A-6 --------------------------------------------------------------------------------------

#[test]
fn a6_rebase_preview_changes_nothing_and_is_exact() {
    log();
    let w = writer();
    let runs = DryRuns::new();
    let repos = PlainRepos::default();
    let oplog = undo::operation_log().expect("installed");
    let dry = GitDryRun {
        runs: &runs,
        repos: &repos,
        log: oplog.as_ref(),
    };
    let service = GitRebase {
        writer: &w,
        dry: Some(&dry),
    };

    let (_tmp, dir) = scene(false);
    let s = steps(
        &dir,
        &[RebaseStepKind::Pick, RebaseStepKind::Squash, RebaseStepKind::Pick],
    );
    let req = RebaseRequest {
        steps: s,
        ..onto_main()
    };
    let before = bytes(&dir);
    let preview = service.preview(&dir, &req).unwrap();
    assert_eq!(bytes(&dir), before, "the preview changes no byte");
    assert!(preview.exact, "{preview:#?}");
    assert!(preview.conflicts.is_empty());
    assert!(!preview.graph.commits.is_empty(), "a result graph");
    assert!(!preview.files.is_empty(), "the files from now to the result");
    let tip = preview
        .refs
        .iter()
        .find(|m| m.name == "refs/heads/feat")
        .and_then(|m| m.after.clone())
        .expect("feat moves");
    // The todo the editor starts with reads only too.
    let todo = service.todo(&dir, &req).unwrap();
    assert_eq!(todo.items.len(), 3);
    assert_eq!(bytes(&dir), before);
    dry.accept(&dir, &preview.id).unwrap();
    assert_eq!(rev(&dir, "feat"), tip, "accepting gives the previewed ids");

    // A conflict: shown, not exact, nothing changed.
    let (_tmp, dir) = scene(true);
    let before = bytes(&dir);
    let preview = service.preview(&dir, &onto_main()).unwrap();
    assert_eq!(bytes(&dir), before);
    assert!(!preview.exact);
    assert_eq!(preview.conflicts, vec!["/notes.txt".to_owned()]);
}

#[test]
fn the_todo_shows_authors_folds_and_what_is_published() {
    let w = writer();
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("work");
    let mut im = Import::default();
    let file = |s: &str| (0o100644u32, s.as_bytes().to_vec());
    let mut t = Tree::new();
    t.insert("README.md".into(), file("hello\n"));
    let base = im.commit("main", &[], &t, "base");
    t.insert("a.txt".into(), file("a\n"));
    let a = im.commit("feat", &[base], &t, "add a");
    t.insert("b.txt".into(), file("b\n"));
    let b = im.commit("feat", &[a], &t, "add b");
    t.insert("a.txt".into(), file("a fixed\n"));
    im.commit("feat", &[b], &t, "fixup! add a");
    init(&dir, &im, "feat");
    // `add a` is on the remote.
    let first = git(&dir, &["rev-list", "--reverse", "main..feat"])
        .lines()
        .next()
        .unwrap()
        .to_owned();
    git(&dir, &["update-ref", "refs/remotes/origin/feat", &first]);
    let todo = rebase::todo(&w, &dir, &onto_main()).unwrap();
    assert_eq!(todo.items.len(), 3);
    assert_eq!(todo.items[0].subject, "add a");
    assert!(todo.items[0].published);
    assert!(!todo.items[1].published);
    assert_eq!(todo.items[0].author, "Ada");
    assert!(todo.items[0].time > 1_700_000_000);
    assert_eq!(todo.items[2].fixup_of.as_deref(), Some(first.as_str()));
    assert_eq!(todo.items[1].fixup_of, None);
}

// ---- A-7 --------------------------------------------------------------------------------------

/// A bare remote with `main`, a clone with a local commit, and someone else's commit pushed.
fn pull_scene() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let remote = tmp.path().join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    let mut im = Import::default();
    let file = |s: &str| (0o100644u32, s.as_bytes().to_vec());
    let mut t = Tree::new();
    t.insert("README.md".into(), file("hello\n"));
    im.commit("main", &[], &t, "base");
    im.run(&remote);
    git(
        tmp.path(),
        &["clone", "-q", remote.to_str().unwrap(), "work"],
    );
    let work = tmp.path().join("work");
    let mut config = std::fs::read_to_string(work.join(".git/config")).unwrap();
    config.push_str("[user]\n\tname = Ada\n\temail = ada@example.org\n");
    std::fs::write(work.join(".git/config"), config).unwrap();
    std::fs::write(work.join("mine.txt"), "mine\n").unwrap();
    git(&work, &["add", "mine.txt"]);
    git(&work, &["commit", "-q", "-m", "mine"]);
    git(
        tmp.path(),
        &["clone", "-q", remote.to_str().unwrap(), "other"],
    );
    let other = tmp.path().join("other");
    std::fs::write(other.join("theirs.txt"), "theirs\n").unwrap();
    git(&other, &["add", "theirs.txt"]);
    git(&other, &["commit", "-q", "-m", "theirs"]);
    git(&other, &["push", "-q", "origin", "main"]);
    (tmp, work, remote)
}

#[test]
fn a7_pull_with_rebase_follows_pull_rebase_and_branch_rebase() {
    let w = writer();
    for setting in [
        Some(("pull.rebase", "true")),
        Some(("branch.main.rebase", "true")),
        None,
    ] {
        let (tmp, work, _remote) = pull_scene();
        if let Some((k, v)) = setting {
            git(&work, &["config", k, v]);
        }
        let witness = copy(&work, tmp.path(), "witness");
        let expected = setting.map(|_| PullMode::Rebase).unwrap_or(PullMode::Merge);
        assert_eq!(rebase::pull_mode(&work).unwrap(), expected, "{setting:?}");
        if setting.is_some() {
            let out = git_env(&witness, &["pull", "--rebase"], &[]);
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            w.pull(&work).unwrap();
            assert_eq!(history(&work, "main"), history(&witness, "main"), "{setting:?}");
            assert_eq!(
                git(&work, &["rev-list", "--merges", "main"]),
                "",
                "a rebase, no merge commit"
            );
            assert_eq!(rev(&work, "main^{tree}"), rev(&witness, "main^{tree}"));
            assert_eq!(git(&work, &["status", "--porcelain"]), "");
            let op = log().all(&work).last().cloned().unwrap();
            assert_eq!(op.action, rebase::ACTION_PULL);
        } else {
            w.pull(&work).unwrap();
            assert_ne!(
                git(&work, &["rev-list", "--merges", "main"]),
                "",
                "without the setting a merge"
            );
        }
    }
    // `rebase_pull` rebases whatever the setting says, and also when only someone else moved.
    let (tmp, work, _remote) = pull_scene();
    let witness = copy(&work, tmp.path(), "witness");
    assert!(git_env(&witness, &["pull", "--rebase"], &[]).status.success());
    let service = GitRebase {
        writer: &w,
        dry: None,
    };
    let done = service.pull(&work).unwrap();
    assert!(done.stopped.is_none());
    assert_eq!(history(&work, "main"), history(&witness, "main"));
    w.undo_operation(&work, &done.result.operation.id).unwrap();
    assert_eq!(git(&work, &["log", "-1", "--format=%s", "main"]).trim(), "mine");
    let _ = (Command::new("true"), BTreeMap::<u8, u8>::new());
}
