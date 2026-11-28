// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 8, strand E (W8-9): the statistics equal what real `git` says for the same history, with
//! and without a path and a range; a cancelled run leaves nothing; reading changes no byte.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use rpt_app::stats::{Stats, StatsQuery, StatsService};

const DAY: i64 = 86_400;
/// 2023-11-14 00:00:00 UTC, a Tuesday.
const T0: i64 = 1_699_920_000;

fn git(dir: &Path, args: &[&str], author: (&str, &str), at: i64) -> String {
    let date = format!("{at} +0000");
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", author.0)
        .env("GIT_AUTHOR_EMAIL", author.1)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_NAME", "Committer")
        .env("GIT_COMMITTER_EMAIL", "committer@example.org")
        // The committer time differs from the author time on purpose: the numbers are author time.
        .env("GIT_COMMITTER_DATE", format!("{} +0000", at + 5 * DAY))
        .env("TZ", "UTC")
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

const ADA: (&str, &str) = ("Ada Lovelace", "ada@example.org");
const GRACE: (&str, &str) = ("Grace Hopper", "grace@example.org");
const ALAN: (&str, &str) = ("Alan Turing", "alan@example.org");

fn write(dir: &Path, path: &str, text: &str) {
    let p = dir.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn commit(dir: &Path, who: (&str, &str), at: i64, msg: &str) {
    git(dir, &["add", "-A"], who, at);
    git(dir, &["commit", "-q", "-m", msg], who, at);
}

/// Some history with merges, a rename, a binary file, a deleted file and a side commit that a
/// `-s ours` merge hides from `git log -- dir/z.txt`.
fn fixture() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    git(d, &["init", "-q", "-b", "main"], ADA, T0);
    write(d, "a.txt", "one\ntwo\nthree\n");
    write(d, "dir/b.txt", "alpha\nbeta\n");
    write(d, "dir/z.txt", "z1\nz2\n");
    commit(d, ADA, T0 + 9 * 3600, "first");
    write(d, "a.txt", "one\n2\nthree\nfour\nfive\n");
    commit(d, GRACE, T0 + DAY + 14 * 3600, "second");
    git(d, &["checkout", "-q", "-b", "feat"], ADA, T0);
    write(d, "dir/c.txt", "c1\nc2\nc3\n");
    std::fs::write(d.join("blob.bin"), [0u8, 1, 2, 3, 0, 255]).unwrap();
    commit(d, ALAN, T0 + 2 * DAY + 23 * 3600 + 1800, "feature");
    git(d, &["checkout", "-q", "main"], ADA, T0);
    write(d, "dir/b.txt", "alpha\nBETA\ngamma\n");
    commit(d, ADA, T0 + 3 * DAY + 9 * 3600, "main work");
    git(
        d,
        &["merge", "-q", "--no-ff", "-m", "merge feat", "feat"],
        ADA,
        T0 + 4 * DAY + 10 * 3600,
    );
    // A side commit on dir/z.txt that `-s ours` throws away.
    git(d, &["checkout", "-q", "-b", "side"], ADA, T0);
    write(d, "dir/z.txt", "z1\nz2\nz-side\n");
    commit(d, GRACE, T0 + 5 * DAY + 11 * 3600, "side change");
    git(d, &["checkout", "-q", "main"], ADA, T0);
    git(
        d,
        &["merge", "-q", "--no-ff", "-s", "ours", "-m", "ours", "side"],
        ADA,
        T0 + 6 * DAY + 12 * 3600,
    );
    write(d, "a.txt", "one\n2\nthree\nfour\nfive\nsix\n");
    commit(d, GRACE, T0 + 7 * DAY + 9 * 3600, "more");
    git(d, &["rm", "-q", "dir/b.txt"], ADA, T0);
    commit(d, ADA, T0 + 7 * DAY + 20 * 3600, "drop b");
    tmp
}

fn query(path: Option<&str>, since: Option<i64>, until: Option<i64>) -> StatsQuery {
    StatsQuery {
        path: path.map(str::to_owned),
        since,
        until,
    }
}

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

/// `(author time, name, email)` of the commits `git log` shows for the path, in the range.
fn oracle_commits(
    d: &Path,
    path: Option<&str>,
    since: Option<i64>,
    until: Option<i64>,
) -> Vec<(i64, String, String)> {
    let mut args = vec!["log", "--format=%at%x09%an%x09%ae"];
    let p;
    if let Some(path) = path {
        p = path.trim_start_matches('/').to_owned();
        args.push("--");
        args.push(&p);
    }
    git(d, &args, ADA, T0)
        .lines()
        .map(|l| {
            let mut f = l.split('\t');
            (
                f.next().unwrap().parse::<i64>().unwrap(),
                f.next().unwrap().to_owned(),
                f.next().unwrap().to_owned(),
            )
        })
        .filter(|(t, _, _)| since.is_none_or(|s| *t >= s) && until.is_none_or(|u| *t < u))
        .collect()
}

/// The same days, weekdays and hours as git formats them (`%u`, `%H`, `%F` in UTC).
fn oracle_dates(d: &Path, path: Option<&str>) -> Vec<(i64, String, u32, u32)> {
    let mut args = vec!["log", "--format=%at %ad", "--date=format-local:%F %u %H"];
    let p;
    if let Some(path) = path {
        p = path.trim_start_matches('/').to_owned();
        args.push("--");
        args.push(&p);
    }
    git(d, &args, ADA, T0)
        .lines()
        .map(|l| {
            let mut f = l.split(' ');
            let at = f.next().unwrap().parse().unwrap();
            let day = f.next().unwrap().to_owned();
            let weekday: u32 = f.next().unwrap().parse().unwrap();
            let hour: u32 = f.next().unwrap().parse().unwrap();
            (at, day, weekday - 1, hour)
        })
        .collect()
}

fn check_activity(d: &Path, path: Option<&str>, since: Option<i64>, until: Option<i64>) {
    let got = Stats
        .activity(d, &query(path, since, until), &never())
        .unwrap();
    let dates: Vec<_> = oracle_dates(d, path)
        .into_iter()
        .filter(|(t, ..)| since.is_none_or(|s| *t >= s) && until.is_none_or(|u| *t < u))
        .collect();
    let mut days: BTreeMap<String, u32> = BTreeMap::new();
    let (mut weekdays, mut hours) = ([0u32; 7], [0u32; 24]);
    for (_, day, wd, h) in &dates {
        *days.entry(day.clone()).or_default() += 1;
        weekdays[*wd as usize] += 1;
        hours[*h as usize] += 1;
    }
    let who = format!("path {path:?} since {since:?} until {until:?}");
    assert_eq!(got.total as usize, dates.len(), "total, {who}");
    assert_eq!(
        got.days
            .iter()
            .map(|d| (d.day.clone(), d.commits))
            .collect::<Vec<_>>(),
        days.into_iter().collect::<Vec<_>>(),
        "days, {who}"
    );
    assert_eq!(got.weekdays, weekdays, "weekdays, {who}");
    assert_eq!(got.hours, hours, "hours, {who}");
    assert_eq!(got.first, dates.iter().map(|d| d.0).min(), "first, {who}");
    assert_eq!(got.last, dates.iter().map(|d| d.0).max(), "last, {who}");
}

fn check_authors(d: &Path, path: Option<&str>, since: Option<i64>, until: Option<i64>) {
    let got = Stats
        .authors(d, &query(path, since, until), &never())
        .unwrap();
    let mut by: BTreeMap<(String, String), u32> = BTreeMap::new();
    for (_, n, e) in oracle_commits(d, path, since, until) {
        *by.entry((n, e)).or_default() += 1;
    }
    let who = format!("path {path:?} since {since:?} until {until:?}");
    assert_eq!(got.total, by.values().sum::<u32>(), "total, {who}");
    assert_eq!(
        got.authors
            .iter()
            .map(|a| ((a.name.clone(), a.email.clone()), a.commits))
            .collect::<Vec<_>>(),
        by.into_iter().collect::<Vec<_>>(),
        "authors, {who}"
    );
    // Sorted by name, never by count.
    let names: Vec<_> = got.authors.iter().map(|a| a.name.clone()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn w8_9_activity_equals_git_log() {
    let tmp = fixture();
    let d = tmp.path();
    check_activity(d, None, None, None);
    check_activity(d, Some("/dir"), None, None);
    check_activity(d, Some("/dir/z.txt"), None, None);
    check_activity(d, Some("/a.txt"), None, None);
    check_activity(d, None, Some(T0 + 2 * DAY), Some(T0 + 6 * DAY));
    check_activity(d, Some("/dir"), Some(T0 + 3 * DAY), None);
}

#[test]
fn w8_9_authors_equal_git_shortlog() {
    let tmp = fixture();
    let d = tmp.path();
    check_authors(d, None, None, None);
    check_authors(d, Some("/dir"), None, None);
    check_authors(d, Some("/dir/z.txt"), None, None);
    check_authors(d, None, Some(T0 + DAY), Some(T0 + 5 * DAY));
    // And once against `git shortlog -sne` itself (no mailmap in the fixture).
    let got = Stats
        .authors(d, &query(None, None, None), &never())
        .unwrap();
    let short = git(d, &["shortlog", "-sne", "HEAD"], ADA, T0);
    let mut want: Vec<(String, String, u32)> = short
        .lines()
        .map(|l| {
            let (n, rest) = l.trim().split_once('\t').unwrap();
            let (name, email) = rest.trim_end_matches('>').split_once(" <").unwrap();
            (name.to_owned(), email.to_owned(), n.parse().unwrap())
        })
        .collect();
    want.sort();
    let have: Vec<_> = got
        .authors
        .iter()
        .map(|a| (a.name.clone(), a.email.clone(), a.commits))
        .collect();
    assert_eq!(have, want);
}

type Row = (u32, u64, u64, i64);

/// `git log --numstat --no-renames` summed per file.
fn oracle_churn(d: &Path, path: Option<&str>) -> BTreeMap<String, Row> {
    let mut args = vec!["log", "--no-renames", "--numstat", "--format=@%at"];
    let p;
    if let Some(path) = path {
        p = path.trim_start_matches('/').to_owned();
        args.push("--");
        args.push(&p);
    }
    let mut out: BTreeMap<String, Row> = BTreeMap::new();
    let mut at = 0;
    for line in git(d, &args, ADA, T0).lines() {
        if let Some(t) = line.strip_prefix('@') {
            at = t.parse().unwrap();
        } else if !line.is_empty() {
            let mut f = line.split('\t');
            let (a, r, file) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap());
            let e = out.entry(format!("/{file}")).or_insert((0, 0, 0, i64::MIN));
            e.0 += 1;
            e.1 += a.parse::<u64>().unwrap_or(0);
            e.2 += r.parse::<u64>().unwrap_or(0);
            e.3 = e.3.max(at);
        }
    }
    out
}

#[test]
fn w8_9_churn_equals_git_numstat() {
    let tmp = fixture();
    let d = tmp.path();
    for path in [None, Some("/dir"), Some("/a.txt"), Some("/dir/b.txt")] {
        let got = Stats.churn(d, &query(path, None, None), &never()).unwrap();
        let have: BTreeMap<String, Row> = got
            .files
            .iter()
            .map(|f| {
                (
                    f.path.clone(),
                    (f.commits, f.added, f.removed, f.last_change),
                )
            })
            .collect();
        assert_eq!(have, oracle_churn(d, path), "churn for {path:?}");
        assert!(!got.truncated);
        let paths: Vec<_> = got.files.iter().map(|f| f.path.clone()).collect();
        let mut sorted = paths.clone();
        sorted.sort();
        assert_eq!(paths, sorted, "sorted by path, never by count");
    }
}

#[test]
fn w8_9_stats_cancel() {
    let tmp = fixture();
    let d = tmp.path();
    let flag = AtomicBool::new(true);
    // A tiny history may finish before the first check; a flag set up front must still stop a
    // run that has to look at many commits, so build one.
    for i in 0..300 {
        write(d, "bulk.txt", &format!("{i}\n"));
        commit(d, ADA, T0 + 8 * DAY + i, &format!("bulk {i}"));
    }
    for r in [
        Stats.activity(d, &query(None, None, None), &flag).err(),
        Stats.authors(d, &query(None, None, None), &flag).err(),
        Stats.churn(d, &query(None, None, None), &flag).err(),
    ] {
        let e = r.expect("a cancelled run is an error");
        assert_eq!(e, rpt_app::AppError::invalid("cancelled"));
    }
    flag.store(false, Ordering::Relaxed);
    assert!(Stats.activity(d, &query(None, None, None), &flag).is_ok());
}

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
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

#[test]
fn w8_9_stats_never_write() {
    let tmp = fixture();
    let d = tmp.path();
    let before = snapshot(d);
    let q = query(Some("/dir"), None, None);
    Stats.activity(d, &q, &never()).unwrap();
    Stats.authors(d, &q, &never()).unwrap();
    Stats.churn(d, &q, &never()).unwrap();
    assert_eq!(
        snapshot(d),
        before,
        "nothing in .git or the working tree changed"
    );
    assert!(!d.join(".git/repotailor").exists());
}

#[test]
fn an_empty_repository_has_empty_statistics() {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-q", "-b", "main"], ADA, T0);
    let a = Stats
        .activity(tmp.path(), &query(None, None, None), &never())
        .unwrap();
    assert_eq!((a.total, a.days.len(), a.first), (0, 0, None));
}

/// V15: the sparkline numbers of a tab equal the author times of `git log --format=%at` per UTC
/// day of the 28-day window that ends on the day of `now`.
#[test]
fn v15_tab_activity_equals_git_log() {
    let tmp = fixture();
    let d = tmp.path();
    let times: Vec<i64> = git(d, &["log", "--format=%at"], ADA, T0)
        .lines()
        .map(|l| l.parse().unwrap())
        .collect();
    // One `now` that sees every commit, one that has cut off the first days.
    for now in [T0 + 10 * DAY + 5, T0 + 30 * DAY + 12 * 3600] {
        let got = rpt_app::stats::tab_activity(d, now, &never()).unwrap();
        let today = now.div_euclid(DAY);
        let mut want = vec![0u32; 28];
        for t in &times {
            let i = t.div_euclid(DAY) - (today - 27);
            if (0..28).contains(&i) {
                want[i as usize] += 1;
            }
        }
        assert_eq!(got.days, want, "now {now}");
        assert_eq!(got.total, want.iter().sum::<u32>());
    }
    let late = rpt_app::stats::tab_activity(d, T0 + 30 * DAY, &never()).unwrap();
    assert!(
        (late.total as usize) < times.len(),
        "the window drops old commits"
    );
}
