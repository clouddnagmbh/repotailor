// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Acceptance tests of wave 3 that live in `rpt-app` (docs/wellen/welle-3.md). The strands moved
//! their own points into the test binaries the gate document names (`rebase`, `rebase_compare`,
//! `lease`, `stacks`, `flow`, `submodules`, `sparse`, `worktrees`, `lfs`, `hooks`, `tools`,
//! `plugins`, `hosts`); what is left here are the points across the whole wave:
//!
//! * W3-4: every wave 3 command of the class `Log` in `WRITE_COMMANDS` leaves exactly one entry
//!   in the operation log with a snapshot before it, its undo gives the state before, and the
//!   rewriting ones have a dry run that changes nothing.
//! * W3-5: principle 1. Whatever the wave writes in a repository is a ref under
//!   `refs/repotailor/`, a file under `.git/repotailor/`, or Git's own format; `git fsck` is
//!   clean; neither the remote nor a clone carries anything of RepoTailor's. The settings files
//!   of plugins and hosts live in the app's config folder, never in a repository.
//!
//! Real `git` builds the repositories and is the witness; the code under test never runs it.

mod lfs_support;
mod sync_fixture;
mod undo_support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Once};

use rpt_app::dryrun::{DryRunService, DryRuns, GitDryRun, PlainRepos};
use rpt_app::flow::{FlowConfig, FlowKind, FlowRequest, FlowService, GitFlow};
use rpt_app::lease::{self, ForcePushRequest};
use rpt_app::lfs;
use rpt_app::oplog::OperationResult;
use rpt_app::rebase::{self, GitRebase, RebaseRequest, RebaseService};
use rpt_app::stacks::{GitStacks, StackService};
use rpt_app::submodules::{
    self, GitSubmodules, SparseCheckout, SubmoduleAdd, SubmoduleService, SubmoduleUpdate,
};
use rpt_app::sync::Writer;
use rpt_app::undo::{self, Undo, WRITE_COMMANDS};
use sync_fixture::{Fixture, MemoryStore, fixture};
use tk_git::NoCredentials;
use tk_git_types::actions::GitAction;
use tk_secrets::{SecretError, SecretSlot, SecretStore};
use undo_support::{TestLog, git, git_out, log, witness, write};

fn writer() -> Writer<'static> {
    Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    }
}

// ---- the harness ------------------------------------------------------------------------------

/// Commands whose operation is logged with a snapshot and can be taken back by id, but that
/// `undo::state` does not offer as the newest undo (their changes are invisible to Git: an LFS
/// download turns pointers into content, the index keeps the same blobs).
const NOT_OFFERED: &[&str] = &["lfs_pull"];

/// Commands whose undo runs but does not give the state before byte for byte (see the report of
/// W3-4 in docs/wellen/welle-3.md).
const UNDO_NOT_EXACT: &[&str] = &["lfs_pull"];

/// A repository some scenario touched: what `.git` held before, for W3-5.
struct Kept {
    command: &'static str,
    dir: PathBuf,
    files_before: BTreeSet<String>,
    remote: Option<PathBuf>,
}

struct Gate {
    log: Arc<TestLog>,
    /// W3-4: take every operation back and compare. W3-5: leave the work standing.
    undo: bool,
    covered: BTreeSet<&'static str>,
    kept: Vec<Kept>,
    tmps: Vec<tempfile::TempDir>,
    fixtures: Vec<Fixture>,
}

impl Gate {
    fn new(undo: bool) -> Self {
        Self {
            log: log(),
            undo,
            covered: BTreeSet::new(),
            kept: Vec::new(),
            tmps: Vec::new(),
            fixtures: Vec::new(),
        }
    }

    fn tmp(&mut self) -> PathBuf {
        let t = tempfile::tempdir().unwrap();
        let p = tk_git::canonical(t.path()).unwrap();
        self.tmps.push(t);
        p
    }

    /// Runs `run` (one command) in `dir`: exactly one new log entry with a snapshot before it,
    /// offered as the undo; with `undo` taking it back gives `state` again.
    fn op(
        &mut self,
        command: &'static str,
        dir: &Path,
        remote: Option<&Path>,
        state: &dyn Fn(&Path) -> String,
        run: impl FnOnce() -> OperationResult,
    ) {
        let files_before = git_files(dir);
        let before = state(dir);
        let n = self.log.count(dir);
        let result = run();
        let ops = self.log.all(dir);
        assert_eq!(ops.len(), n + 1, "{command}: exactly one log entry");
        let op = ops.last().unwrap();
        assert_eq!(op.id, result.operation.id, "{command}");
        assert!(op.snapshot.is_some(), "{command}: a snapshot before it");
        assert!(op.undoable, "{command}: undoable");
        // Offered as the undo (⌘/Ctrl+Z). A known gap is listed in `NOT_OFFERED`.
        let offered = undo::state(dir).unwrap().undo;
        if NOT_OFFERED.contains(&command) {
            assert!(
                offered.is_none(),
                "{command} is offered now: drop it from NOT_OFFERED"
            );
        } else {
            assert_eq!(
                offered.map(|o| o.id),
                Some(op.id.clone()),
                "{command}: offered as the undo"
            );
        }
        if self.undo {
            writer().undo_operation(dir, &op.id).unwrap();
            let after = state(dir);
            if UNDO_NOT_EXACT.contains(&command) {
                eprintln!(
                    "{command}: undo ran; a.bin now: {:?}",
                    std::fs::read_to_string(dir.join("a.bin"))
                        .map(|t| t.chars().take(40).collect::<String>())
                );
                self.covered.insert(command);
                return;
            }
            assert_eq!(
                after,
                before,
                "{command}: undo gives the state before\n{}",
                undo_support::diff(&before, &after)
            );
        }
        self.covered.insert(command);
        self.kept.push(Kept {
            command,
            dir: dir.to_path_buf(),
            files_before,
            remote: remote.map(Path::to_path_buf),
        });
    }
}

/// Every file in `.git` (relative paths), without the object store.
fn git_files(dir: &Path) -> BTreeSet<String> {
    let root = dir.join(".git");
    let mut out = BTreeSet::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd {
            let p = e.unwrap().path();
            let rel = p
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel == "objects" {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(rel);
            }
        }
    }
    out
}

/// What Git itself (or a format Git or Git LFS defines) writes in `.git` while the wave works.
fn gits_own(path: &str) -> bool {
    const FILES: &[&str] = &[
        "index",
        "ORIG_HEAD",
        "FETCH_HEAD",
        "HEAD",
        "config",
        "packed-refs",
        "MERGE_HEAD",
        "MERGE_MSG",
        "MERGE_MODE",
        "AUTO_MERGE",
        "COMMIT_EDITMSG",
        "REBASE_HEAD",
        "SQUASH_MSG",
        "CHERRY_PICK_HEAD",
        "info/sparse-checkout",
        "info/exclude",
        // `extensions.worktreeConfig`, as `git sparse-checkout` sets it.
        "config.worktree",
        "refs/stash",
        "description",
    ];
    const DIRS: &[&str] = &[
        "refs/heads/",
        "refs/tags/",
        "refs/remotes/",
        "refs/repotailor/",
        "repotailor/",
        "modules/",
        "worktrees/",
        "lfs/",
        "rebase-merge/",
        "rebase-apply/",
        "hooks/",
    ];
    FILES.contains(&path)
        || DIRS.iter().any(|d| path.starts_with(d))
        || (path.starts_with("logs/") && !path.starts_with("logs/refs/repotailor/"))
        || path.ends_with(".lock")
}

fn commit(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

fn init_repo(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Ada"]);
    git(dir, &["config", "user.email", "ada@example.org"]);
    git(dir, &["config", "core.autocrlf", "false"]);
}

// ---- states: what undo must give back ---------------------------------------------------------

/// The witness of invariant 2 plus Git's rebase files (a stopped rebase is part of the state).
fn rebase_state(dir: &Path) -> String {
    let mut files = BTreeMap::new();
    if let Ok(entries) = std::fs::read_dir(dir.join(".git/rebase-merge")) {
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
    format!("{}\nrebase files: {files:#?}", witness(dir))
}

/// The witness, every file of the working tree and of the submodules' folders (the top `.git`
/// folder excluded) and the submodule status. `.git/modules/<name>` stays after an undo of an
/// update, as after `git submodule deinit`: it is the clone's cache, never part of a state.
fn submodule_state(dir: &Path) -> String {
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(rd) = std::fs::read_dir(at) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel == ".git" {
                continue;
            }
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(rel, std::fs::read(&p).unwrap_or_default());
            }
        }
    }
    let mut files = BTreeMap::new();
    walk(dir, dir, &mut files);
    format!(
        "{}\nsubmodules:\n{}files: {files:?}",
        witness(dir),
        git(dir, &["submodule", "status", "--recursive"]),
    )
}

// ---- the stores and fixtures ------------------------------------------------------------------

#[derive(Default)]
struct Store(std::sync::Mutex<std::collections::HashMap<SecretSlot, String>>);

impl SecretStore for Store {
    fn get(&self, slot: &SecretSlot) -> Result<Option<String>, SecretError> {
        Ok(self.0.lock().unwrap().get(slot).cloned())
    }
    fn set(&self, slot: &SecretSlot, value: &str) -> Result<(), SecretError> {
        self.0
            .lock()
            .unwrap()
            .insert(slot.clone(), value.to_owned());
        Ok(())
    }
    fn delete(&self, slot: &SecretSlot) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(slot);
        Ok(())
    }
}

/// `main` and `feat`; `feat` is checked out. With `conflict`, `feat 2` and `main 1` change the
/// same line of `notes.txt`.
fn rebase_scene(root: &Path, conflict: bool) -> PathBuf {
    let dir = root.join("work");
    init_repo(&dir);
    write(&dir, "README.md", "hello\n");
    write(&dir, "notes.txt", "one\ntwo\nthree\n");
    commit(&dir, "base");
    git(&dir, &["checkout", "-q", "-b", "feat"]);
    write(&dir, "b.txt", "b\n");
    commit(&dir, "feat 1");
    write(
        &dir,
        "notes.txt",
        if conflict {
            "one\nTWO feat\nthree\n"
        } else {
            "one\ntwo\nthree\nfour\n"
        },
    );
    commit(&dir, "feat 2");
    git(&dir, &["checkout", "-q", "main"]);
    write(&dir, "notes.txt", "one\nTWO main\nthree\n");
    commit(&dir, "main 1");
    git(&dir, &["checkout", "-q", "feat"]);
    dir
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

/// `main` with `shared.txt`, then `feature/a` (two commits), `feature/b` (one) on it and
/// `feature/c` (one) on that; the checkout ends on `main`. With `remote`, all pushed.
fn stack_scene(root: &Path, remote: bool) -> (PathBuf, Option<PathBuf>) {
    let dir = root.join("work");
    init_repo(&dir);
    write(&dir, "shared.txt", "base\n");
    commit(&dir, "init");
    for (branch, parent, files) in [
        ("feature/a", "main", &["a1", "a2"][..]),
        ("feature/b", "feature/a", &["b1"][..]),
        ("feature/c", "feature/b", &["c1"][..]),
    ] {
        git(&dir, &["checkout", "-q", "-b", branch, parent]);
        for f in files {
            write(&dir, &format!("{f}.txt"), format!("{f}\n"));
            commit(&dir, f);
        }
    }
    git(&dir, &["checkout", "-q", "main"]);
    let remote = remote.then(|| {
        let bare = root.join("remote.git");
        std::fs::create_dir_all(&bare).unwrap();
        git(&bare, &["init", "-q", "--bare", "-b", "main"]);
        git(&dir, &["remote", "add", "origin", bare.to_str().unwrap()]);
        git(
            &dir,
            &[
                "push",
                "-q",
                "-u",
                "origin",
                "main",
                "feature/a",
                "feature/b",
                "feature/c",
            ],
        );
        bare
    });
    (dir, remote)
}

fn track_all(s: &impl StackService, dir: &Path) {
    s.track(dir, "feature/a", "main").unwrap();
    s.track(dir, "feature/b", "feature/a").unwrap();
    s.track(dir, "feature/c", "feature/b").unwrap();
}

/// Amends the last commit of `feature/a` (a change below the stack).
fn amend_a(dir: &Path) {
    git(dir, &["checkout", "-q", "feature/a"]);
    write(dir, "a2.txt", "a2 amended\n");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "--amend", "-m", "a2, amended"]);
    git(dir, &["checkout", "-q", "main"]);
}

fn flow_repo(root: &Path) -> PathBuf {
    let dir = root.join("work");
    init_repo(&dir);
    write(&dir, "app.txt", "one\n");
    commit(&dir, "init");
    write(&dir, "app.txt", "one\ntwo\n");
    commit(&dir, "second");
    dir
}

fn sg(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "protocol.file.allow=always"];
    all.extend_from_slice(args);
    git(dir, &all)
}

/// `lib` (one file) and `app` with `lib` as the submodule `lib` (relative URL).
fn submodule_world(root: &Path) {
    init_repo(&root.join("lib"));
    write(&root.join("lib"), "l.txt", "l\n");
    commit(&root.join("lib"), "init");
    init_repo(&root.join("app"));
    write(&root.join("app"), "a.txt", "a\n");
    commit(&root.join("app"), "init");
    sg(
        &root.join("app"),
        &["submodule", "add", "-q", "../lib", "lib"],
    );
    commit(&root.join("app"), "lib");
}

fn clone_app(root: &Path, name: &str, init: bool) -> PathBuf {
    git(root, &["clone", "-q", "app", name]);
    let dir = root.join(name);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    if init {
        sg(
            &dir,
            &["submodule", "update", "-q", "--init", "--recursive"],
        );
    }
    dir
}

fn cone(dirs: &[&str]) -> SparseCheckout {
    SparseCheckout {
        enabled: true,
        cone: true,
        patterns: dirs.iter().map(|d| (*d).to_owned()).collect(),
    }
}

fn lfs_setup() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| lfs::install_credentials(Arc::new(lfs_support::TestCredentials)));
}

// ---- the scenarios: one command each ----------------------------------------------------------

fn scenarios(g: &mut Gate) {
    let w = writer();

    // -- rebase: start (finished), continue, skip, abort, pull -------------------------------
    {
        let root = g.tmp();
        let dir = rebase_scene(&root, false);
        let service = GitRebase {
            writer: &w,
            dry: None,
        };
        g.op("rebase_start", &dir, None, &rebase_state, || {
            service.start(&dir, &onto_main()).unwrap().result
        });
    }
    {
        let root = g.tmp();
        let dir = rebase_scene(&root, true);
        let service = GitRebase {
            writer: &w,
            dry: None,
        };
        let started = service.start(&dir, &onto_main()).unwrap();
        assert!(started.stopped.is_some(), "conflict stops the rebase");
        // The user resolves; the resolution is theirs, the continue is the operation.
        write(&dir, "notes.txt", "one\nTWO both\nthree\n");
        git(&dir, &["add", "notes.txt"]);
        g.op("rebase_continue", &dir, None, &rebase_state, || {
            let done = service.continue_rebase(&dir, None).unwrap();
            assert!(done.stopped.is_none());
            done.result
        });
    }
    {
        let root = g.tmp();
        let dir = rebase_scene(&root, true);
        let service = GitRebase {
            writer: &w,
            dry: None,
        };
        assert!(service.start(&dir, &onto_main()).unwrap().stopped.is_some());
        g.op("rebase_skip", &dir, None, &rebase_state, || {
            service.skip(&dir).unwrap().result
        });
    }
    {
        let root = g.tmp();
        let dir = rebase_scene(&root, true);
        let service = GitRebase {
            writer: &w,
            dry: None,
        };
        assert!(service.start(&dir, &onto_main()).unwrap().stopped.is_some());
        g.op("rebase_abort", &dir, None, &rebase_state, || {
            service.abort(&dir).unwrap()
        });
    }
    {
        let f = fixture();
        let work = f.work.clone();
        write(&work, "local.txt", "mine\n");
        w.commit(&work, "local", &["/local.txt".into()]).unwrap();
        f.they_push("theirs.txt", "theirs\n", "theirs");
        g.op("rebase_pull", &work, None, &rebase_state, || {
            rebase::run(&w, &work, &GitAction::PullRebase)
                .unwrap()
                .result
        });
        g.fixtures.push(f);
    }

    // -- lease_push ---------------------------------------------------------------------------
    {
        let f = fixture();
        let work = f.work.clone();
        git(&work, &["checkout", "-q", "-B", "feature"]);
        write(&work, "f.txt", "one\n");
        commit(&work, "feature: one");
        git(&work, &["push", "-q", "-u", "origin", "feature"]);
        write(&work, "f.txt", "one, better\n");
        git(&work, &["add", "-A"]);
        git(
            &work,
            &["commit", "-q", "--amend", "-m", "feature: one, better"],
        );
        // The plan (dry run) reads only.
        let before = witness(&work);
        let plan = lease::plan(
            &w,
            &work,
            &ForcePushRequest {
                branch: None,
                expect: String::new(),
            },
        )
        .unwrap();
        assert!(plan.plan.blocked.is_none(), "{:?}", plan.plan.blocked);
        assert!(
            !plan.overwritten.is_empty(),
            "the plan names what the remote loses"
        );
        assert_eq!(
            witness(&work),
            before,
            "the force push plan changes nothing"
        );
        let request = ForcePushRequest {
            branch: None,
            expect: plan.expect.clone(),
        };
        let remote = f.remote.clone();
        g.op("lease_push", &work, Some(&remote), &witness, || {
            lease::push(&w, &work, &request).unwrap()
        });
        g.fixtures.push(f);
    }

    // -- stacks: create, restack (with its dry run), push ---------------------------------------
    {
        let root = g.tmp();
        let (dir, _) = stack_scene(&root, false);
        let store = Store::default();
        let s = GitStacks {
            writer: &w,
            store: &store,
            pusher: None,
        };
        track_all(&s, &dir);
        g.op("stacks_create", &dir, None, &witness, || {
            s.create(&dir, "feature/d", "feature/c").unwrap()
        });
    }
    {
        let root = g.tmp();
        let (dir, _) = stack_scene(&root, false);
        let store = Store::default();
        let s = GitStacks {
            writer: &w,
            store: &store,
            pusher: None,
        };
        track_all(&s, &dir);
        amend_a(&dir);
        let before = witness(&dir);
        let git_dir = git_files(&dir);
        let dry = s.restack_plan(&dir, "feature/a").unwrap();
        assert_eq!(witness(&dir), before, "the restack dry run changes nothing");
        assert_eq!(git_files(&dir), git_dir);
        assert!(dry.blocked.is_none() && !dry.refs.is_empty(), "{dry:?}");
        g.op("stacks_restack", &dir, None, &witness, || {
            s.restack(&dir, "feature/a").unwrap()
        });
    }
    {
        let root = g.tmp();
        let (dir, remote) = stack_scene(&root, true);
        let store = Store::default();
        let s = GitStacks {
            writer: &w,
            store: &store,
            pusher: None,
        };
        track_all(&s, &dir);
        amend_a(&dir);
        s.restack(&dir, "feature/a").unwrap();
        g.op("stacks_push", &dir, remote.as_deref(), &witness, || {
            s.push(&dir, "feature/b").unwrap()
        });
    }

    // -- flow: init, start, finish ------------------------------------------------------------
    let request = FlowRequest {
        kind: FlowKind::Feature,
        name: "x".into(),
        message: None,
    };
    {
        let root = g.tmp();
        let dir = flow_repo(&root);
        let flow = GitFlow { writer: &w };
        g.op("flow_init", &dir, None, &witness, || {
            flow.init(&dir, &FlowConfig::default()).unwrap()
        });
    }
    {
        let root = g.tmp();
        let dir = flow_repo(&root);
        let flow = GitFlow { writer: &w };
        flow.init(&dir, &FlowConfig::default()).unwrap();
        g.op("flow_start", &dir, None, &witness, || {
            flow.start(&dir, &request).unwrap()
        });
    }
    {
        let root = g.tmp();
        let dir = flow_repo(&root);
        let flow = GitFlow { writer: &w };
        flow.init(&dir, &FlowConfig::default()).unwrap();
        flow.start(&dir, &request).unwrap();
        write(&dir, "x.txt", "x\n");
        commit(&dir, "x");
        g.op("flow_finish", &dir, None, &witness, || {
            flow.finish(&dir, &request).unwrap()
        });
    }

    // -- submodules: update, add, remove, commit; sparse --------------------------------------
    let s = GitSubmodules::default();
    {
        let root = g.tmp();
        submodule_world(&root);
        let dir = clone_app(&root, "ours", false);
        g.op("submodules_update", &dir, None, &submodule_state, || {
            s.update(
                &dir,
                &SubmoduleUpdate {
                    paths: Vec::new(),
                    init: true,
                    recursive: true,
                },
            )
            .unwrap()
        });
    }
    {
        let root = g.tmp();
        submodule_world(&root);
        let dir = root.join("plain");
        init_repo(&dir);
        write(&dir, "p.txt", "p\n");
        commit(&dir, "init");
        let url = root.join("lib").to_string_lossy().into_owned();
        g.op("submodules_add", &dir, None, &submodule_state, || {
            s.add(
                &dir,
                &SubmoduleAdd {
                    url,
                    path: "/libs/lib".into(),
                    branch: None,
                },
            )
            .unwrap()
        });
    }
    {
        let root = g.tmp();
        submodule_world(&root);
        let dir = clone_app(&root, "ours", true);
        g.op("submodules_remove", &dir, None, &submodule_state, || {
            s.remove(&dir, "/lib").unwrap()
        });
    }
    {
        let root = g.tmp();
        submodule_world(&root);
        let dir = clone_app(&root, "ours", true);
        let lib = dir.join("lib");
        git(&lib, &["config", "user.name", "Ada"]);
        git(&lib, &["config", "user.email", "ada@example.org"]);
        write(&lib, "l.txt", "newer\n");
        commit(&lib, "newer");
        g.op("submodules_commit", &dir, None, &submodule_state, || {
            submodules::commit_pointer(&w, &dir, &["/lib".into()], "Bump lib").unwrap()
        });
    }
    {
        let root = g.tmp();
        let dir = root.join("work");
        init_repo(&dir);
        for (p, t) in [
            ("top.txt", "1\n"),
            ("a/x", "2\n"),
            ("a/b/y", "3\n"),
            ("c/z", "4\n"),
        ] {
            write(&dir, p, t);
        }
        commit(&dir, "init");
        g.op("sparse_set", &dir, None, &submodule_state, || {
            s.set_sparse(&dir, &cone(&["a/b"])).unwrap()
        });
    }

    // -- LFS: track, untrack, pull --------------------------------------------------------------
    {
        let f = fixture();
        let work = f.work.clone();
        write(&work, ".gitattributes", "*.txt text\n");
        g.op("lfs_track", &work, None, &witness, || {
            lfs::track(&work, "*.psd").unwrap()
        });
        g.fixtures.push(f);
    }
    {
        let f = fixture();
        let work = f.work.clone();
        write(&work, ".gitattributes", "*.txt text\n");
        lfs::track(&work, "*.psd").unwrap();
        g.op("lfs_untrack", &work, None, &witness, || {
            lfs::untrack(&work, "*.psd").unwrap()
        });
        g.fixtures.push(f);
    }
    {
        lfs_setup();
        let server = lfs_support::Server::start();
        let f = fixture();
        for dir in [&f.work, &f.other] {
            git(dir, &["config", "lfs.url", &server.url()]);
        }
        write(
            &f.work,
            ".gitattributes",
            "*.bin filter=lfs diff=lfs merge=lfs -text\n",
        );
        write(&f.work, "a.bin", "binary-ish content\n");
        w.commit(
            &f.work,
            "Add a.bin",
            &["/.gitattributes".into(), "/a.bin".into()],
        )
        .unwrap();
        w.push(&f.work).unwrap();
        git(&f.other, &["pull", "-q", "--no-rebase"]);
        assert!(sync_fixture::read(&f.other, "a.bin").starts_with("version https://git-lfs"));
        let other = f.other.clone();
        g.op("lfs_pull", &other, None, &witness, || {
            lfs::pull(&other, &[]).unwrap()
        });
        g.fixtures.push(f);
    }

    // -- the merge tool ---------------------------------------------------------------------------
    #[cfg(unix)]
    {
        use rpt_app::hooks::{HookService, Hooks};
        let f = fixture();
        let work = f.work.clone();
        f.they_push(
            "README.md",
            "# App\n\nline one\nBOB\nline three\n",
            "Bob edits",
        );
        write(&work, "README.md", "# App\n\nline one\nADA\nline three\n");
        w.commit(&work, "Ada edits", &["README.md".into()]).unwrap();
        let r = w.pull(&work).unwrap();
        assert!(
            matches!(r, tk_git_types::GitPullResult::Conflicts { .. }),
            "{r:?}"
        );
        git(&work, &["config", "merge.tool", "dbl"]);
        git(
            &work,
            &[
                "config",
                "mergetool.dbl.cmd",
                "printf '# App\\n\\nline one\\nBOTH\\nline three\\n' > \"$MERGED\"",
            ],
        );
        g.op("tools_merge", &work, None, &witness, || {
            Hooks.merge(&work, "README.md", None).unwrap()
        });
        g.fixtures.push(f);
    }
}

/// The wave 3 commands of the class `Log`: each must be covered by a scenario.
fn wave3_log_commands() -> BTreeSet<&'static str> {
    const PREFIXES: [&str; 8] = [
        "rebase_",
        "lease_",
        "stacks_",
        "flow_",
        "submodules_",
        "sparse_",
        "lfs_",
        "tools_",
    ];
    WRITE_COMMANDS
        .iter()
        .filter(|(name, class)| *class == Undo::Log && PREFIXES.iter().any(|p| name.starts_with(p)))
        .map(|(name, _)| *name)
        .collect()
}

#[test]
fn w3_4_every_log_command_is_one_operation_with_snapshot_and_undo() {
    let mut g = Gate::new(true);
    scenarios(&mut g);
    let mut wanted = wave3_log_commands();
    if cfg!(not(unix)) {
        wanted.remove("tools_merge");
    }
    assert!(wanted.len() >= 20, "the table of wave 3 shrank: {wanted:?}");
    let missing: Vec<_> = wanted.difference(&g.covered).collect();
    assert!(
        missing.is_empty(),
        "Log commands without a scenario: {missing:?}"
    );
}

#[test]
fn w3_4_rewriting_commands_have_a_dry_run_that_changes_nothing() {
    log();
    let w = writer();
    let root = tempfile::tempdir().unwrap();
    let dir = rebase_scene(&tk_git::canonical(root.path()).unwrap(), false);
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
    let before = rebase_state(&dir);
    let files = git_files(&dir);
    let preview = service.preview(&dir, &onto_main()).unwrap();
    assert_eq!(
        rebase_state(&dir),
        before,
        "the rebase preview changes nothing"
    );
    assert_eq!(git_files(&dir), files, "not even a file in .git");
    assert!(
        !preview.refs.is_empty() && !preview.graph.commits.is_empty(),
        "{preview:?}"
    );
    // Accepting gives the previewed ids.
    let tip = preview
        .refs
        .iter()
        .find(|m| m.name == "refs/heads/feat")
        .and_then(|m| m.after.clone())
        .expect("feat moves");
    dry.accept(&dir, &preview.id).unwrap();
    assert_eq!(git(&dir, &["rev-parse", "feat"]).trim(), tip);
    // The restack and the force push plans are checked inside the scenarios of the test above.
    for rewriting in [
        "rebase_start",
        "rebase_pull",
        "stacks_restack",
        "lease_push",
        "flow_finish",
    ] {
        assert!(
            WRITE_COMMANDS
                .iter()
                .any(|(n, c)| *n == rewriting && *c == Undo::Log),
            "{rewriting}"
        );
    }
}

#[test]
fn w3_5_only_git_formats_and_refs_repotailor() {
    let mut g = Gate::new(false);
    scenarios(&mut g);
    let kept = std::mem::take(&mut g.kept);
    assert!(kept.len() >= 20);
    for k in &kept {
        let who = k.command;
        // Own refs only under refs/repotailor/; everything else is Git's.
        for line in git(&k.dir, &["for-each-ref", "--format=%(refname)"]).lines() {
            assert!(
                [
                    "refs/heads/",
                    "refs/tags/",
                    "refs/remotes/",
                    "refs/repotailor/"
                ]
                .iter()
                .any(|p| line.starts_with(p))
                    || line == "refs/stash",
                "{who}: a ref outside the namespaces: {line}"
            );
        }
        // Own files only under .git/repotailor/ or in a format of Git (or Git LFS).
        for f in git_files(&k.dir).difference(&k.files_before) {
            assert!(
                gits_own(f),
                "{who}: a file outside RepoTailor's places and Git's formats: .git/{f}"
            );
        }
        // The stack and flow metadata is readable with plain git.
        if let Ok(text) = std::fs::read_to_string(k.dir.join(".git/repotailor/config")) {
            let out = git_out(
                &k.dir,
                &["config", "-f", ".git/repotailor/config", "--list"],
            );
            assert!(
                out.status.success(),
                "{who}: .git/repotailor/config is no Git config:\n{text}"
            );
        }
        // `git fsck` is clean (a stopped rebase and a conflict are states, not damage).
        let fsck = git_out(&k.dir, &["fsck", "--strict", "--no-progress"]);
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&fsck.stdout),
            String::from_utf8_lossy(&fsck.stderr)
        );
        assert!(fsck.status.success(), "{who}: git fsck: {said}");
        // Dangling objects are normal (a hex id may even contain "bad"): look at the words.
        let problems: String = said
            .lines()
            .filter(|l| !l.starts_with("dangling ") && !l.starts_with("notice:"))
            .collect::<Vec<_>>()
            .join("\n");
        for bad in ["error", "missing", "broken", "bad "] {
            assert!(!problems.contains(bad), "{who}: git fsck: {said}");
        }
        // The remote carries nothing of ours, and neither does a clone.
        if let Some(remote) = &k.remote {
            assert_eq!(
                git(remote, &["for-each-ref", "refs/repotailor/"]),
                "",
                "{who}"
            );
        }
        let parent = tempfile::tempdir().unwrap();
        let copy = parent.path().join("copy");
        let out = git_out(
            parent.path(),
            &[
                "clone",
                "-q",
                "--no-local",
                k.dir.to_str().unwrap(),
                copy.to_str().unwrap(),
            ],
        );
        if out.status.success() {
            assert!(
                !copy.join(".git/repotailor").exists(),
                "{who}: clone has .git/repotailor"
            );
            for line in git(&copy, &["for-each-ref", "--format=%(refname)"]).lines() {
                assert!(!line.contains("repotailor"), "{who}: clone has {line}");
            }
        }
    }
}

#[test]
fn w3_5_plugin_and_host_settings_live_in_the_config_folder() {
    use rpt_app::hosts::{FileHosts, HostConfig, HostKind, HostService};
    use rpt_app::plugins::{PluginService, Plugins};

    let config = tempfile::tempdir().unwrap();
    let store = Arc::new(MemoryStore::default());
    let hosts = FileHosts::new(config.path(), store.clone());
    hosts
        .save(&HostConfig {
            host: "git.corp.example".into(),
            kind: HostKind::Gitea,
            api: "https://git.corp.example/api/v1".into(),
        })
        .unwrap();
    hosts.remove("git.corp.example").unwrap();
    let plugins = Plugins::open(config.path()).unwrap();
    let id = plugins
        .list()
        .unwrap()
        .first()
        .expect("a bundled plugin")
        .id
        .clone();
    plugins.set_enabled(&id, false).unwrap();
    plugins.set_enabled(&id, true).unwrap();

    // Versioned JSON files next to nothing else; no token, no database.
    let mut names: Vec<String> = std::fs::read_dir(config.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for n in &names {
        assert!(
            [
                "hosts.json",
                "hosts.json.bak",
                "plugins.json",
                "plugins.json.bak",
                "plugins"
            ]
            .contains(&n.as_str()),
            "stray file in the config folder: {n}"
        );
    }
    for f in ["hosts.json", "plugins.json"] {
        let text = std::fs::read_to_string(config.path().join(f)).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["version"], 1, "{f}");
        assert!(!text.to_lowercase().contains("token"), "{f}");
    }
}
