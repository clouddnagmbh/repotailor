// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 8, strand D, gate points W8-6 and W8-7 (docs/wellen/welle-8.md): the numbers behind the
//! sync cluster and the compare view equal real `git` (`rev-list --left-right --count`,
//! `merge-base`, `log a..b`, `diff --name-only`); a long side is capped with the total kept; the
//! read never changes a byte of `.git`.

#[path = "sync_fixture/mod.rs"]
mod sync_fixture;

use std::collections::BTreeMap;
use std::path::Path;

use rpt_app::sync_overview::{MAX_COMMITS, SyncOverviewService as _, SyncOverviews};
use sync_fixture::{fixture, git, write};

fn lines(text: String) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

fn commit(dir: &Path, file: &str, text: &str, message: &str) {
    write(dir, file, text);
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

/// Every file of `.git` with its bytes.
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

/// Diverged: two local commits, three remote ones, one file changed on both sides.
fn diverged() -> sync_fixture::Fixture {
    let f = fixture();
    commit(&f.work, "src/app.txt", "mine\n", "Change app");
    commit(&f.work, "mine.txt", "x\n", "Add mine");
    f.they_push("src/app.txt", "theirs\n", "Their app");
    f.they_push("a.txt", "a\n", "Their a");
    f.they_push("b.txt", "b\n", "Their b");
    git(&f.work, &["fetch", "-q"]);
    f
}

#[test]
fn w8_6_sync_overview_equals_git() {
    let f = diverged();
    let o = SyncOverviews.overview(&f.work, None).unwrap();
    assert_eq!(o.branch, "main");
    assert_eq!(o.upstream.as_deref(), Some("origin/main"));
    let counts = git(
        &f.work,
        &["rev-list", "--left-right", "--count", "main...origin/main"],
    );
    let mut it = counts.split_whitespace();
    assert_eq!(o.ahead.to_string(), it.next().unwrap());
    assert_eq!(o.behind.to_string(), it.next().unwrap());
    assert_eq!(
        o.base.as_deref(),
        Some(git(&f.work, &["merge-base", "main", "origin/main"]).trim())
    );
    let ids = |v: &[rpt_app::sync_overview::CommitBrief]| -> Vec<String> {
        v.iter().map(|c| c.id.clone()).collect()
    };
    assert_eq!(
        ids(&o.outgoing),
        lines(git(&f.work, &["log", "--format=%H", "origin/main..main"]))
    );
    assert_eq!(
        ids(&o.incoming),
        lines(git(&f.work, &["log", "--format=%H", "main..origin/main"]))
    );
    assert_eq!(o.incoming[0].summary, "Their b");
    assert!(!o.incoming[0].author.is_empty());
    assert_eq!(o.outgoing[0].author, "Ada");
    // touched on both sides: the intersection of the two name-only diffs.
    let base = o.base.clone().unwrap();
    let names = |to: &str| -> std::collections::BTreeSet<String> {
        lines(git(&f.work, &["diff", "--name-only", &base, to]))
            .into_iter()
            .map(|p| format!("/{p}"))
            .collect()
    };
    let both: Vec<String> = names("main")
        .intersection(&names("origin/main"))
        .cloned()
        .collect();
    assert_eq!(o.touched_both, both);
    assert_eq!(o.touched_both, vec!["/src/app.txt"]);
    assert!(o.fetched_at.is_some());
}

#[test]
fn w8_6_the_other_states() {
    let f = fixture();
    // Nothing to do.
    let o = SyncOverviews.overview(&f.work, None).unwrap();
    assert_eq!((o.ahead, o.behind), (0, 0));
    assert!(o.incoming.is_empty() && o.outgoing.is_empty() && o.touched_both.is_empty());
    // Only behind.
    f.they_push("a.txt", "a\n", "Their a");
    git(&f.work, &["fetch", "-q"]);
    let o = SyncOverviews.overview(&f.work, None).unwrap();
    assert_eq!((o.ahead, o.behind), (0, 1));
    assert!(o.touched_both.is_empty());
    // Only ahead.
    git(&f.work, &["merge", "-q", "--ff-only", "origin/main"]);
    commit(&f.work, "c.txt", "c\n", "Add c");
    let o = SyncOverviews.overview(&f.work, None).unwrap();
    assert_eq!((o.ahead, o.behind), (1, 0));
    // No upstream.
    git(&f.work, &["switch", "-q", "-c", "feature/x"]);
    let o = SyncOverviews.overview(&f.work, None).unwrap();
    assert_eq!(o.branch, "feature/x");
    assert_eq!(o.upstream, None);
    assert_eq!((o.ahead, o.behind), (0, 0));
    // Another branch than the checked-out one.
    let o = SyncOverviews.overview(&f.work, Some("main")).unwrap();
    assert_eq!((o.branch.as_str(), o.ahead), ("main", 1));
    // Detached.
    git(&f.work, &["checkout", "-q", "--detach"]);
    let o = SyncOverviews.overview(&f.work, None).unwrap();
    assert_eq!(o.branch, "");
}

#[test]
fn w8_7_compare_equals_git_log_both_ways() {
    let f = diverged();
    git(&f.work, &["branch", "side", "origin/main~1"]);
    let o = SyncOverviews
        .overview_against(&f.work, Some("main"), Some("side"))
        .unwrap();
    assert_eq!(o.upstream.as_deref(), Some("side"));
    let count = |range: &str| lines(git(&f.work, &["log", "--format=%H", range])).len() as u32;
    assert_eq!(o.ahead, count("side..main"));
    assert_eq!(o.behind, count("main..side"));
    assert_eq!(
        o.outgoing.iter().map(|c| c.id.clone()).collect::<Vec<_>>(),
        lines(git(&f.work, &["log", "--format=%H", "side..main"]))
    );
    let swapped = SyncOverviews
        .overview_against(&f.work, Some("side"), Some("main"))
        .unwrap();
    assert_eq!((swapped.ahead, swapped.behind), (o.behind, o.ahead));
    assert!(
        SyncOverviews
            .overview_against(&f.work, Some("main"), Some("no-such-branch"))
            .is_err()
    );
}

#[test]
fn w8_6_sync_overview_is_capped() {
    let f = fixture();
    // 1 000 commits on one side in one fast import.
    let mut stream = String::new();
    for i in 0..1_000 {
        stream.push_str(&format!(
            "commit refs/heads/main\ncommitter Ada <ada@example.org> {} +0000\ndata 2\nc{}\n",
            1_700_000_000 + i,
            i % 10
        ));
        if i == 0 {
            stream.push_str("from refs/heads/main^0\n");
        }
        stream.push('\n');
    }
    let mut child = std::process::Command::new("git")
        .args(["fast-import", "--quiet", "--force"])
        .current_dir(&f.work)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), stream.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
    let o = SyncOverviews.overview(&f.work, None).unwrap();
    assert_eq!(o.ahead, 1_000);
    assert_eq!(o.outgoing.len(), MAX_COMMITS);
    assert_eq!(o.behind, 0);
}

#[test]
fn w8_6_sync_overview_never_writes() {
    let f = diverged();
    let before = dot_git(&f.work);
    SyncOverviews.overview(&f.work, None).unwrap();
    SyncOverviews
        .overview_against(&f.work, Some("main"), Some("origin/main"))
        .unwrap();
    assert!(dot_git(&f.work) == before, ".git changed");
}
