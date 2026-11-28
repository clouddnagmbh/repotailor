// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 8, strand B, gate point W8-4: the rows of the branch switcher equal what real `git` says
//! (`for-each-ref`, `rev-list --left-right --count`, the reflog of `HEAD`), come in the order of
//! docs/wellen/welle-8.md section 5, and reading changes nothing in `.git`. Real `git` builds the
//! repositories and is the witness; the code under test never runs it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use rpt_app::AppError;
use rpt_app::branches_overview::{BranchKind, BranchOverview, Branches, BranchesService};
use rpt_app::oplog::{
    Operation, OperationLog, OperationResult, OperationStart, PendingOperation, Recovery,
    RecoveryChoice,
};
use rpt_app::parking::{GitParking, ParkingService};
use rpt_app::sync::Writer;
use tk_git::NoCredentials;
use tk_git_types::actions::GitUndoEntry;

/// The operation log, faked: remembers what it was told.
#[derive(Default)]
struct MemoryLog {
    ops: Mutex<Vec<Operation>>,
    seq: Mutex<u32>,
}

impl OperationLog for MemoryLog {
    fn begin(&self, _w: &Path, start: OperationStart) -> Result<PendingOperation, AppError> {
        let mut n = self.seq.lock().unwrap();
        *n += 1;
        Ok(PendingOperation {
            id: format!("1700000000-{n}"),
            start,
            time: 1_700_000_000,
            worktree: "main".into(),
            snapshot: None,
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
            summary: summary.to_owned(),
            time: 1_700_000_000,
            source: p.start.source,
            worktree: p.worktree,
            refs: Vec::new(),
            files: Vec::new(),
            snapshot: None,
            kit_undo: p.kit_undo,
            actor: None,
            undoes: None,
            undoable: true,
            interrupted: false,
            stale: None,
        };
        self.ops.lock().unwrap().push(op.clone());
        Ok(op)
    }
    fn list(&self, _: &Path, _: Option<&str>, _: u32) -> Result<Vec<Operation>, AppError> {
        Ok(self.ops.lock().unwrap().iter().rev().cloned().collect())
    }
    fn get(&self, _: &Path, id: &str) -> Result<Option<Operation>, AppError> {
        Ok(self
            .ops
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
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    }
}

const DAY: i64 = 86_400;
const T0: i64 = 1_700_000_000;

/// Everything the fixture does happened long ago (so reflog times are known), unless said.
fn git(dir: &Path, args: &[&str]) -> String {
    git_at(dir, args, Some(T0 - 100 * DAY))
}

/// `git` with author and committer dates at `unix` (when given), so times are exact.
fn git_at(dir: &Path, args: &[&str], unix: Option<i64>) -> String {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null");
    if let Some(t) = unix {
        let date = format!("{t} +0000");
        cmd.env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date);
    }
    let out = cmd.output().expect("git is installed");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit(dir: &Path, file: &str, author: &str, unix: i64) {
    write(dir, file, &format!("{file} {unix}\n"));
    git(dir, &["add", "-A"]);
    git_at(
        dir,
        &[
            "-c",
            &format!("user.name={author}"),
            "-c",
            "user.email=a@example.org",
            "commit",
            "-q",
            "-m",
            file,
        ],
        Some(unix),
    );
}

/// A clone of a bare `origin` with: `main` (tracks origin, 1 ahead, 1 behind), `feature/login`
/// (tracks origin, 2 ahead), `old/spike` (no upstream), and on origin `feature/search` (no local
/// counterpart), `release/1.4` and a local branch `release/1.4` that tracks it (so neither shows
/// as a remote row). `HEAD` went main -> old/spike -> feature/login -> main.
fn fixture() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tk_git::canonical(tmp.path()).unwrap();
    let origin = root.join("origin.git");
    std::fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "-q", "--bare", "-b", "main"]);
    let dir = root.join("work");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["remote", "add", "origin", origin.to_str().unwrap()]);
    commit(&dir, "a.txt", "Ada Lovelace", T0 - 40 * DAY);
    git(&dir, &["push", "-q", "-u", "origin", "main"]);
    git(&dir, &["checkout", "-q", "-b", "feature/search"]);
    commit(&dir, "s.txt", "Grace Hopper", T0 - 2 * DAY);
    git(&dir, &["push", "-q", "origin", "feature/search"]);
    git(&dir, &["checkout", "-q", "main"]);
    git(&dir, &["branch", "-q", "-D", "feature/search"]);
    git(&dir, &["checkout", "-q", "-b", "release/1.4", "main"]);
    commit(&dir, "r.txt", "Alan Turing", T0 - 30 * DAY);
    git(&dir, &["push", "-q", "-u", "origin", "release/1.4"]);
    git(&dir, &["checkout", "-q", "-b", "feature/login", "main"]);
    git(&dir, &["push", "-q", "-u", "origin", "feature/login"]);
    commit(&dir, "l1.txt", "Grace Hopper", T0 - 5 * DAY);
    commit(&dir, "l2.txt", "Grace Hopper", T0 - 4 * DAY);
    git(&dir, &["checkout", "-q", "-b", "old/spike", "main"]);
    commit(&dir, "spike.txt", "Alan Turing", T0 - 41 * DAY);
    // main: one commit that origin lacks, one that only origin has.
    git(&dir, &["checkout", "-q", "main"]);
    git(&dir, &["checkout", "-q", "--detach"]);
    commit(&dir, "up.txt", "Ada Lovelace", T0 - 3 * DAY);
    git(&dir, &["push", "-q", "origin", "HEAD:refs/heads/main"]);
    git(&dir, &["checkout", "-q", "main"]);
    git(&dir, &["fetch", "-q", "origin"]);
    commit(&dir, "mine.txt", "Ada Lovelace", T0 - DAY);
    // The movements of HEAD, at known times.
    for (branch, t) in [
        ("old/spike", T0 - 3 * DAY / 2),
        ("feature/login", T0 - 3600),
        ("main", T0),
    ] {
        git_at(&dir, &["checkout", "-q", branch], Some(t));
    }
    (tmp, dir)
}

fn names(rows: &[BranchOverview]) -> Vec<&str> {
    rows.iter().map(|r| r.name.as_str()).collect()
}

fn row<'a>(rows: &'a [BranchOverview], name: &str) -> &'a BranchOverview {
    rows.iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no row {name}: {:?}", names(rows)))
}

#[test]
fn rows_equal_what_git_says() {
    let (_t, dir) = fixture();
    let rows = Branches.list(&dir).unwrap();

    // Which rows exist: every local branch, and the remote branch without a local counterpart.
    let mut local: Vec<String> = git(
        &dir,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    )
    .lines()
    .map(str::to_owned)
    .collect();
    local.sort();
    let mut shown_local: Vec<String> = rows
        .iter()
        .filter(|r| r.kind == BranchKind::Local)
        .map(|r| r.name.clone())
        .collect();
    shown_local.sort();
    assert_eq!(shown_local, local);
    let remote: Vec<&str> = rows
        .iter()
        .filter(|r| r.kind == BranchKind::Remote)
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(remote, ["origin/feature/search"]);

    for r in &rows {
        // Author and time of the newest commit.
        let rev = if r.kind == BranchKind::Local {
            format!("refs/heads/{}", r.name)
        } else {
            format!("refs/remotes/{}", r.name)
        };
        let log = git(&dir, &["log", "-1", "--format=%an|%at", &rev]);
        let (an, at) = log.split_once('|').unwrap();
        assert_eq!(r.last_commit.author, an, "{}", r.name);
        assert_eq!(r.last_commit.unix, at.parse::<i64>().unwrap(), "{}", r.name);
        assert_eq!(
            r.current,
            r.kind == BranchKind::Local && git(&dir, &["branch", "--show-current"]) == r.name
        );
        if r.kind == BranchKind::Remote {
            assert_eq!(
                (
                    r.upstream.as_deref(),
                    r.ahead,
                    r.behind,
                    r.parked,
                    r.last_used
                ),
                (None, 0, 0, None, None)
            );
            continue;
        }
        // Upstream and the two counts.
        let up = git(&dir, &["for-each-ref", "--format=%(upstream:short)", &rev]);
        assert_eq!(r.upstream.as_deref().unwrap_or(""), up, "{}", r.name);
        if up.is_empty() {
            assert_eq!((r.ahead, r.behind), (0, 0));
        } else {
            let counts = git(
                &dir,
                &[
                    "rev-list",
                    "--left-right",
                    "--count",
                    &format!("{rev}...{up}"),
                ],
            );
            let (l, rt) = counts.split_once('\t').unwrap();
            assert_eq!(
                (r.ahead, r.behind),
                (l.parse().unwrap(), rt.parse().unwrap()),
                "{}",
                r.name
            );
        }
    }
    assert_eq!(
        (row(&rows, "main").ahead, row(&rows, "main").behind),
        (1, 1)
    );
    assert_eq!(row(&rows, "feature/login").ahead, 2);
}

#[test]
fn the_order_is_previous_recent_local_remote() {
    let (_t, dir) = fixture();
    let rows = Branches.list(&dir).unwrap();
    // `git switch -` goes to feature/login; then the recently used (main is current, old/spike),
    // then local by last commit time, then the remote branch.
    assert_eq!(
        git(&dir, &["rev-parse", "--abbrev-ref", "@{-1}"]),
        "feature/login"
    );
    assert_eq!(
        names(&rows),
        [
            "feature/login",
            "main",
            "old/spike",
            "release/1.4",
            "origin/feature/search"
        ]
    );
    assert!(row(&rows, "feature/login").previous);
    assert_eq!(rows.iter().filter(|r| r.previous).count(), 1);
    // `last_used` is the time `HEAD` was moved to the branch.
    assert_eq!(row(&rows, "main").last_used, Some(T0));
    assert_eq!(row(&rows, "feature/login").last_used, Some(T0 - 3600));
    assert_eq!(row(&rows, "old/spike").last_used, Some(T0 - 3 * DAY / 2));
    assert_eq!(row(&rows, "release/1.4").last_used, Some(T0 - 100 * DAY));
}

#[test]
fn only_ten_branches_count_as_recent() {
    let (_t, dir) = fixture();
    // Twelve more branches, each visited once, newest visit last; one of them was committed to
    // long before the others.
    for i in 0..12 {
        let name = format!("topic/{i:02}");
        git(&dir, &["branch", &name, "main"]);
        git_at(&dir, &["checkout", "-q", &name], Some(T0 + 10 + i));
    }
    git_at(&dir, &["checkout", "-q", "main"], Some(T0 + 100));
    let rows = Branches.list(&dir).unwrap();
    // Previous is the newest topic; ten recent ones follow (main first: it is the newest visit),
    // the visited-but-older topics fall back to the commit-time order below them.
    assert_eq!(rows[0].name, "topic/11");
    assert!(rows[0].previous);
    assert_eq!(rows[1].name, "main");
    let recent: Vec<&str> = rows[1..11].iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        recent,
        [
            "main", "topic/10", "topic/09", "topic/08", "topic/07", "topic/06", "topic/05",
            "topic/04", "topic/03", "topic/02"
        ]
    );
    // The rest is local by last commit time, remote last.
    let tail: Vec<&BranchOverview> = rows[11..].iter().collect();
    assert_eq!(tail.last().unwrap().name, "origin/feature/search");
    let locals: Vec<i64> = tail
        .iter()
        .filter(|r| r.kind == BranchKind::Local)
        .map(|r| r.last_commit.unix)
        .collect();
    assert!(locals.windows(2).all(|w| w[0] >= w[1]), "{locals:?}");
}

#[test]
fn a_deleted_previous_branch_is_skipped() {
    let (_t, dir) = fixture();
    git(&dir, &["branch", "-D", "feature/login"]);
    let rows = Branches.list(&dir).unwrap();
    assert!(row(&rows, "old/spike").previous);
    assert_eq!(rows[0].name, "old/spike");
}

#[test]
fn a_fresh_repository_has_no_previous_and_no_recent() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tk_git::canonical(tmp.path()).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    assert!(Branches.list(&dir).unwrap().is_empty());
    commit(&dir, "a.txt", "Ada", T0);
    git(&dir, &["branch", "other"]);
    let rows = Branches.list(&dir).unwrap();
    assert!(rows.iter().all(|r| !r.previous));
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.last_used.is_none()));
}

#[test]
fn parked_changes_show_as_a_file_count() {
    let (_t, dir) = fixture();
    write(&dir, "a.txt", "changed\n");
    write(&dir, "new/n.txt", "new\n");
    let (w, log) = (writer(), MemoryLog::default());
    GitParking::new(&w, &log)
        .switch(&dir, "feature/login")
        .unwrap();
    let rows = Branches.list(&dir).unwrap();
    assert_eq!(row(&rows, "main").parked, Some(2));
    assert_eq!(row(&rows, "feature/login").parked, None);
    assert!(row(&rows, "feature/login").current);
}

/// Every file of `.git`, byte by byte (a read may not even touch a reflog).
fn dot_git(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.join(".git")];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(
                    p.strip_prefix(dir).unwrap().to_string_lossy().into_owned(),
                    std::fs::read(&p).unwrap(),
                );
            }
        }
    }
    out
}

#[test]
fn w8_4_listing_never_writes() {
    let (_t, dir) = fixture();
    let before = dot_git(&dir);
    Branches.list(&dir).unwrap();
    assert!(before == dot_git(&dir), ".git changed");
    assert!(!dir.join(".git/repotailor").exists());
}

/// 5 000 branches: the list is one read; what the budget `branch_switcher` bounds is the filter
/// in the window, but the read must not be what makes opening slow either.
#[test]
fn five_thousand_refs_are_listed_in_reasonable_time() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tk_git::canonical(tmp.path()).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    commit(&dir, "a.txt", "Ada", T0);
    let mut input = String::new();
    for i in 0..2_500 {
        input.push_str(&format!("create refs/heads/topic/{i:05} HEAD\n"));
        input.push_str(&format!("create refs/remotes/origin/team/{i:05} HEAD\n"));
    }
    let mut child = Command::new("git")
        .args(["update-ref", "--stdin"])
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), input.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
    let start = std::time::Instant::now();
    let rows = Branches.list(&dir).unwrap();
    let took = start.elapsed();
    assert_eq!(rows.len(), 1 + 2_500 + 2_500);
    assert!(took.as_secs_f64() < 10.0, "{took:?}");
}
