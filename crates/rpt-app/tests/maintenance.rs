// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand B, gate points B-1 to B-4 (docs/wellen/welle-4.md): repository maintenance.
//! Real `git` builds the fixtures and is the witness (`git branch --merged`, `git branch -vv`,
//! `git rev-list --objects --all | git cat-file --batch-check`); the code under test never runs
//! it.

mod undo_support;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rpt_app::lfs::LfsPointer;
use rpt_app::maintenance::{
    ACTION_CLEANUP, BranchReason, CleanupRequest, GitMaintenance, HEALTH_CHECKS, HealthFix,
    HealthLimits, KeptReason, LargeFileQuery, Maintenance, MaintenanceService as _, branches_at,
    health_on, health_with,
};
use rpt_app::sync::Writer;
use tk_git::NoCredentials;
use undo_support::*;

const T0: i64 = 1_700_000_000;
const DAY: i64 = 86_400;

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

/// `git` at a given committer time.
fn git_at(dir: &Path, time: i64, args: &[&str]) -> String {
    let date = format!("{time} +0000");
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .env("GIT_ALLOW_PROTOCOL", "file")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn commit_at(dir: &Path, time: i64, file: &str, text: &str) {
    write(dir, file, text);
    git_at(dir, time, &["add", "-A"]);
    git_at(
        dir,
        time,
        &["commit", "-q", "-m", &format!("{file}: {text}")],
    );
}

fn rev(dir: &Path, name: &str) -> String {
    git(dir, &["rev-parse", name]).trim().to_owned()
}

fn names(out: &str) -> BTreeSet<String> {
    out.lines()
        .map(|l| l.trim().trim_start_matches("* ").to_owned())
        .filter(|l| !l.is_empty())
        .collect()
}

struct Fixture {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    _remote: PathBuf,
    other_tree: PathBuf,
}

/// `main` (with a remote), and branches for every reason and every exception:
///
/// - `merged-ff`, `merged-no-ff`: merged into main; `release/1.0`: merged but protected;
///   `in-worktree`: merged, checked out in another worktree; `cur`: merged and checked out here
/// - `gone`: pushed with an upstream, the remote branch deleted and fetched with `--prune`
/// - `kept-remote`: pushed, the remote branch still there, not merged
/// - `old`: not merged, tip two years old; `fresh`: not merged, new
fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let base = tk_git::canonical(tmp.path()).unwrap();
    let (dir, remote, other_tree) = (base.join("work"), base.join("remote.git"), base.join("wt"));
    std::fs::create_dir_all(&dir).unwrap();
    git(&base, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    git(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
    commit_at(&dir, T0, "base.txt", "base\n");
    for b in ["merged-ff", "release/1.0", "in-worktree", "cur"] {
        git(&dir, &["branch", b]);
    }
    // A branch that was merged with a merge commit.
    git_at(&dir, T0, &["checkout", "-q", "-b", "merged-no-ff"]);
    commit_at(&dir, T0 + 10, "nf.txt", "nf\n");
    git_at(&dir, T0, &["checkout", "-q", "main"]);
    commit_at(&dir, T0 + 20, "main2.txt", "m\n");
    git_at(
        &dir,
        T0 + 30,
        &["merge", "-q", "--no-ff", "-m", "merge nf", "merged-no-ff"],
    );
    git(&dir, &["push", "-q", "-u", "origin", "main"]);
    // gone: pushed, then deleted on the remote.
    git_at(&dir, T0, &["checkout", "-q", "-b", "gone"]);
    commit_at(&dir, T0 + 40, "gone.txt", "g\n");
    git(&dir, &["push", "-q", "-u", "origin", "gone"]);
    git_at(&dir, T0, &["checkout", "-q", "-b", "kept-remote", "main"]);
    commit_at(&dir, T0 + 50, "kr.txt", "k\n");
    git(&dir, &["push", "-q", "-u", "origin", "kept-remote"]);
    git(&dir, &["push", "-q", "origin", "--delete", "gone"]);
    git(&dir, &["fetch", "-q", "--prune"]);
    // old and fresh: never pushed, not merged.
    git_at(&dir, T0, &["checkout", "-q", "-b", "old", "main"]);
    commit_at(&dir, T0 - 2 * 365 * DAY, "old1.txt", "o1\n");
    commit_at(&dir, T0 - 2 * 365 * DAY + 5, "old2.txt", "o2\n");
    git_at(&dir, T0, &["checkout", "-q", "-b", "fresh", "main"]);
    commit_at(&dir, T0 + DAY, "fresh.txt", "f\n");
    git_at(
        &dir,
        T0,
        &[
            "worktree",
            "add",
            "-q",
            other_tree.to_str().unwrap(),
            "in-worktree",
        ],
    );
    git_at(&dir, T0, &["checkout", "-q", "cur"]);
    Fixture {
        _tmp: tmp,
        dir,
        _remote: remote,
        other_tree,
    }
}

fn candidate<'a>(
    r: &'a rpt_app::maintenance::BranchReport,
    name: &str,
) -> &'a rpt_app::maintenance::BranchCandidate {
    r.candidates
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("{name} is not a candidate: {r:#?}"))
}

fn has(c: &rpt_app::maintenance::BranchCandidate, f: impl Fn(&BranchReason) -> bool) -> bool {
    c.reasons.iter().any(f)
}

#[test]
fn b1_branch_candidates_equal_git() {
    let f = fixture();
    let now = T0 + 100 * DAY;
    let report = branches_at(&f.dir, Some(90), now).unwrap();
    assert_eq!(report.default_branch.as_deref(), Some("origin/main"));

    let kept: BTreeMap<_, _> = report
        .kept
        .iter()
        .map(|k| (k.name.clone(), k.why))
        .collect();
    let candidates: BTreeSet<_> = report.candidates.iter().map(|c| c.name.clone()).collect();
    let skipped: BTreeSet<_> = kept.keys().cloned().collect();

    // merged: `git branch --merged <default>`
    let merged = names(&git(
        &f.dir,
        &[
            "branch",
            "--format=%(refname:short)",
            "--merged",
            "origin/main",
        ],
    ));
    let ours: BTreeSet<_> = report
        .candidates
        .iter()
        .filter(|c| has(c, |r| matches!(r, BranchReason::Merged { .. })))
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(
        ours,
        merged
            .difference(&skipped)
            .cloned()
            .collect::<BTreeSet<_>>()
    );
    // ... and against the local main too: the same set here
    let merged_local = names(&git(
        &f.dir,
        &["branch", "--format=%(refname:short)", "--merged", "main"],
    ));
    assert_eq!(merged_local, merged);

    // gone: `: gone]` in `git branch -vv`
    let gone: BTreeSet<_> = git(&f.dir, &["branch", "-vv"])
        .lines()
        .filter(|l| l.contains(": gone]"))
        .map(|l| {
            l.trim_start_matches(['*', ' '])
                .split_whitespace()
                .next()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(gone, BTreeSet::from(["gone".to_owned()]));
    let ours: BTreeSet<_> = report
        .candidates
        .iter()
        .filter(|c| has(c, |r| matches!(r, BranchReason::Gone { .. })))
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(ours, gone);
    assert!(has(
        candidate(&report, "gone"),
        |r| matches!(r, BranchReason::Gone { upstream } if upstream == "origin/gone")
    ));

    // old: committer time of the tip
    let all = git(
        &f.dir,
        &[
            "for-each-ref",
            "--format=%(committerdate:unix) %(refname:short)",
            "refs/heads",
        ],
    );
    let old: BTreeSet<_> = all
        .lines()
        .filter_map(|l| l.split_once(' '))
        .filter(|(t, _)| now - t.parse::<i64>().unwrap() >= 90 * DAY)
        .map(|(_, n)| n.to_owned())
        .collect();
    let ours: BTreeSet<_> = report
        .candidates
        .iter()
        .filter(|c| has(c, |r| matches!(r, BranchReason::Stale { .. })))
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(
        ours,
        old.difference(&skipped).cloned().collect::<BTreeSet<_>>()
    );
    // Everything is old by now but `main`'s side is merged: only `old` is stale beside them;
    // with a stricter threshold nothing but the two-year-old branch is.
    let strict = branches_at(&f.dir, Some(400), now).unwrap();
    let stale: Vec<_> = strict
        .candidates
        .iter()
        .filter(|c| has(c, |r| matches!(r, BranchReason::Stale { .. })))
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(stale, ["old"]);

    // kept, with the reason
    assert_eq!(kept.get("release/1.0"), Some(&KeptReason::Protected));
    assert_eq!(kept.get("cur"), Some(&KeptReason::Current));
    assert_eq!(kept.get("in-worktree"), Some(&KeptReason::CheckedOut));
    assert!(!candidates.contains("main"), "main is never offered");
    for n in ["merged-ff", "merged-no-ff", "gone", "old"] {
        assert!(candidates.contains(n), "{n}");
    }
    assert!(
        candidate(&report, "kept-remote")
            .reasons
            .iter()
            .all(|r| matches!(r, BranchReason::Stale { .. }))
    );
    // `fresh` is neither merged, gone nor (at T0 + 1 day, now T0 + 100 days) young
    let young = branches_at(&f.dir, Some(90), T0 + 2 * DAY).unwrap();
    assert!(
        young
            .candidates
            .iter()
            .all(|c| c.name != "fresh" && c.name != "kept-remote")
    );

    // commits that are on no other branch
    assert_eq!(candidate(&report, "old").unique_commits, 2);
    assert_eq!(candidate(&report, "merged-ff").unique_commits, 0);
    assert_eq!(candidate(&report, "gone").unique_commits, 1);

    // from a linked working tree the roles swap
    let from_wt = branches_at(&f.other_tree, Some(90), now).unwrap();
    let k: BTreeMap<_, _> = from_wt
        .kept
        .iter()
        .map(|k| (k.name.clone(), k.why))
        .collect();
    assert_eq!(k.get("in-worktree"), Some(&KeptReason::Current));
    assert_eq!(k.get("cur"), Some(&KeptReason::CheckedOut));
}

#[test]
fn b1_a_protected_pattern_of_the_repository_keeps_its_branches() {
    let f = fixture();
    write(
        &f.dir,
        ".git/repotailor/config",
        "[protected]\n\tbranch = merged-*\n",
    );
    let r = branches_at(&f.dir, Some(90), T0 + 100 * DAY).unwrap();
    for n in ["merged-ff", "merged-no-ff"] {
        assert!(
            r.kept
                .iter()
                .any(|k| k.name == n && k.why == KeptReason::Protected),
            "{n}"
        );
        assert!(r.candidates.iter().all(|c| c.name != n));
    }
}

#[test]
fn b1_the_local_default_branch_is_never_offered_without_a_remote() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tk_git::canonical(tmp.path()).unwrap().join("w");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "develop"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    // No main or master and no remote: nothing to measure "merged" against.
    commit_at(&dir, T0, "a.txt", "a\n");
    git(&dir, &["branch", "topic"]);
    let r = branches_at(&dir, Some(90), T0).unwrap();
    assert_eq!(r.default_branch, None);
    assert!(r.candidates.is_empty());
    // With `main`, which is not checked out, the branch at the same tip is merged.
    git(&dir, &["branch", "main"]);
    let r = branches_at(&dir, Some(90), T0).unwrap();
    assert_eq!(r.default_branch.as_deref(), Some("main"));
    let names: BTreeSet<_> = r.candidates.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, BTreeSet::from(["topic"]));
    assert!(
        r.kept
            .iter()
            .any(|k| k.name == "main" && k.why == KeptReason::Protected)
    );
    assert!(
        r.kept
            .iter()
            .any(|k| k.name == "develop" && k.why == KeptReason::Current)
    );
}

// ---- B-2 ----------------------------------------------------------------------------------------

fn cleanup_ops(dir: &Path) -> usize {
    log()
        .all(dir)
        .iter()
        .filter(|o| o.action == ACTION_CLEANUP)
        .count()
}

#[test]
fn b2_cleanup_is_one_operation_with_undo() {
    let f = fixture();
    let w = writer();
    let m = GitMaintenance { writer: &w };
    let before = witness(&f.dir);
    let tips: BTreeMap<_, _> = ["old", "gone", "merged-ff", "merged-no-ff", "fresh"]
        .into_iter()
        .map(|b| (b, rev(&f.dir, b)))
        .collect();
    let request = CleanupRequest {
        branches: ["old", "gone", "merged-ff", "merged-no-ff"]
            .map(str::to_owned)
            .to_vec(),
    };

    // the dry run names every branch and the commits no other branch has; it changes nothing
    let git_dir_before = tree_bytes(&f.dir.join(".git"));
    let plan = m.cleanup_plan(&f.dir, &request).unwrap();
    assert_eq!(
        tree_bytes(&f.dir.join(".git")),
        git_dir_before,
        ".git is byte-equal"
    );
    assert_eq!(witness(&f.dir), before);
    let moved: BTreeSet<_> = plan.refs.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        moved,
        BTreeSet::from([
            "refs/heads/old",
            "refs/heads/gone",
            "refs/heads/merged-ff",
            "refs/heads/merged-no-ff"
        ])
    );
    for r in &plan.refs {
        assert_eq!(r.after, None);
        assert_eq!(
            r.before.as_deref(),
            Some(tips[r.name.trim_start_matches("refs/heads/")].as_str())
        );
    }
    // old: 2 commits, gone: 1 (the commit of `merged-no-ff` is in main's history)
    let unique: BTreeSet<String> = git(
        &f.dir,
        &[
            "rev-list",
            "old",
            "gone",
            "--not",
            "main",
            "fresh",
            "kept-remote",
            "cur",
            "release/1.0",
            "in-worktree",
            "origin/main",
            "origin/kept-remote",
        ],
    )
    .lines()
    .map(str::to_owned)
    .collect();
    assert_eq!(unique.len(), 3);
    assert_eq!(
        plan.left_behind.iter().cloned().collect::<BTreeSet<_>>(),
        unique
    );
    assert!(
        plan.warnings
            .iter()
            .any(|w| w.starts_with("old has 2 commits"))
    );
    assert!(
        plan.graph
            .refs
            .iter()
            .all(|r| !moved.contains(r.full.as_str()))
    );
    assert!(plan.blocked.is_none());

    // protected, checked out and unknown branches are refused, nothing changes
    for bad in ["release/1.0", "cur", "in-worktree", "main", "nope"] {
        let e = m
            .cleanup(
                &f.dir,
                &CleanupRequest {
                    branches: vec![bad.to_owned()],
                },
            )
            .unwrap_err();
        assert!(format!("{e:?}").contains("Invalid"), "{bad}: {e:?}");
    }
    assert_eq!(witness(&f.dir), before);
    assert_eq!(cleanup_ops(&f.dir), 0);

    // run: exactly the chosen go, as one operation
    let done = m.cleanup(&f.dir, &request).unwrap();
    assert_eq!(cleanup_ops(&f.dir), 1);
    assert_eq!(done.operation.action, ACTION_CLEANUP);
    let left = names(&git(&f.dir, &["branch", "--format=%(refname:short)"]));
    assert_eq!(
        left,
        [
            "main",
            "cur",
            "fresh",
            "in-worktree",
            "kept-remote",
            "release/1.0"
        ]
        .map(str::to_owned)
        .into_iter()
        .collect()
    );
    // the other refs did not move
    assert_eq!(rev(&f.dir, "fresh"), tips["fresh"]);
    // a backup ref holds the commits
    let backups = git(&f.dir, &["for-each-ref", "refs/repotailor/backup"]);
    assert!(!backups.trim().is_empty(), "a backup point exists");

    // undo restores every branch at its tip, byte for byte
    w.undo_operation(&f.dir, &done.operation.id).unwrap();
    let back = witness(&f.dir);
    assert_eq!(back, before, "{}", diff(&before, &back));
    for (b, tip) in &tips {
        assert_eq!(&rev(&f.dir, b), tip, "{b}");
    }
}

#[test]
fn b2_an_empty_choice_is_refused_and_the_free_service_works_too() {
    let f = fixture();
    log();
    let e = Maintenance
        .cleanup_plan(&f.dir, &CleanupRequest::default())
        .unwrap_err();
    assert!(format!("{e:?}").contains("at least one"));
    let before = witness(&f.dir);
    let done = Maintenance
        .cleanup(
            &f.dir,
            &CleanupRequest {
                branches: vec!["merged-ff".into(), "merged-ff".into()],
            },
        )
        .unwrap();
    assert!(done.message.contains("1 branch"));
    assert!(
        git_out(&f.dir, &["rev-parse", "--verify", "-q", "merged-ff"])
            .status
            .code()
            != Some(0)
    );
    rpt_app::undo::operation_log(); // installed by `writer()`
    writer().undo_operation(&f.dir, &done.operation.id).unwrap();
    assert_eq!(witness(&f.dir), before);
}

/// Every file under `dir` with its bytes.
fn tree_bytes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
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

// ---- B-3 ----------------------------------------------------------------------------------------

fn pipe(dir: &Path, args: &[&str], input: &str) -> String {
    let mut child = Command::new("git")
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn bytes(n: usize, seed: u8) -> Vec<u8> {
    (0..n)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

#[test]
fn b3_large_files_equal_rev_list_objects() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tk_git::canonical(tmp.path()).unwrap().join("w");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    write(
        &dir,
        ".gitattributes",
        "*.dat filter=lfs diff=lfs merge=lfs -text\n",
    );
    write(&dir, "big.bin", bytes(3000, 1));
    write(&dir, "assets/keep.dat", bytes(5000, 2));
    write(&dir, "small.txt", "small\n");
    git_at(&dir, T0, &["add", "-A"]);
    git_at(&dir, T0, &["commit", "-q", "-m", "one"]);
    let first = rev(&dir, "HEAD");
    write(&dir, "big.bin", bytes(4000, 3));
    git_at(&dir, T0 + 10, &["commit", "-q", "-am", "two"]);
    git_at(&dir, T0 + 20, &["rm", "-q", "big.bin"]);
    git_at(&dir, T0 + 20, &["commit", "-q", "-m", "three"]);
    git_at(&dir, T0 + 30, &["checkout", "-q", "-b", "side"]);
    write(&dir, "deep/er/side.bin", bytes(2500, 4));
    git_at(&dir, T0 + 30, &["add", "-A"]);
    git_at(&dir, T0 + 30, &["commit", "-q", "-m", "side"]);
    git_at(&dir, T0 + 40, &["checkout", "-q", "main"]);
    // reachable from RepoTailor's own refs only: not listed
    let blob = pipe(&dir, &["hash-object", "-w", "--stdin"], &"x".repeat(9000));
    let tree = pipe(
        &dir,
        &["mktree"],
        &format!("100644 blob {}\tsecret.bin\n", blob.trim()),
    );
    let c = git_at(&dir, T0, &["commit-tree", tree.trim(), "-m", "snapshot"]);
    git(
        &dir,
        &["update-ref", "refs/repotailor/snapshots/main/1-0", c.trim()],
    );
    // a stash holds one too
    write(&dir, "stashed.bin", bytes(2100, 5));
    git_at(&dir, T0 + 50, &["add", "stashed.bin"]);
    git_at(&dir, T0 + 50, &["stash", "push", "-q"]);

    let min = 2000u64;
    let out = Maintenance
        .large_files(
            &dir,
            &LargeFileQuery {
                min_bytes: Some(min),
                limit: Some(100),
            },
        )
        .unwrap();

    let objects = git(
        &dir,
        &[
            "rev-list",
            "--objects",
            "--exclude=refs/repotailor/*",
            "--all",
        ],
    );
    let oids: String = objects
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .map(|o| format!("{o}\n"))
        .collect();
    let checked = pipe(
        &dir,
        &[
            "cat-file",
            "--batch-check=%(objecttype) %(objectname) %(objectsize)",
        ],
        &oids,
    );
    let expected: BTreeSet<(String, u64)> = checked
        .lines()
        .filter_map(|l| {
            let mut p = l.split(' ');
            (p.next() == Some("blob")).then(|| {
                (
                    p.next().unwrap().to_owned(),
                    p.next().unwrap().parse().unwrap(),
                )
            })
        })
        .filter(|(_, s)| *s >= min)
        .collect();
    let ours: BTreeSet<(String, u64)> = out.blobs.iter().map(|b| (b.oid.clone(), b.size)).collect();
    assert_eq!(ours, expected, "{out:#?}");
    assert!(!out.truncated);
    assert!(out.scanned_commits >= 5);
    // the snapshot's blob is not there
    assert!(out.blobs.iter().all(|b| b.size != 9000));
    // largest first
    assert!(out.blobs.windows(2).all(|w| w[0].size >= w[1].size));

    let by_path: BTreeMap<_, _> = out.blobs.iter().map(|b| (b.path.as_str(), b)).collect();
    let keep = by_path["/assets/keep.dat"];
    assert_eq!(
        (keep.size, keep.commit.as_str(), keep.in_head, keep.lfs),
        (5000, first.as_str(), true, true)
    );
    let side = by_path["/deep/er/side.bin"];
    assert_eq!((side.in_head, side.lfs), (false, false));
    assert_eq!(side.commit, rev(&dir, "side"));
    // big.bin: two versions; the first was added by commit one, neither is in HEAD
    let bigs: Vec<_> = out.blobs.iter().filter(|b| b.path == "/big.bin").collect();
    assert_eq!(bigs.len(), 2);
    assert!(bigs.iter().all(|b| !b.in_head && !b.lfs));
    assert_eq!(bigs.iter().find(|b| b.size == 3000).unwrap().commit, first);
    assert_eq!(
        bigs.iter().find(|b| b.size == 4000).unwrap().commit,
        rev(&dir, "main~1")
    );
    assert_eq!(bigs.iter().find(|b| b.size == 3000).unwrap().time, T0);

    // limit and threshold
    let few = Maintenance
        .large_files(
            &dir,
            &LargeFileQuery {
                min_bytes: Some(min),
                limit: Some(2),
            },
        )
        .unwrap();
    assert_eq!((few.blobs.len(), few.truncated), (2, true));
    assert_eq!(few.blobs[0].size, 5000);
    let none = Maintenance
        .large_files(&dir, &LargeFileQuery::default())
        .unwrap();
    assert!(none.blobs.is_empty(), "nothing is 5 MiB here");
}

// ---- B-4 ----------------------------------------------------------------------------------------

fn plain_repo(tmp: &Path, name: &str) -> PathBuf {
    let dir = tk_git::canonical(tmp).unwrap().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    commit_at(&dir, T0, "a.txt", "a\n");
    commit_at(&dir, T0 + 1, "b.txt", "b\n");
    dir
}

fn ids(dir: &Path, limits: &HealthLimits) -> Vec<String> {
    health_on(dir, limits, &|_| None)
        .unwrap()
        .findings
        .into_iter()
        .map(|f| f.id)
        .collect()
}

fn finding(dir: &Path, limits: &HealthLimits, id: &str) -> rpt_app::maintenance::HealthFinding {
    health_on(dir, limits, &|_| None)
        .unwrap()
        .findings
        .into_iter()
        .find(|f| f.id == id)
        .unwrap_or_else(|| panic!("{id} did not fire"))
}

#[test]
fn b4_a_healthy_repository_has_no_findings_and_reading_changes_no_byte() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = plain_repo(tmp.path(), "ok");
    let before = tree_bytes(&dir.join(".git"));
    let report = health_with(&dir, &HealthLimits::default()).unwrap();
    assert_eq!(report.findings, vec![], "{report:#?}");
    assert!(report.objects.loose > 0);
    assert_eq!(tree_bytes(&dir.join(".git")), before);
    assert_eq!(report.own.snapshots, 0);
}

#[test]
fn b4_every_health_check_has_a_triggering_fixture_and_reads_only() {
    let tmp = tempfile::tempdir().unwrap();
    let t = tmp.path();
    let lim = HealthLimits::default();
    let mut fired: BTreeSet<String> = BTreeSet::new();
    let mut check = |dir: &Path, limits: &HealthLimits, id: &str, hooks: Option<&str>| {
        let before = tree_bytes(&dir.join(".git"));
        let hook = hooks.map(str::to_owned);
        let report = health_on(dir, limits, &move |_| hook.clone()).unwrap();
        assert_eq!(tree_bytes(&dir.join(".git")), before, "{id}: .git changed");
        assert!(
            report.findings.iter().any(|f| f.id == id),
            "{id} did not fire: {report:#?}"
        );
        // and the healthy twin does not
        assert!(
            report
                .findings
                .iter()
                .all(|f| HEALTH_CHECKS.contains(&f.id.as_str())),
            "{report:#?}"
        );
        fired.insert(id.to_owned());
    };

    // connectivity: a blob of HEAD is gone
    let d = plain_repo(t, "conn");
    assert!(!ids(&d, &lim).contains(&"connectivity".to_owned()));
    let blob = git(&d, &["rev-parse", "HEAD:b.txt"]);
    let obj = d
        .join(".git/objects")
        .join(&blob.trim()[..2])
        .join(&blob.trim()[2..]);
    let mut perm = std::fs::metadata(&obj).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&obj, perm).unwrap();
    std::fs::remove_file(&obj).unwrap();
    check(&d, &lim, "connectivity", None);
    assert!(finding(&d, &lim, "connectivity").detail.contains("b.txt"));

    // operation-in-progress: a merge with a conflict
    let d = plain_repo(t, "op");
    assert!(!ids(&d, &lim).contains(&"operation-in-progress".to_owned()));
    git_at(&d, T0, &["checkout", "-q", "-b", "other", "HEAD~1"]);
    commit_at(&d, T0 + 5, "a.txt", "other\n");
    git_at(&d, T0, &["checkout", "-q", "main"]);
    commit_at(&d, T0 + 6, "a.txt", "main\n");
    let out = git_out(&d, &["merge", "other"]);
    assert!(!out.status.success());
    check(&d, &lim, "operation-in-progress", None);
    assert_eq!(
        finding(&d, &lim, "operation-in-progress").fix,
        Some(HealthFix::FinishOperation)
    );

    // detached-head
    let d = plain_repo(t, "det");
    assert!(!ids(&d, &lim).contains(&"detached-head".to_owned()));
    git(&d, &["checkout", "-q", "--detach"]);
    check(&d, &lim, "detached-head", None);
    assert_eq!(
        finding(&d, &lim, "detached-head").fix,
        Some(HealthFix::SwitchBranch)
    );

    // no-upstream: a remote, but the branch is not published
    let d = plain_repo(t, "noup");
    assert!(
        !ids(&d, &lim).contains(&"no-upstream".to_owned()),
        "no remote, no finding"
    );
    let bare = t.join("noup.git");
    git(t, &["init", "-q", "--bare", "noup.git"]);
    git(&d, &["remote", "add", "origin", bare.to_str().unwrap()]);
    check(&d, &lim, "no-upstream", None);
    assert_eq!(
        finding(&d, &lim, "no-upstream").fix,
        Some(HealthFix::SetUpstream {
            branch: "main".into()
        })
    );
    git(&d, &["push", "-q", "-u", "origin", "main"]);
    assert!(!ids(&d, &lim).contains(&"no-upstream".to_owned()));

    // loose-objects
    let d = plain_repo(t, "loose");
    assert!(!ids(&d, &lim).contains(&"loose-objects".to_owned()));
    let small = HealthLimits {
        loose: 3,
        ..HealthLimits::default()
    };
    check(&d, &small, "loose-objects", None);
    git(&d, &["gc", "-q"]);
    assert!(
        !ids(&d, &small).contains(&"loose-objects".to_owned()),
        "packed"
    );

    // shallow
    let d = plain_repo(t, "deep");
    assert!(!ids(&d, &lim).contains(&"shallow".to_owned()));
    let s = t.join("shallow");
    git(
        t,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            &format!("file://{}", d.display()),
            "shallow",
        ],
    );
    check(&s, &lim, "shallow", None);

    // lfs-missing: a pointer in the index whose object was never downloaded
    let d = plain_repo(t, "lfs");
    assert!(!ids(&d, &lim).contains(&"lfs-missing".to_owned()));
    write(
        &d,
        ".gitattributes",
        "*.dat filter=lfs diff=lfs merge=lfs -text\n",
    );
    let pointer = LfsPointer {
        oid: "a".repeat(64),
        size: 12,
    };
    write(&d, "x.dat", rpt_app::lfs::pointer::encode(&pointer));
    git_at(&d, T0 + 9, &["add", "-A"]);
    git_at(&d, T0 + 9, &["commit", "-q", "-m", "pointer"]);
    check(&d, &lim, "lfs-missing", None);
    assert_eq!(
        finding(&d, &lim, "lfs-missing").fix,
        Some(HealthFix::DownloadLfs)
    );

    // submodules-uninitialized: a clone without --recurse-submodules
    let sub = plain_repo(t, "subsrc");
    let sup = plain_repo(t, "super");
    git_at(
        &sup,
        T0 + 7,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            sub.to_str().unwrap(),
            "sub",
        ],
    );
    git_at(&sup, T0 + 8, &["commit", "-q", "-m", "submodule"]);
    assert!(
        !ids(&sup, &lim).contains(&"submodules-uninitialized".to_owned()),
        "initialized"
    );
    let c = t.join("superclone");
    git(
        t,
        &[
            "clone",
            "-q",
            &format!("file://{}", sup.display()),
            "superclone",
        ],
    );
    check(&c, &lim, "submodules-uninitialized", None);
    assert_eq!(
        finding(&c, &lim, "submodules-uninitialized").fix,
        Some(HealthFix::InitSubmodules)
    );

    // snapshots-size: what RepoTailor keeps of its own
    let d = plain_repo(t, "own");
    assert!(!ids(&d, &lim).contains(&"snapshots-size".to_owned()));
    let blob = pipe(&d, &["hash-object", "-w", "--stdin"], &"s".repeat(5000));
    let tree = pipe(
        &d,
        &["mktree"],
        &format!("100644 blob {}\tfiles.bin\n", blob.trim()),
    );
    let c = git_at(&d, T0, &["commit-tree", tree.trim(), "-m", "snapshot"]);
    git(
        &d,
        &["update-ref", "refs/repotailor/snapshots/main/1-0", c.trim()],
    );
    let own_small = HealthLimits {
        own_bytes: 4000,
        ..HealthLimits::default()
    };
    check(&d, &own_small, "snapshots-size", None);
    let report = health_on(&d, &own_small, &|_| None).unwrap();
    assert!(report.own.bytes >= 5000, "{report:#?}");
    assert_eq!(
        finding(&d, &own_small, "snapshots-size").fix,
        Some(HealthFix::PruneSnapshots)
    );
    assert!(
        !ids(&d, &lim).contains(&"snapshots-size".to_owned()),
        "256 MiB is the default"
    );

    // hooks-shell: the machine has no shell for the hooks
    let d = plain_repo(t, "hooks");
    assert!(!ids(&d, &lim).contains(&"hooks-shell".to_owned()));
    check(&d, &lim, "hooks-shell", Some("pre-commit needs a shell"));

    assert_eq!(
        fired.iter().map(String::as_str).collect::<BTreeSet<_>>(),
        HEALTH_CHECKS.iter().copied().collect::<BTreeSet<_>>(),
        "every check has a fixture"
    );
}
