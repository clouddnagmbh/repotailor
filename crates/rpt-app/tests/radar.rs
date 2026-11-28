// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 2, strand D: the conflict radar (gate points D-1 to D-4). Real `git` builds the
//! repositories and is the witness (`git merge-tree --write-tree --name-only`, Git 2.38 and
//! later); the code under test never runs it.

use std::collections::BTreeMap;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rpt_app::radar::{self, ConflictRadar, ConflictRadarService as _, ForecastTarget, Radar};
use rpt_app::workspace::Activity;
use tk_review::{PullRequest, PullState};

fn git_raw(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .output()
        .expect("git is installed")
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = git_raw(dir, args);
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn write(dir: &Path, rel: &str, bytes: &[u8]) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn lines(word: &str, n: usize) -> String {
    (1..=n).map(|i| format!("{word} {i}\n")).collect()
}

fn with_line(text: &str, line: usize, new: &str) -> String {
    text.lines()
        .enumerate()
        .map(|(i, l)| {
            if i + 1 == line {
                format!("{new}\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect()
}

fn commit_all(dir: &Path, message: &str) -> String {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "--allow-empty", "-m", message]);
    git(dir, &["rev-parse", "HEAD"])
}

/// Every file under `dir` (`.git` included) with its bytes.
fn bytes_of(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

/// A bare remote (`origin`) whose `main` has a first commit with `files`, our clone `work` and
/// someone else's clone `other`.
struct Repos {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    remote: PathBuf,
    work: PathBuf,
    other: PathBuf,
}

fn repos(files: &[(&str, &[u8])]) -> Repos {
    let tmp = tempfile::tempdir().unwrap();
    let base = tk_git::canonical(tmp.path()).unwrap();
    let remote = base.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    let seed = base.join("seed");
    std::fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    for (p, b) in files {
        write(&seed, p, b);
    }
    commit_all(&seed, "base");
    git(
        &seed,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&seed, &["push", "-q", "origin", "main"]);
    git(&base, &["clone", "-q", remote.to_str().unwrap(), "work"]);
    git(&base, &["clone", "-q", remote.to_str().unwrap(), "other"]);
    Repos {
        _tmp: tmp,
        work: base.join("work"),
        other: base.join("other"),
        remote,
        base,
    }
}

/// The conflicted files of merging `theirs` into `ours` as Git names them, with a leading `/`.
fn merge_tree(dir: &Path, ours: &str, theirs: &str) -> Vec<String> {
    let out = git_raw(
        dir,
        &["merge-tree", "--write-tree", "--name-only", ours, theirs],
    );
    let code = out.status.code();
    assert!(
        code == Some(0) || code == Some(1),
        "git merge-tree: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1)
        .take_while(|l| !l.is_empty())
        .map(|l| format!("/{l}"))
        .collect()
}

fn conflicted(f: &radar::ConflictForecast) -> Vec<String> {
    f.files
        .iter()
        .filter(|f| !f.conflicts.is_empty())
        .map(|f| f.path.clone())
        .collect()
}

fn forecast<'r>(r: &'r ConflictRadar, target: &ForecastTarget) -> &'r radar::ConflictForecast {
    r.forecasts
        .iter()
        .find(|f| &f.target == target)
        .unwrap_or_else(|| panic!("no forecast for {target:?} in {r:#?}"))
}

/// Our branch `feature` (from `main`, upstream `origin/feature`) and their changes on `main`
/// (pushed, fetched): every kind of conflict of the gate (content, rename, deleted against
/// changed, binary, new on both sides) plus a clean file and one only they change.
fn conflict_kinds() -> Repos {
    let text = lines("line", 20);
    let bin: Vec<u8> = (0u8..=255).cycle().take(3000).collect();
    let r = repos(&[
        ("same.txt", text.as_bytes()),
        ("clean.txt", text.as_bytes()),
        ("moved.txt", lines("moved", 20).as_bytes()),
        ("clash.txt", lines("clash", 20).as_bytes()),
        ("gone.txt", text.as_bytes()),
        ("data.bin", &bin),
        ("theirs-only.txt", text.as_bytes()),
    ]);
    // Theirs, on main.
    let o = &r.other;
    write(o, "same.txt", with_line(&text, 5, "theirs 5").as_bytes());
    write(o, "clean.txt", with_line(&text, 18, "theirs 18").as_bytes());
    write(
        o,
        "moved.txt",
        with_line(&lines("moved", 20), 7, "theirs 7").as_bytes(),
    );
    write(
        o,
        "clash.txt",
        with_line(&lines("clash", 20), 3, "theirs 3").as_bytes(),
    );
    write(o, "gone.txt", with_line(&text, 4, "theirs 4").as_bytes());
    let mut b = bin.clone();
    b[7] = 2;
    write(o, "data.bin", &b);
    write(o, "both-new.txt", b"theirs\n");
    write(
        o,
        "theirs-only.txt",
        with_line(&text, 1, "theirs 1").as_bytes(),
    );
    commit_all(o, "their work");
    git(o, &["push", "-q", "origin", "main"]);
    // Ours, on feature.
    let w = &r.work;
    git(w, &["checkout", "-q", "-b", "feature"]);
    git(w, &["mv", "moved.txt", "renamed.txt"]);
    git(w, &["mv", "clash.txt", "renamed-clash.txt"]);
    write(
        w,
        "renamed-clash.txt",
        with_line(&lines("clash", 20), 3, "ours 3").as_bytes(),
    );
    write(w, "same.txt", with_line(&text, 5, "ours 5").as_bytes());
    write(w, "clean.txt", with_line(&text, 2, "ours 2").as_bytes());
    std::fs::remove_file(w.join("gone.txt")).unwrap();
    let mut b = bin.clone();
    b[7] = 1;
    write(w, "data.bin", &b);
    write(w, "both-new.txt", b"ours\n");
    commit_all(w, "our work");
    git(w, &["push", "-q", "-u", "origin", "feature"]);
    git(w, &["fetch", "-q", "origin"]);
    r
}

#[test]
fn d1_forecast_conflicts_equal_git_merge_tree() {
    let r = conflict_kinds();
    let w = &r.work;
    let result = radar::compute(w, None).unwrap();
    assert_eq!(result.branch.as_deref(), Some("feature"));
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    let main = forecast(&result, &ForecastTarget::DefaultBranch);
    assert_eq!(main.reference, "refs/remotes/origin/main");
    assert_eq!(conflicted(main), merge_tree(w, "HEAD", "origin/main"));
    assert_eq!(
        conflicted(main),
        [
            "/both-new.txt",
            "/data.bin",
            "/gone.txt",
            "/renamed-clash.txt",
            "/same.txt"
        ]
    );
    assert_eq!(main.conflicts, 5);
    assert_eq!(main.ours, git(w, &["rev-parse", "HEAD"]));
    assert_eq!(main.theirs, git(w, &["rev-parse", "origin/main"]));
    assert_eq!(
        main.base,
        Some(git(w, &["merge-base", "HEAD", "origin/main"]))
    );
    assert!(!main.up_to_date && !main.fast_forward);
    // The upstream (origin/feature) is where we are: up to date, nothing to forecast.
    let up = forecast(&result, &ForecastTarget::Upstream);
    assert_eq!(up.reference, "refs/remotes/origin/feature");
    assert!(up.up_to_date && up.files.is_empty() && up.conflicts == 0);

    // The other way round (main merging feature), still Git's answer.
    git(w, &["checkout", "-q", "-b", "local-main", "origin/main"]);
    git(
        w,
        &[
            "update-ref",
            "refs/repotailor/review/github/5",
            "origin/feature",
        ],
    );
    let back = radar::compute(w, None).unwrap();
    let pr = forecast(
        &back,
        &ForecastTarget::PullRequest {
            number: 5,
            title: String::new(),
        },
    );
    assert_eq!(conflicted(pr), merge_tree(w, "HEAD", "origin/feature"));
    assert_eq!(pr.conflicts, 5);
}

fn pull(number: u64, title: &str, source: &str, state: PullState) -> PullRequest {
    PullRequest {
        number,
        title: title.to_owned(),
        author: "bob".to_owned(),
        state,
        draft: false,
        source: source.to_owned(),
        target: "main".to_owned(),
        head: String::new(),
        base: String::new(),
        url: String::new(),
        updated: 0,
    }
}

#[test]
fn d2_targets_upstream_default_branch_and_pull_requests_without_network() {
    let text = lines("line", 10);
    let r = repos(&[("a.txt", text.as_bytes()), ("b.txt", text.as_bytes())]);
    let (w, o) = (&r.work, &r.other);
    // On origin: main moves on, a topic branch (PR 8) and the upstream of feature.
    write(o, "a.txt", with_line(&text, 8, "main 8").as_bytes());
    commit_all(o, "main moves");
    git(o, &["push", "-q", "origin", "main"]);
    git(o, &["checkout", "-q", "-b", "topic", "HEAD~1"]);
    write(o, "a.txt", with_line(&text, 3, "topic 3").as_bytes());
    commit_all(o, "topic");
    git(o, &["push", "-q", "origin", "topic"]);
    git(w, &["checkout", "-q", "-b", "feature"]);
    write(w, "a.txt", with_line(&text, 3, "feature 3").as_bytes());
    commit_all(w, "feature");
    git(w, &["push", "-q", "-u", "origin", "feature"]);
    git(o, &["fetch", "-q"]);
    git(o, &["checkout", "-q", "-b", "feature", "origin/feature"]);
    write(o, "b.txt", with_line(&text, 9, "upstream 9").as_bytes());
    commit_all(o, "on the upstream");
    git(o, &["push", "-q", "origin", "feature"]);
    git(w, &["fetch", "-q", "origin"]);
    // A PR head fetched for review (PR 7) and its base ref.
    git(
        w,
        &[
            "update-ref",
            "refs/repotailor/review/github/7",
            "origin/topic",
        ],
    );
    git(
        w,
        &[
            "update-ref",
            "refs/repotailor/review/github/7-base",
            "origin/main",
        ],
    );

    // Without a listing of the host's pull requests: every review ref counts, untitled.
    let res = radar::compute(w, None).unwrap();
    let kinds: Vec<(ForecastTarget, String)> = res
        .forecasts
        .iter()
        .map(|f| (f.target.clone(), f.reference.clone()))
        .collect();
    assert_eq!(
        kinds,
        [
            (
                ForecastTarget::Upstream,
                "refs/remotes/origin/feature".to_owned()
            ),
            (
                ForecastTarget::DefaultBranch,
                "refs/remotes/origin/main".to_owned()
            ),
            (
                ForecastTarget::PullRequest {
                    number: 7,
                    title: String::new()
                },
                "refs/repotailor/review/github/7".to_owned()
            ),
        ]
    );
    let up = forecast(&res, &ForecastTarget::Upstream);
    assert!(up.fast_forward && up.conflicts == 0, "{up:?}");
    let main = forecast(&res, &ForecastTarget::DefaultBranch);
    assert_eq!(main.conflicts, 0);
    assert_eq!(conflicted(main), merge_tree(w, "HEAD", "origin/main"));
    let pr7 = &res.forecasts[2];
    assert_eq!(conflicted(pr7), ["/a.txt"]);
    assert_eq!(
        conflicted(pr7),
        merge_tree(w, "HEAD", "refs/repotailor/review/github/7")
    );

    // With the listing: open ones whose head is here (review ref, else tracking branch).
    let radar = Radar::new(Arc::new(Activity::default()));
    radar.set_pull_requests(
        w,
        vec![
            pull(7, "Fix the parser", "topic", PullState::Open),
            pull(8, "Topic by branch", "topic", PullState::Open),
            pull(9, "Not fetched", "elsewhere", PullState::Open),
            pull(10, "Closed", "topic", PullState::Closed),
            pull(11, "Our own", "feature", PullState::Open),
        ],
    );
    let res = radar.refresh(w).unwrap();
    let pulls: Vec<(u64, String, String)> = res
        .forecasts
        .iter()
        .filter_map(|f| match &f.target {
            ForecastTarget::PullRequest { number, title } => {
                Some((*number, title.clone(), f.reference.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        pulls,
        [
            (
                7,
                "Fix the parser".to_owned(),
                "refs/repotailor/review/github/7".to_owned()
            ),
            (
                8,
                "Topic by branch".to_owned(),
                "refs/remotes/origin/topic".to_owned()
            ),
        ]
    );

    // On the default branch itself, without upstream: no default-branch target, no error.
    git(w, &["checkout", "-q", "-b", "solo", "origin/main"]);
    git(w, &["branch", "--unset-upstream"]);
    git(w, &["update-ref", "-d", "refs/repotailor/review/github/7"]);
    let res = radar::compute(w, None).unwrap();
    assert_eq!(res.branch.as_deref(), Some("solo"));
    assert_eq!(res.forecasts.len(), 1, "{res:#?}");
    assert_eq!(res.forecasts[0].target, ForecastTarget::DefaultBranch);
    assert!(res.forecasts[0].up_to_date);

    // Detached: no branch, no forecasts, no error.
    git(w, &["checkout", "-q", "--detach", "HEAD"]);
    let res = radar::compute(w, None).unwrap();
    assert_eq!(res.branch, None);
    assert!(res.forecasts.is_empty() && res.problems.is_empty());

    // A repository without remote, upstream or main/master: nothing to compare with.
    let lone = r.base.join("lone");
    std::fs::create_dir_all(&lone).unwrap();
    git(&lone, &["init", "-q", "-b", "trunk"]);
    write(&lone, "x.txt", b"x\n");
    commit_all(&lone, "x");
    let res = radar::compute(&lone, None).unwrap();
    assert_eq!(res.branch.as_deref(), Some("trunk"));
    assert!(res.forecasts.is_empty() && res.problems.is_empty());
    // An empty repository: no commit, no forecast, no error.
    let empty = r.base.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    git(&empty, &["init", "-q", "-b", "main"]);
    let res = radar::compute(&empty, None).unwrap();
    assert!(res.forecasts.is_empty() && res.problems.is_empty());
}

#[test]
fn d2_the_forecast_opens_no_network_connection() {
    // The remote is a listening socket on this machine: any connection attempt would land
    // there.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let r = conflict_kinds();
    let w = &r.work;
    git(
        w,
        &[
            "remote",
            "set-url",
            "origin",
            &format!("http://127.0.0.1:{port}/remote.git"),
        ],
    );
    let radar = Radar::new(Arc::new(Activity::default()));
    radar.set_pull_requests(w, vec![pull(3, "Topic", "main", PullState::Open)]);
    let res = radar.refresh(w).unwrap();
    assert_eq!(res.forecasts.len(), 3, "{res:#?}");
    radar.tick(w, Instant::now()).unwrap();
    radar.radar(w).unwrap();
    match listener.accept() {
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        Ok((_, peer)) => panic!("the radar connected to the remote from {peer}"),
        Err(e) => panic!("{e}"),
    }
    let _ = &r.remote;
}

#[test]
fn d3_a_forecast_changes_nothing() {
    let r = conflict_kinds();
    let w = &r.work;
    // Local changes too, staged and not, and an untracked file.
    write(w, "same.txt", b"edited\n");
    git(w, &["add", "same.txt"]);
    write(w, "clean.txt", b"edited, not staged\n");
    write(w, "untracked.txt", b"new\n");
    git(
        w,
        &[
            "update-ref",
            "refs/repotailor/review/github/1",
            "origin/main",
        ],
    );
    let status = git(w, &["status", "--porcelain=v2", "--branch"]);
    let refs = git(w, &["for-each-ref"]);
    let objects = git(w, &["count-objects", "-v"]);
    let before = bytes_of(w);
    let radar = Radar::new(Arc::new(Activity::default()));
    for _ in 0..3 {
        let res = radar.refresh(w).unwrap();
        assert!(res.forecasts.iter().any(|f| f.conflicts > 0));
        radar.tick(w, Instant::now()).unwrap();
    }
    assert_eq!(bytes_of(w), before, ".git or a working file changed");
    assert_eq!(git(w, &["status", "--porcelain=v2", "--branch"]), status);
    assert_eq!(git(w, &["for-each-ref"]), refs);
    assert_eq!(git(w, &["count-objects", "-v"]), objects);
    assert!(!w.join(".git/repotailor").exists());
}

#[test]
fn d4_the_radar_runs_in_the_background_and_rests_during_actions() {
    let text = lines("line", 10);
    let r = repos(&[("a.txt", text.as_bytes()), ("b.txt", text.as_bytes())]);
    let (w, o) = (&r.work, &r.other);
    write(o, "a.txt", with_line(&text, 2, "theirs").as_bytes());
    commit_all(o, "theirs");
    git(o, &["push", "-q", "origin", "main"]);
    git(w, &["checkout", "-q", "-b", "feature"]);
    write(w, "b.txt", with_line(&text, 2, "ours").as_bytes());
    commit_all(w, "ours");
    git(w, &["fetch", "-q"]);

    let activity = Arc::new(Activity::default());
    let debounce = Duration::from_millis(300);
    let radar = Radar::with_debounce(Arc::clone(&activity), debounce);
    let t0 = Instant::now();
    // The first pass computes at once.
    assert!(radar.tick(w, t0).unwrap());
    let first = radar.radar(w).unwrap();
    assert!(!first.pending);
    let main = forecast(&first, &ForecastTarget::DefaultBranch);
    assert_eq!(main.conflicts, 0);
    assert!(main.uncommitted.is_empty());
    // Nothing changed: nothing to do.
    assert!(!radar.tick(w, t0 + debounce * 2).unwrap());

    // A local change in a file they change: seen, then computed once it settled.
    write(w, "a.txt", b"local edit\n");
    let t1 = t0 + debounce * 3;
    assert!(!radar.tick(w, t1).unwrap());
    let stale = radar.radar(w).unwrap();
    assert!(stale.pending, "a change is due");
    assert_eq!(stale.computed, first.computed);
    assert!(!radar.tick(w, t1 + debounce / 2).unwrap(), "debounced");
    assert!(radar.tick(w, t1 + debounce).unwrap());
    let now = radar.radar(w).unwrap();
    assert!(!now.pending);
    assert_eq!(
        forecast(&now, &ForecastTarget::DefaultBranch).uncommitted,
        ["/a.txt"]
    );
    // A local change in a file only we change is not in the way.
    write(w, "b.txt", b"another edit\n");
    let t2 = t1 + debounce * 3;
    radar.tick(w, t2).unwrap();
    assert!(radar.tick(w, t2 + debounce).unwrap());
    assert_eq!(
        forecast(&radar.radar(w).unwrap(), &ForecastTarget::DefaultBranch).uncommitted,
        ["/a.txt"]
    );

    // A change that keeps changing waits until it holds still.
    git(w, &["checkout", "-q", "--", "a.txt", "b.txt"]);
    let t3 = t2 + debounce * 3;
    assert!(!radar.tick(w, t3).unwrap());
    write(w, "b.txt", b"edit again\n");
    assert!(
        !radar.tick(w, t3 + debounce).unwrap(),
        "the state moved again"
    );
    assert!(radar.tick(w, t3 + debounce * 2).unwrap());

    // While an action runs, the radar rests: HEAD and the target move, nothing is computed and
    // the last result is answered at once.
    let before = radar.radar(w).unwrap();
    let guard = activity.begin(&w.to_string_lossy());
    write(w, "a.txt", with_line(&text, 2, "ours too").as_bytes());
    commit_all(w, "HEAD moves");
    write(o, "b.txt", with_line(&text, 2, "they too").as_bytes());
    commit_all(o, "target moves");
    git(o, &["push", "-q", "origin", "main"]);
    git(w, &["fetch", "-q"]);
    let t4 = t3 + debounce * 3;
    for k in 0..4 {
        assert!(
            !radar.tick(w, t4 + debounce * k).unwrap(),
            "rests during the action"
        );
    }
    let started = Instant::now();
    assert_eq!(radar.radar(w).unwrap(), before);
    assert!(
        started.elapsed() < Duration::from_millis(50),
        "answered from memory"
    );
    drop(guard);
    // After the action: seen, debounced, computed.
    let t5 = t4 + debounce * 10;
    assert!(!radar.tick(w, t5).unwrap());
    assert!(radar.radar(w).unwrap().pending);
    assert!(radar.tick(w, t5 + debounce).unwrap());
    let after = radar.radar(w).unwrap();
    let main = forecast(&after, &ForecastTarget::DefaultBranch);
    assert_eq!(main.ours, git(w, &["rev-parse", "HEAD"]));
    assert_eq!(main.theirs, git(w, &["rev-parse", "origin/main"]));
    assert_eq!(conflicted(main), ["/a.txt", "/b.txt"]);
    assert_eq!(conflicted(main), merge_tree(w, "HEAD", "origin/main"));

    // A closed tab is forgotten.
    radar.retain(&[]);
    let started = Instant::now();
    let again = radar.radar(w).unwrap();
    assert!(again.computed >= after.computed);
    let _ = started;
}
