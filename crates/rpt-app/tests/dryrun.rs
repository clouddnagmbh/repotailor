// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 2, strand C (gate points C-1 to C-4): dry runs in memory. A dry run of every rewriting
//! action leaves `.git` and the working tree byte for byte as they were, also after discarding
//! (C-1); accepting gives exactly the preview with a backup ref, a journal entry and one entry in
//! the operation log, and is refused once the repository changed (C-2); without conflicts the
//! result's tree is the one real `git merge`/`cherry-pick`/`revert` makes (C-3); at most 8 dry
//! runs per repository live in memory, none after 10 minutes or a tab switch (C-4). Real `git`
//! builds the fixtures and is the witness; the code under test never runs it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

use rpt_app::AppError;
use rpt_app::dryrun::{
    ACCEPT_ACTION, DryRun, DryRunService, DryRuns, GitDryRun, MAX_DRY_RUNS, PlainRepos,
};
use rpt_app::oplog::{
    Operation, OperationLog, OperationResult, OperationStart, PendingOperation, Recovery,
    RecoveryChoice,
};
use rpt_app::sync::Writer;
use tk_git_types::GitIdentity;
use tk_git_types::actions::{GitAction, GitResetMode, GitUndoEntry};

// ---- fixture ----------------------------------------------------------------------------------

fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .env("GIT_AUTHOR_DATE", "1700000000 +0000")
        .env("GIT_COMMITTER_DATE", "1700000000 +0000")
        .output()
        .expect("git is installed");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit(dir: &Path, message: &str, files: &[(&str, &str)]) -> String {
    for (p, t) in files {
        write(dir, p, t);
    }
    git_in(dir, &["add", "-A"]);
    git_in(dir, &["commit", "-q", "--no-verify", "-m", message]);
    git_in(dir, &["rev-parse", "HEAD"])
}

const NOTES: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n";

/// `main` (pushed to a bare `origin`) with one more local commit, `feature` with two commits off
/// the pushed one, and `origin/main` fetched one commit ahead (pushed from another clone).
struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    work: PathBuf,
    feature_tip: String,
    pushed: String,
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let root = tk_git::canonical(tmp.path()).unwrap();
    let remote = root.join("origin.git");
    let work = root.join("work");
    std::fs::create_dir_all(&remote).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    git_in(&remote, &["init", "-q", "--bare", "-b", "main"]);
    git_in(&work, &["init", "-q", "-b", "main"]);
    git_in(&work, &["config", "user.name", "Ada"]);
    git_in(&work, &["config", "user.email", "ada@example.org"]);
    git_in(
        &work,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    let pushed = commit(
        &work,
        "init",
        &[
            ("notes.txt", NOTES),
            ("README.md", "# App\n"),
            ("bin/run.sh", "#!/bin/sh\n"),
        ],
    );
    git_in(&work, &["push", "-q", "-u", "origin", "main"]);
    git_in(&work, &["switch", "-q", "-c", "feature"]);
    commit(&work, "feature one", &[("feature.txt", "one\n")]);
    let feature_tip = commit(
        &work,
        "feature two",
        &[("notes.txt", &NOTES.replace("ten", "TEN"))],
    );
    git_in(&work, &["switch", "-q", "main"]);
    commit(&work, "main side", &[("main.txt", "main\n")]);
    // Someone else pushes to origin/main; it is fetched, not merged.
    let other = root.join("other");
    git_in(
        &root,
        &[
            "clone",
            "-q",
            remote.to_str().unwrap(),
            other.to_str().unwrap(),
        ],
    );
    git_in(&other, &["config", "user.name", "Bo"]);
    git_in(&other, &["config", "user.email", "bo@example.org"]);
    commit(&other, "theirs", &[("README.md", "# App\nfrom Bo\n")]);
    git_in(&other, &["push", "-q", "origin", "main"]);
    git_in(&work, &["fetch", "-q", "origin"]);
    Fixture {
        _tmp: tmp,
        root,
        work,
        feature_tip,
        pushed,
    }
}

impl Fixture {
    fn git(&self, args: &[&str]) -> String {
        git_in(&self.work, args)
    }
    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }
    /// A copy of the working tree (with `.git`), for real `git` to run the same action.
    fn copy(&self, name: &str) -> PathBuf {
        let to = self.root.join(name);
        copy_dir(&self.work, &to);
        to
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let p = e.path();
        let t = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &t);
        } else {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

/// Every byte under `dir`, `.git` included.
fn bytes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, std::fs::read(&p).unwrap());
            }
        }
    }
    out
}

fn assert_unchanged(before: &BTreeMap<String, Vec<u8>>, dir: &Path, what: &str) {
    let after = bytes(dir);
    let changed: Vec<&String> = before
        .keys()
        .chain(after.keys())
        .filter(|k| before.get(*k) != after.get(*k))
        .collect();
    assert!(changed.is_empty(), "{what} changed {changed:?}");
}

// ---- an operation log in memory (strand A builds the real one) -------------------------------

#[derive(Default)]
struct MemoryLog {
    done: Mutex<Vec<Operation>>,
}

impl OperationLog for MemoryLog {
    fn begin(&self, _: &Path, start: OperationStart) -> Result<PendingOperation, AppError> {
        Ok(PendingOperation {
            id: format!("op-{}", self.done.lock().unwrap().len() + 1),
            start,
            time: 0,
            worktree: "main".into(),
            snapshot: Some("refs/repotailor/snapshots/main/0-1".into()),
            kit_undo: Vec::new(),
        })
    }
    fn step(&self, p: &mut PendingOperation, undo: Option<&GitUndoEntry>) -> Result<(), AppError> {
        if let Some(u) = undo {
            p.kit_undo.push(u.id.clone());
        }
        Ok(())
    }
    fn finish(&self, p: PendingOperation, summary: &str) -> Result<Operation, AppError> {
        let op = Operation {
            id: p.id,
            action: p.start.action,
            summary: summary.into(),
            time: 0,
            source: p.start.source,
            worktree: p.worktree,
            refs: Vec::new(),
            files: Vec::new(),
            snapshot: p.snapshot,
            kit_undo: p.kit_undo,
            actor: None,
            undoes: None,
            undoable: true,
            interrupted: false,
            stale: None,
        };
        self.done.lock().unwrap().push(op.clone());
        Ok(op)
    }
    fn list(&self, _: &Path, _: Option<&str>, _: u32) -> Result<Vec<Operation>, AppError> {
        Ok(self.done.lock().unwrap().clone())
    }
    fn get(&self, _: &Path, id: &str) -> Result<Option<Operation>, AppError> {
        Ok(self
            .done
            .lock()
            .unwrap()
            .iter()
            .find(|o| o.id == id)
            .cloned())
    }
    fn recovery(&self, _: &Path) -> Result<Option<Recovery>, AppError> {
        Ok(None)
    }
    fn resolve_recovery(
        &self,
        _: &Path,
        _: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError> {
        Ok(None)
    }
}

fn writer() -> Writer<'static> {
    Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &tk_git::NoCredentials,
        identity: Some(GitIdentity {
            name: "Ada".into(),
            email: "ada@example.org".into(),
        }),
        unsaved: false,
    }
}

struct Env {
    runs: DryRuns,
    log: MemoryLog,
    repos: PlainRepos,
}

impl Env {
    fn new() -> Self {
        Self::with(DryRuns::new())
    }
    fn with(runs: DryRuns) -> Self {
        Self {
            runs,
            log: MemoryLog::default(),
            repos: PlainRepos {
                identity: writer().identity,
            },
        }
    }
    fn service(&self) -> GitDryRun<'_> {
        GitDryRun {
            runs: &self.runs,
            repos: &self.repos,
            log: &self.log,
        }
    }
    fn run(&self, f: &Fixture, action: &GitAction) -> DryRun {
        self.service()
            .run(&f.work, action)
            .unwrap_or_else(|e| panic!("{action:?}: {e}"))
    }
}

fn act(json: &str) -> GitAction {
    serde_json::from_str(json).unwrap_or_else(|e| panic!("{json}: {e}"))
}

/// The rewriting actions of gate point C-1 on the fixture (each runs on the fixture as it is).
fn actions(f: &Fixture) -> Vec<GitAction> {
    vec![
        act(r#"{"action":"merge","from":"feature"}"#),
        act(r#"{"action":"pull"}"#),
        act(&format!(
            r#"{{"action":"cherry-pick","commit":"{}"}}"#,
            f.feature_tip
        )),
        act(r#"{"action":"revert","commit":"HEAD"}"#),
        GitAction::Reset {
            target: f.pushed.clone(),
            mode: GitResetMode::KeepChanges,
        },
        GitAction::Reset {
            target: f.pushed.clone(),
            mode: GitResetMode::Discard,
        },
        act(r#"{"action":"amend","message":"main side, reworded"}"#),
        act(&format!(
            r#"{{"action":"rewrite","branch":"feature","tip":"{}","summary":"Drop the last commit"}}"#,
            f.pushed
        )),
        act(r#"{"action":"delete-branch","name":"feature","force":true}"#),
        act(r#"{"action":"commit","message":"More","paths":["/main.txt","/new.txt"]}"#),
    ]
}

// ---- C-1 --------------------------------------------------------------------------------------

#[test]
fn c1_a_dry_run_leaves_git_and_the_working_tree_byte_for_byte() {
    let f = fixture();
    // Uncommitted work too: an untracked file (commit and reset see it).
    write(&f.work, "new.txt", "new\n");
    let env = Env::new();
    for action in actions(&f) {
        let before = bytes(&f.work);
        let dry = env.run(&f, &action);
        assert!(dry.blocked.is_none(), "{action:?}: {:?}", dry.blocked);
        assert!(!dry.refs.is_empty(), "{action:?}");
        for m in &dry.refs {
            // Real ids: full hex for every value that exists afterwards.
            if let Some(a) = &m.after {
                assert_eq!(a.len(), 40, "{action:?}: {m:?}");
            }
        }
        assert!(!dry.graph.refs.is_empty(), "{action:?}");
        for file in &dry.files {
            env.service()
                .file_diff(&f.work, &dry.id, &file.path)
                .unwrap_or_else(|e| panic!("{action:?} {}: {e}", file.path));
        }
        assert_unchanged(&before, &f.work, &format!("{action:?}"));
        env.service().discard(&f.work, &dry.id).unwrap();
        assert_unchanged(&before, &f.work, &format!("discarding {action:?}"));
    }
    // A changed file: a reset that discards it and a commit of it.
    write(&f.work, "main.txt", "main, edited\n");
    for action in [
        GitAction::Reset {
            target: f.pushed.clone(),
            mode: GitResetMode::Discard,
        },
        act(r#"{"action":"commit","message":"Edit","paths":["/main.txt"]}"#),
    ] {
        let before = bytes(&f.work);
        let dry = env.run(&f, &action);
        assert!(dry.blocked.is_none() && !dry.files.is_empty(), "{action:?}");
        assert_unchanged(&before, &f.work, &format!("{action:?} with a changed file"));
    }
    // A conflict is named and nothing changes either.
    commit(
        &f.work,
        "ours",
        &[("notes.txt", "ours\n"), ("main.txt", "main\n")],
    );
    let before_conflict = bytes(&f.work);
    let dry = env.run(&f, &act(r#"{"action":"merge","from":"feature"}"#));
    assert_eq!(dry.conflicts, ["/notes.txt"]);
    assert!(!dry.exact);
    assert_unchanged(&before_conflict, &f.work, "conflicting merge");
}

#[test]
fn c1_the_preview_shows_the_result_graph_and_files() {
    let f = fixture();
    let env = Env::new();
    let dry = env.run(&f, &act(r#"{"action":"merge","from":"feature"}"#));
    let new = dry.refs[0].after.clone().unwrap();
    assert_eq!(dry.refs[0].name, "refs/heads/main");
    assert_eq!(dry.refs[0].before.as_deref(), Some(f.head().as_str()));
    let top = &dry.graph.commits[0];
    assert_eq!(top.commit.oid, new);
    assert_eq!(top.parents, [f.head(), f.feature_tip.clone()]);
    assert_eq!(dry.graph.head.as_deref(), Some(new.as_str()));
    let main = dry
        .graph
        .refs
        .iter()
        .find(|r| r.full == "refs/heads/main")
        .unwrap();
    assert_eq!(main.target, new);
    let paths: Vec<&str> = dry.files.iter().map(|x| x.path.as_str()).collect();
    assert_eq!(paths, ["/feature.txt", "/notes.txt"]);
    let diff = env
        .service()
        .file_diff(&f.work, &dry.id, "/notes.txt")
        .unwrap();
    assert!(
        diff.hunks
            .iter()
            .flat_map(|h| &h.lines)
            .any(|l| l.text.contains("TEN"))
    );
    // A reset leaves commits behind; the backup keeps them.
    let dry = env.run(
        &f,
        &GitAction::Reset {
            target: f.pushed.clone(),
            mode: GitResetMode::KeepChanges,
        },
    );
    assert_eq!(dry.left_behind, [f.head()]);
}

// ---- C-2 --------------------------------------------------------------------------------------

#[test]
fn c2_accepting_reproduces_the_preview_exactly() {
    let f = fixture();
    write(&f.work, "new.txt", "new\n");
    let env = Env::new();
    for json in [
        r#"{"action":"merge","from":"feature"}"#,
        r#"{"action":"amend","message":"reworded"}"#,
        r#"{"action":"commit","message":"Add new","paths":["/new.txt"]}"#,
        r#"{"action":"pull"}"#,
    ] {
        let dry = env.run(&f, &act(json));
        assert!(dry.exact, "{json}");
        let done = env.service().accept(&f.work, &dry.id).unwrap();
        // Same ids as the preview.
        for m in &dry.refs {
            let now = git_in(
                &f.work,
                &["for-each-ref", "--format=%(objectname)", &m.name],
            );
            assert_eq!(Some(now), m.after.clone(), "{json}: {}", m.name);
        }
        assert_eq!(f.head(), dry.graph.head.clone().unwrap(), "{json}");
        // Backup, journal and one operation in the log, listing the kit step.
        let entry = rpt_app::sync::last_action(&f.work).unwrap().unwrap();
        assert!(!entry.backups.is_empty(), "{json}");
        for b in &entry.backups {
            git_in(&f.work, &["rev-parse", "--verify", b]);
        }
        assert_eq!(done.operation.action, ACCEPT_ACTION);
        assert_eq!(done.operation.kit_undo, std::slice::from_ref(&entry.id));
        // The files are the preview's result.
        assert_eq!(
            f.git(&["status", "--porcelain", "--untracked-files=no"]),
            "",
            "{json}"
        );
        // The dry run is gone once accepted.
        assert!(env.service().accept(&f.work, &dry.id).is_err());
        git_in(&f.work, &["fsck", "--no-dangling"]);
    }
    assert_eq!(env.log.done.lock().unwrap().len(), 4);
}

#[test]
fn c2_a_changed_repository_is_refused_and_a_new_dry_run_works() {
    let f = fixture();
    let env = Env::new();
    let merge = act(r#"{"action":"merge","from":"feature"}"#);
    // A file edited since the dry run.
    let dry = env.run(&f, &merge);
    write(&f.work, "README.md", "# App\nedited\n");
    let before = bytes(&f.work);
    let e = env.service().accept(&f.work, &dry.id).unwrap_err();
    assert!(e.to_string().contains("Try it again"), "{e}");
    assert_unchanged(&before, &f.work, "a refused accept");
    assert!(env.log.done.lock().unwrap().is_empty());
    // A branch moved since (a commit on the command line).
    git_in(&f.work, &["checkout", "--", "README.md"]);
    let dry = env.run(&f, &merge);
    commit(&f.work, "newer", &[("other.txt", "x\n")]);
    let before = bytes(&f.work);
    assert!(env.service().accept(&f.work, &dry.id).is_err());
    assert_unchanged(&before, &f.work, "a refused accept");
    // A new dry run is accepted.
    let dry = env.run(&f, &merge);
    env.service().accept(&f.work, &dry.id).unwrap();
    assert_eq!(f.head(), dry.refs[0].after.clone().unwrap());
}

#[test]
fn c2_undo_of_an_accepted_dry_run_restores_everything() {
    let f = fixture();
    write(&f.work, "new.txt", "untracked\n");
    let env = Env::new();
    let refs = f.git(&[
        "for-each-ref",
        "--format=%(refname) %(objectname)",
        "refs/heads",
    ]);
    let files = bytes(&f.work)
        .into_iter()
        .filter(|(k, _)| !k.starts_with(".git/"))
        .collect::<BTreeMap<_, _>>();
    let dry = env.run(
        &f,
        &GitAction::Reset {
            target: f.pushed.clone(),
            mode: GitResetMode::Discard,
        },
    );
    env.service().accept(&f.work, &dry.id).unwrap();
    assert_eq!(f.head(), f.pushed);
    let entry = rpt_app::sync::last_action(&f.work).unwrap().unwrap();
    writer().undo(&f.work, &entry.id).unwrap();
    assert_eq!(
        f.git(&[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/heads"
        ]),
        refs
    );
    let now = bytes(&f.work)
        .into_iter()
        .filter(|(k, _)| !k.starts_with(".git/"))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(now, files);
}

// ---- C-3 --------------------------------------------------------------------------------------

#[test]
fn c3_dry_run_trees_equal_real_git() {
    for (json, real) in [
        (
            r#"{"action":"merge","from":"feature"}"#.to_owned(),
            vec!["merge", "--no-edit", "-q", "feature"],
        ),
        (
            r#"{"action":"revert","commit":"HEAD"}"#.to_owned(),
            vec!["revert", "--no-edit", "HEAD"],
        ),
    ] {
        let f = fixture();
        let theirs = f.copy("real");
        git_in(&theirs, &real);
        compare(&f, &theirs, &json);
    }
    let f = fixture();
    let theirs = f.copy("real");
    let tip = f.feature_tip.clone();
    git_in(&theirs, &["cherry-pick", &tip]);
    compare(
        &f,
        &theirs,
        &format!(r#"{{"action":"cherry-pick","commit":"{tip}"}}"#),
    );
}

/// Accepts the dry run of `json` in `f` and compares the tree with `git`'s in `theirs`.
fn compare(f: &Fixture, theirs: &Path, json: &str) {
    let env = Env::new();
    let dry = env.run(f, &act(json));
    assert!(dry.conflicts.is_empty() && dry.exact, "{json}");
    env.service().accept(&f.work, &dry.id).unwrap();
    assert_eq!(
        f.git(&["rev-parse", "HEAD^{tree}"]),
        git_in(theirs, &["rev-parse", "HEAD^{tree}"]),
        "{json}"
    );
    assert_eq!(
        f.git(&["rev-list", "--parents", "-n1", "HEAD"])
            .split(' ')
            .count(),
        git_in(theirs, &["rev-list", "--parents", "-n1", "HEAD"])
            .split(' ')
            .count(),
        "{json}: parents"
    );
}

// ---- C-4 --------------------------------------------------------------------------------------

#[test]
fn c4_dry_runs_live_in_memory_only() {
    let f = fixture();
    let env = Env::new();
    let before = bytes(&f.work);
    let merge = act(r#"{"action":"merge","from":"feature"}"#);
    let ids: Vec<String> = (0..MAX_DRY_RUNS + 2)
        .map(|_| env.run(&f, &merge).id)
        .collect();
    // At most 8, the oldest go first.
    assert_eq!(env.runs.ids(&f.work), ids[2..]);
    assert!(env.service().accept(&f.work, &ids[0]).is_err());
    // Nothing of them on disk.
    assert_unchanged(&before, &f.work, "ten dry runs");
    // A tab switch drops the dry runs of every other repository.
    env.runs.keep_only(Some(&f.work));
    assert_eq!(env.runs.len(), MAX_DRY_RUNS);
    env.runs.keep_only(Some(Path::new("/elsewhere")));
    assert!(env.runs.is_empty());
    // After their lifetime they are gone.
    let short = Env::with(DryRuns::with_max_age(Duration::from_millis(50)));
    let dry = short.run(&f, &merge);
    assert_eq!(short.runs.len(), 1);
    std::thread::sleep(Duration::from_millis(120));
    assert!(short.runs.is_empty());
    assert!(short.service().accept(&f.work, &dry.id).is_err());
    assert_unchanged(&before, &f.work, "expired dry runs");
}

#[test]
fn actions_without_a_dry_run_are_refused() {
    let f = fixture();
    let env = Env::new();
    let e = env
        .service()
        .run(&f.work, &act(r#"{"action":"push"}"#))
        .unwrap_err();
    assert!(matches!(e, AppError::Unsupported { .. }), "{e}");
}
