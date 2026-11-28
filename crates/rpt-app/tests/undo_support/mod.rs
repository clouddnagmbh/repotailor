// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Shared by the undo tests of wave 2 (strand B): the operation log they run on (`log()`:
//! strand A's `GitOperationLog`, or with `RPT_UNDO_LOG=memory` `MemoryLog`, a stand-in that
//! keeps the operations in memory but takes a real snapshot ref before each one); a seeded generator of repositories (built with `git fast-import`, one
//! process per history); and the witness of undo invariant 2, read with real `git` only (the
//! comparison tool of the tests, never needed by the app).

#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use rpt_app::AppError;
use rpt_app::oplog::{
    Operation, OperationLog, OperationResult, OperationStart, PendingOperation, Recovery,
    RecoveryChoice,
};
use tk_git::state::{CaptureOptions, RefState, RefValue};
use tk_git_types::actions::{GitRefMove, GitUndoEntry};

// ---- real git ---------------------------------------------------------------------------------

pub fn git_out(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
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
        .expect("git is installed")
}

/// `git` that must succeed; its output, untrimmed.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = git_out(dir, args);
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn write(dir: &Path, rel: &str, bytes: impl AsRef<[u8]>) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// The files of a merge, cherry-pick or revert in progress.
const MERGE_FILES: [&str; 6] = [
    "MERGE_HEAD",
    "MERGE_MSG",
    "MERGE_MODE",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "AUTO_MERGE",
];

/// What undo invariant 2 compares, through real `git`: every ref (without RepoTailor's and
/// RequestTailor's own), `HEAD`, the index with modes, ids and stages, the status, the stash
/// list, `.git/config`, the merge files, and the bytes (and executable bit) of every file.
pub fn witness(dir: &Path) -> String {
    let refs: String = git(dir, &["for-each-ref", "--format=%(objectname) %(refname)"])
        .lines()
        .filter(|l| !l.contains(" refs/repotailor/") && !l.contains(" refs/requesttailor/"))
        .map(|l| format!("{l}\n"))
        .collect();
    let symbolic = git_out(dir, &["symbolic-ref", "-q", "HEAD"]);
    let head = format!(
        "{} {}",
        String::from_utf8_lossy(&symbolic.stdout).trim(),
        git(dir, &["rev-parse", "HEAD"]).trim()
    );
    let index = git(dir, &["ls-files", "-s"]);
    let status = git(
        dir,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=all",
        ],
    );
    let stash = git(dir, &["stash", "list", "--format=%H %gs"]);
    let git_dir = dir.join(".git");
    let config = std::fs::read_to_string(git_dir.join("config")).unwrap_or_default();
    let mut merge = String::new();
    for f in MERGE_FILES {
        if let Ok(b) = std::fs::read(git_dir.join(f)) {
            merge.push_str(&format!("{f}: {:?}\n", String::from_utf8_lossy(&b)));
        }
    }
    let mut files = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            if e.file_name() == ".git" {
                continue;
            }
            let p = e.path();
            let meta = std::fs::symlink_metadata(&p).unwrap();
            if meta.is_dir() {
                stack.push(p);
            } else {
                let rel = p
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                files.insert(rel, (executable(&meta), std::fs::read(&p).unwrap()));
            }
        }
    }
    format!(
        "refs:\n{refs}HEAD: {head}\nindex:\n{index}status:\n{status}stash:\n{stash}config:\n{config}merge:\n{merge}files: {files:?}"
    )
}

#[cfg(unix)]
fn executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn executable(_meta: &std::fs::Metadata) -> bool {
    false
}

/// Lines that differ between two witnesses (for readable failures).
pub fn diff(a: &str, b: &str) -> String {
    let (la, lb): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    let mut out = String::new();
    for l in &la {
        if !lb.contains(l) {
            out.push_str(&format!("- {}\n", short(l)));
        }
    }
    for l in &lb {
        if !la.contains(l) {
            out.push_str(&format!("+ {}\n", short(l)));
        }
    }
    out
}

fn short(l: &str) -> String {
    if l.len() > 400 {
        format!("{}…", &l[..l.floor_char_boundary(400)])
    } else {
        l.to_owned()
    }
}

// ---- the operation log, faked -----------------------------------------------------------------

/// Strand A's operation log, faked: operations in memory (newest last), a real snapshot ref
/// (`refs/repotailor/snapshots/main/<unix>-<n>`, a commit of the working files) before each one,
/// the refs it moved, its kit steps, and `stale` through `rpt_app::undo::staleness` when read.
#[derive(Default)]
pub struct MemoryLog {
    ops: Mutex<HashMap<PathBuf, Vec<Operation>>>,
    before: Mutex<HashMap<String, RefState>>,
    running: Mutex<HashMap<PathBuf, String>>,
}

static SEQ: AtomicU32 = AtomicU32::new(0);

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn key(worktree: &Path) -> PathBuf {
    tk_git::canonical(worktree).unwrap_or_else(|_| worktree.to_path_buf())
}

fn own(name: &str) -> bool {
    name.starts_with("refs/repotailor/") || name.starts_with("refs/requesttailor/")
}

fn ref_moves(before: &RefState, after: &RefState) -> Vec<GitRefMove> {
    let peel = |s: &RefState, v: Option<&RefValue>| match v {
        Some(RefValue::Id(id)) => Some(id.clone()),
        Some(RefValue::Symbolic(n)) => match s.refs.get(n) {
            Some(RefValue::Id(id)) => Some(id.clone()),
            _ => None,
        },
        None => None,
    };
    let mut out = Vec::new();
    if before.head != after.head || before.head_id() != after.head_id() {
        out.push(GitRefMove {
            name: "HEAD".into(),
            before: before.head_id().map(str::to_owned),
            after: after.head_id().map(str::to_owned),
        });
    }
    let mut names: Vec<&String> = before.refs.keys().chain(after.refs.keys()).collect();
    names.sort();
    names.dedup();
    for n in names {
        if own(n) {
            continue;
        }
        let (b, a) = (before.refs.get(n), after.refs.get(n));
        if b != a {
            out.push(GitRefMove {
                name: n.clone(),
                before: peel(before, b),
                after: peel(after, a),
            });
        }
    }
    out
}

impl MemoryLog {
    /// Every operation of `worktree`, oldest first.
    pub fn all(&self, worktree: &Path) -> Vec<Operation> {
        self.ops
            .lock()
            .unwrap()
            .get(&key(worktree))
            .cloned()
            .unwrap_or_default()
    }

    pub fn count(&self, worktree: &Path) -> usize {
        self.all(worktree).len()
    }
}

impl OperationLog for MemoryLog {
    fn begin(&self, worktree: &Path, start: OperationStart) -> Result<PendingOperation, AppError> {
        let k = key(worktree);
        let repo = rpt_app::git::open(worktree)?;
        let id = format!("{}-{}", now(), SEQ.fetch_add(1, Ordering::Relaxed) + 1);
        {
            let mut running = self.running.lock().unwrap();
            if running.contains_key(&k) {
                return Err(AppError::Git {
                    message: "Another operation is still running here.".into(),
                });
            }
            running.insert(k, id.clone());
        }
        let state = repo.ref_state()?;
        let ws = repo.capture_working_state(&CaptureOptions::default())?;
        let parents: Vec<String> = ws.head.iter().cloned().collect();
        let commit = repo.write_record_commit(&ws.files, &parents, "snapshot before")?;
        let (unix, n) = id.split_once('-').unwrap();
        let name = rpt_app::oplog::snapshot_ref(
            rpt_app::oplog::MAIN_WORKTREE,
            unix.parse().unwrap(),
            n.parse().unwrap(),
        );
        repo.set_own_ref(&name, Some(&commit), None)?;
        self.before.lock().unwrap().insert(id.clone(), state);
        Ok(PendingOperation {
            id,
            start,
            time: now(),
            worktree: rpt_app::oplog::MAIN_WORKTREE.into(),
            snapshot: Some(name),
            kit_undo: Vec::new(),
        })
    }

    fn step(
        &self,
        pending: &mut PendingOperation,
        undo: Option<&GitUndoEntry>,
    ) -> Result<(), AppError> {
        if let Some(e) = undo {
            pending.kit_undo.push(e.id.clone());
        }
        Ok(())
    }

    fn finish(&self, pending: PendingOperation, summary: &str) -> Result<Operation, AppError> {
        // The worktree of the pending operation: the one that runs it.
        let k = {
            let mut running = self.running.lock().unwrap();
            let k = running
                .iter()
                .find(|(_, id)| **id == pending.id)
                .map(|(k, _)| k.clone())
                .expect("finish of a running operation");
            running.remove(&k);
            k
        };
        let before = self.before.lock().unwrap().remove(&pending.id).unwrap();
        let after = rpt_app::git::open(&k)?.ref_state()?;
        let op = Operation {
            id: pending.id,
            action: pending.start.action,
            summary: summary.to_owned(),
            time: now(),
            source: pending.start.source,
            worktree: pending.worktree,
            refs: ref_moves(&before, &after),
            files: Vec::new(),
            undoable: pending.snapshot.is_some(),
            snapshot: pending.snapshot,
            kit_undo: pending.kit_undo,
            actor: pending.start.actor.clone(),
            undoes: pending.start.undoes,
            interrupted: false,
            stale: None,
        };
        self.ops
            .lock()
            .unwrap()
            .entry(k)
            .or_default()
            .push(op.clone());
        Ok(op)
    }

    fn list(
        &self,
        worktree: &Path,
        before: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Operation>, AppError> {
        let mut ops: Vec<Operation> = self.all(worktree).into_iter().rev().collect();
        if let Some(b) = before {
            let at = ops
                .iter()
                .position(|o| o.id == b)
                .map_or(ops.len(), |i| i + 1);
            ops.drain(..at);
        }
        ops.truncate(limit as usize);
        for op in &mut ops {
            op.stale = rpt_app::undo::staleness(worktree, op)?;
        }
        Ok(ops)
    }

    fn get(&self, worktree: &Path, id: &str) -> Result<Option<Operation>, AppError> {
        let Some(mut op) = self.all(worktree).into_iter().find(|o| o.id == id) else {
            return Ok(None);
        };
        op.stale = rpt_app::undo::staleness(worktree, &op)?;
        Ok(Some(op))
    }

    fn recovery(&self, _worktree: &Path) -> Result<Option<Recovery>, AppError> {
        Ok(None)
    }

    fn resolve_recovery(
        &self,
        _worktree: &Path,
        _choice: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError> {
        Ok(None)
    }
}

/// The log the undo tests run on: strand A's `GitOperationLog`, the one the app installs (the
/// default), or with `RPT_UNDO_LOG=memory` the fake above (the undo engine without the log).
pub enum TestLog {
    Real(rpt_app::oplog::GitOperationLog),
    Memory(MemoryLog),
}

impl TestLog {
    fn inner(&self) -> &dyn OperationLog {
        match self {
            TestLog::Real(l) => l,
            TestLog::Memory(l) => l,
        }
    }

    /// Every operation of `worktree`, oldest first.
    pub fn all(&self, worktree: &Path) -> Vec<Operation> {
        match self {
            TestLog::Memory(l) => l.all(worktree),
            TestLog::Real(l) => {
                let mut ops = l.list(worktree, None, u32::MAX).unwrap();
                ops.reverse();
                ops
            }
        }
    }

    pub fn count(&self, worktree: &Path) -> usize {
        self.all(worktree).len()
    }
}

impl OperationLog for TestLog {
    fn begin(&self, worktree: &Path, start: OperationStart) -> Result<PendingOperation, AppError> {
        self.inner().begin(worktree, start)
    }
    fn step(
        &self,
        pending: &mut PendingOperation,
        undo: Option<&GitUndoEntry>,
    ) -> Result<(), AppError> {
        self.inner().step(pending, undo)
    }
    fn finish(&self, pending: PendingOperation, summary: &str) -> Result<Operation, AppError> {
        self.inner().finish(pending, summary)
    }
    fn list(
        &self,
        worktree: &Path,
        before: Option<&str>,
        limit: u32,
    ) -> Result<Vec<Operation>, AppError> {
        self.inner().list(worktree, before, limit)
    }
    fn get(&self, worktree: &Path, id: &str) -> Result<Option<Operation>, AppError> {
        self.inner().get(worktree, id)
    }
    fn recovery(&self, worktree: &Path) -> Result<Option<Recovery>, AppError> {
        self.inner().recovery(worktree)
    }
    fn resolve_recovery(
        &self,
        worktree: &Path,
        choice: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError> {
        self.inner().resolve_recovery(worktree, choice)
    }
}

/// The log of this test process, installed once in every slot, as the app does with strand A's.
pub fn log() -> Arc<TestLog> {
    static LOG: OnceLock<Arc<TestLog>> = OnceLock::new();
    LOG.get_or_init(|| {
        let log = Arc::new(match std::env::var("RPT_UNDO_LOG").as_deref() {
            Ok("memory") => TestLog::Memory(MemoryLog::default()),
            _ => TestLog::Real(rpt_app::oplog::GitOperationLog::default()),
        });
        rpt_app::undo::install_operation_log(log.clone());
        rpt_app::parking::set_operation_log(Some(log.clone()));
        log
    })
    .clone()
}

// ---- the generator ----------------------------------------------------------------------------

/// SplitMix64: small, fast and the same on every machine, so a seed always gives the same case.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// True with `percent` %.
    pub fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    /// A random non-empty subset (in the order given).
    pub fn some<T: Clone>(&mut self, items: &[T]) -> Vec<T> {
        loop {
            let out: Vec<T> = items.iter().filter(|_| self.chance(50)).cloned().collect();
            if !out.is_empty() || items.is_empty() {
                return out;
            }
        }
    }
}

/// The tracked files a history may use (spaces, folders, a dash; one may be executable).
pub const TRACKED: [&str; 8] = [
    "README.md",
    "a.txt",
    "src/lib.rs",
    "src/deep/notes.txt",
    "docs/with space.txt",
    "data.bin",
    "run-me.sh",
    "z.txt",
];

/// Paths that only ever appear untracked.
pub const UNTRACKED: [&str; 4] = [
    "new.txt",
    "new/inner.txt",
    "src/fresh.rs",
    "scratch file.md",
];

/// Text: 1 to 12 lines, sometimes with Windows line ends or without a last line end.
pub fn text(rng: &mut Rng) -> Vec<u8> {
    let n = 1 + rng.below(12);
    let crlf = rng.chance(10);
    let mut out = String::new();
    for i in 0..n {
        out.push_str(&format!("line {i} {}", rng.below(1000)));
        if i + 1 < n || !rng.chance(15) {
            out.push_str(if crlf { "\r\n" } else { "\n" });
        }
    }
    out.into_bytes()
}

/// `old` with a few lines changed, added or removed (so patches have hunks to choose from).
pub fn edit(rng: &mut Rng, old: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(old).into_owned();
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    let edits = 1 + rng.below(4);
    for _ in 0..edits {
        let at = rng.below(lines.len() + 1);
        match rng.below(3) {
            0 if at < lines.len() => {
                lines[at] = format!("changed {}\n", rng.below(1000));
            }
            1 if at < lines.len() && lines.len() > 1 => {
                lines.remove(at);
            }
            _ => lines.insert(at, format!("added {}\n", rng.below(1000))),
        }
    }
    let out = lines.concat().into_bytes();
    if out == old {
        let mut out = old.to_vec();
        out.extend_from_slice(b"one more\n");
        out
    } else {
        out
    }
}

pub fn content(rng: &mut Rng, path: &str) -> Vec<u8> {
    if path.ends_with(".bin") {
        let n = 4 + rng.below(60);
        (0..n).map(|_| rng.next() as u8).chain([0u8]).collect()
    } else {
        text(rng)
    }
}

/// A file at a commit: mode (`100644`/`100755`) and bytes.
pub type Tree = BTreeMap<String, (u32, Vec<u8>)>;

/// A history written with one `git fast-import`: commits on branches, by marks.
#[derive(Default)]
pub struct Import {
    stream: Vec<u8>,
    marks: u32,
    pub trees: HashMap<u32, Tree>,
    time: i64,
}

impl Import {
    /// A commit on `branch` with parents `from` (marks; none: a root) setting the files to
    /// `tree`. Returns its mark.
    pub fn commit(&mut self, branch: &str, parents: &[u32], tree: &Tree, message: &str) -> u32 {
        self.marks += 1;
        self.time += 60;
        let mark = self.marks;
        let t = 1_700_000_000 + self.time;
        let s = &mut self.stream;
        s.extend_from_slice(format!("commit refs/heads/{branch}\nmark :{mark}\n").as_bytes());
        s.extend_from_slice(format!("author Ada <ada@example.org> {t} +0000\n").as_bytes());
        s.extend_from_slice(format!("committer Ada <ada@example.org> {t} +0000\n").as_bytes());
        s.extend_from_slice(format!("data {}\n{message}\n", message.len()).as_bytes());
        if let Some((first, rest)) = parents.split_first() {
            s.extend_from_slice(format!("from :{first}\n").as_bytes());
            for p in rest {
                s.extend_from_slice(format!("merge :{p}\n").as_bytes());
            }
        }
        s.extend_from_slice(b"deleteall\n");
        for (path, (mode, bytes)) in tree {
            s.extend_from_slice(
                format!("M {mode:o} inline \"{path}\"\ndata {}\n", bytes.len()).as_bytes(),
            );
            s.extend_from_slice(bytes);
            s.push(b'\n');
        }
        s.push(b'\n');
        self.trees.insert(mark, tree.clone());
        mark
    }

    /// A light tag.
    pub fn tag(&mut self, name: &str, mark: u32) {
        self.stream
            .extend_from_slice(format!("reset refs/tags/{name}\nfrom :{mark}\n\n").as_bytes());
    }

    /// Writes the history into the repository at `dir`.
    pub fn run(&self, dir: &Path) {
        let mut child = Command::new("git")
            .args(["fast-import", "--quiet", "--done"])
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(&self.stream).unwrap();
        stdin.write_all(b"done\n").unwrap();
        drop(stdin);
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "fast-import: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// A tree derived from `base`: 1 to 3 files changed or added, sometimes one removed.
pub fn change_tree(rng: &mut Rng, base: &Tree, only: &[&str]) -> Tree {
    let mut tree = base.clone();
    let n = 1 + rng.below(3);
    for _ in 0..n {
        let path = *rng.pick(only);
        let bytes = match tree.get(path) {
            Some((_, old)) if !path.ends_with(".bin") && rng.chance(70) => edit(rng, old),
            _ => content(rng, path),
        };
        let mode = if path.ends_with(".sh") && rng.chance(60) {
            0o100755
        } else {
            0o100644
        };
        tree.insert(path.to_owned(), (mode, bytes));
    }
    if tree.len() > 2 && rng.chance(20) {
        let path = *rng.pick(only);
        tree.remove(path);
    }
    tree
}

pub fn first_tree(rng: &mut Rng) -> Tree {
    let mut tree = Tree::new();
    for path in TRACKED {
        if rng.chance(70) || path == "README.md" {
            let mode = if path.ends_with(".sh") && rng.chance(50) {
                0o100755
            } else {
                0o100644
            };
            tree.insert(path.to_owned(), (mode, content(rng, path)));
        }
    }
    tree
}

/// One generated repository: its folder (and a bare remote, for the sync actions).
pub struct Case {
    pub tmp: tempfile::TempDir,
    pub work: PathBuf,
    pub remote: Option<PathBuf>,
    /// The tree checked out at `HEAD`.
    pub head: Tree,
}

/// A fresh repository at `dir` holding `import`, `branch` checked out, with an identity.
pub fn init(dir: &Path, import: &Import, branch: &str) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    import.run(dir);
    let mut config = std::fs::read_to_string(dir.join(".git/config")).unwrap();
    config.push_str("[user]\n\tname = Ada\n\temail = ada@example.org\n");
    std::fs::write(dir.join(".git/config"), config).unwrap();
    git(dir, &["checkout", "-q", "-f", branch]);
}

/// Local changes on top of `head`: edits and deletions of tracked files from `may` (each a
/// chance), untracked files, and with `stage_percent` % some of it in the index (maybe edited further).
/// Returns the changed paths.
pub fn dirty(
    rng: &mut Rng,
    dir: &Path,
    head: &Tree,
    may: &[&str],
    stage_percent: u64,
) -> Vec<String> {
    let stage = rng.chance(stage_percent);
    let mut changed = Vec::new();
    for path in may {
        let Some((_, old)) = head.get(*path) else {
            continue;
        };
        if !rng.chance(40) {
            continue;
        }
        if rng.chance(15) {
            std::fs::remove_file(dir.join(path)).unwrap();
        } else {
            let new = if path.ends_with(".bin") {
                content(rng, path)
            } else {
                edit(rng, old)
            };
            write(dir, path, new);
        }
        changed.push((*path).to_owned());
    }
    for path in UNTRACKED {
        if rng.chance(30) {
            write(dir, path, text(rng));
            changed.push(path.to_owned());
        }
    }
    if stage && !changed.is_empty() {
        let staged = rng.some(&changed);
        let mut args = vec!["add", "-A", "--"];
        args.extend(staged.iter().map(String::as_str));
        git(dir, &args);
        for path in &staged {
            if rng.chance(30)
                && !path.ends_with(".bin")
                && let Ok(now) = std::fs::read(dir.join(path))
            {
                write(dir, path, edit(rng, &now));
            }
        }
    }
    changed
}

/// Sometimes a stash entry (so the stash list is part of what must stay).
pub fn maybe_stash(rng: &mut Rng, dir: &Path, head: &Tree) {
    if !rng.chance(30) {
        return;
    }
    let Some((path, (_, old))) = head.iter().find(|(p, _)| !p.ends_with(".bin")) else {
        return;
    };
    write(dir, path, edit(rng, old));
    git(dir, &["stash", "-q"]);
}

/// The text files of `tree`.
pub fn text_files(tree: &Tree) -> Vec<String> {
    tree.keys()
        .filter(|p| !p.ends_with(".bin"))
        .cloned()
        .collect()
}
