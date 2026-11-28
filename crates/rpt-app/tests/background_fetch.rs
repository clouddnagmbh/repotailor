// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand C, gate point C-4: the background fetch against a remote on this machine.
//! It updates "behind" without being asked, rests while an action runs in the repository, is
//! switchable and keeps to its interval, reports failures quietly, and writes nothing but
//! remote-tracking refs. (That it speaks to no host but the remote is the canary check.)

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rpt_app::workspace::{self, Activity, BackgroundFetch, SyncSettings};
use tk_git::NoCredentials;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .output()
        .expect("git is installed");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

struct Setup {
    _dir: tempfile::TempDir,
    server: PathBuf,
    work: PathBuf,
    other: PathBuf,
    id: String,
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let server = root.join("server.git");
    std::fs::create_dir(&server).unwrap();
    git(&server, &["init", "-q", "--bare", "-b", "main"]);
    for name in ["work", "other"] {
        git(&root, &["clone", "-q", server.to_str().unwrap(), name]);
    }
    let (work, other) = (root.join("work"), root.join("other"));
    git(&other, &["checkout", "-q", "-b", "main"]);
    std::fs::write(other.join("a.txt"), "a\n").unwrap();
    git(&other, &["add", "-A"]);
    git(&other, &["commit", "-q", "-m", "first"]);
    git(&other, &["push", "-q", "-u", "origin", "main"]);
    git(&work, &["pull", "-q", "origin", "main"]);
    git(
        &work,
        &["branch", "-q", "--set-upstream-to=origin/main", "main"],
    );
    let id = work.display().to_string();
    Setup {
        _dir: dir,
        server,
        work,
        other,
        id,
    }
}

fn push_commit(s: &Setup, name: &str) {
    std::fs::write(s.other.join(name), "x\n").unwrap();
    git(&s.other, &["add", "-A"]);
    git(&s.other, &["commit", "-q", "-m", name]);
    git(&s.other, &["push", "-q", "origin", "main"]);
}

fn behind(s: &Setup) -> u32 {
    workspace::summary(&s.id, &s.work).unwrap().behind
}

fn fetcher() -> (Arc<Activity>, BackgroundFetch) {
    let activity = Arc::new(Activity::default());
    (activity.clone(), BackgroundFetch::new(activity))
}

const ON: SyncSettings = SyncSettings {
    background_fetch: true,
    interval_secs: 60,
};

#[test]
fn c4_a_background_fetch_updates_behind_and_writes_only_tracking_refs() {
    let s = setup();
    let (_, fetch) = fetcher();
    assert_eq!(behind(&s), 0);
    push_commit(&s, "b.txt");
    assert_eq!(behind(&s), 0, "nothing is fetched yet");

    let local_refs = |dir: &Path| {
        git(
            dir,
            &[
                "for-each-ref",
                "--format=%(refname) %(objectname)",
                "refs/heads",
                "refs/tags",
            ],
        )
    };
    let head_before = git(&s.work, &["rev-parse", "HEAD"]);
    let refs_before = local_refs(&s.work);
    let status_before = git(&s.work, &["status", "--porcelain"]);

    let done = fetch.tick(
        std::slice::from_ref(&s.id),
        &ON,
        &NoCredentials,
        Instant::now(),
    );
    assert_eq!(done, std::slice::from_ref(&s.id));
    assert_eq!(behind(&s), 1);
    assert_eq!(
        behind(&s),
        git(&s.work, &["rev-list", "--count", "main..origin/main"])
            .trim()
            .parse::<u32>()
            .unwrap()
    );

    // Only refs/remotes moved: branches, tags, HEAD, index and files are as they were, and no
    // journal entry exists (a fetch is not an undoable action).
    assert_eq!(git(&s.work, &["rev-parse", "HEAD"]), head_before);
    assert_eq!(local_refs(&s.work), refs_before);
    assert_eq!(git(&s.work, &["status", "--porcelain"]), status_before);
    assert!(!s.work.join(".git/repotailor").exists());
    assert!(s.work.join("a.txt").is_file() && !s.work.join("b.txt").exists());
}

#[test]
fn c4_it_rests_while_an_action_runs_and_keeps_to_its_interval() {
    let s = setup();
    let (activity, fetch) = fetcher();
    let ids = [s.id.clone()];
    push_commit(&s, "b.txt");

    let t0 = Instant::now();
    {
        let _action = activity.begin(&s.id);
        assert!(fetch.tick(&ids, &ON, &NoCredentials, t0).is_empty());
        assert_eq!(behind(&s), 0, "no fetch during an action");
    }
    assert!(!activity.is_busy(&s.id));
    assert_eq!(fetch.tick(&ids, &ON, &NoCredentials, t0).len(), 1);
    assert_eq!(behind(&s), 1);

    push_commit(&s, "c.txt");
    let soon = t0 + Duration::from_secs(30);
    assert!(fetch.tick(&ids, &ON, &NoCredentials, soon).is_empty());
    assert_eq!(behind(&s), 1, "not due yet");
    let later = t0 + Duration::from_secs(61);
    assert_eq!(fetch.tick(&ids, &ON, &NoCredentials, later).len(), 1);
    assert_eq!(behind(&s), 2);

    // Two nested actions: busy until both are done.
    let a = activity.begin(&s.id);
    let b = activity.begin(&s.id);
    drop(a);
    assert!(activity.is_busy(&s.id));
    drop(b);
    assert!(!activity.is_busy(&s.id));
}

#[test]
fn c4_it_can_be_turned_off() {
    let s = setup();
    let (_, fetch) = fetcher();
    push_commit(&s, "b.txt");
    let off = SyncSettings {
        background_fetch: false,
        interval_secs: 60,
    };
    assert!(
        fetch
            .tick(
                std::slice::from_ref(&s.id),
                &off,
                &NoCredentials,
                Instant::now()
            )
            .is_empty()
    );
    assert_eq!(behind(&s), 0);
    assert!(fetch.issues().is_empty());
}

#[test]
fn c4_a_failure_is_recorded_quietly_and_cleared_by_the_next_success() {
    let s = setup();
    let (_, fetch) = fetcher();
    let ids = [s.id.clone()];
    let hidden = s.server.with_extension("away");
    std::fs::rename(&s.server, &hidden).unwrap();

    let t0 = Instant::now();
    assert!(fetch.tick(&ids, &ON, &NoCredentials, t0).is_empty());
    let issues = fetch.issues();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].id, s.id);
    assert!(!issues[0].message.is_empty());
    // The repository itself is untouched and still readable.
    assert_eq!(behind(&s), 0);

    std::fs::rename(&hidden, &s.server).unwrap();
    push_commit(&s, "b.txt");
    let later = t0 + Duration::from_secs(61);
    assert_eq!(fetch.tick(&ids, &ON, &NoCredentials, later).len(), 1);
    assert!(fetch.issues().is_empty());
    assert_eq!(behind(&s), 1);

    // A repository that is no longer open loses its issue.
    std::fs::rename(&s.server, &hidden).unwrap();
    let much_later = later + Duration::from_secs(61);
    fetch.tick(&ids, &ON, &NoCredentials, much_later);
    assert_eq!(fetch.issues().len(), 1);
    fetch.tick(&[], &ON, &NoCredentials, much_later);
    assert!(fetch.issues().is_empty());
}

#[test]
fn c4_a_repository_without_remote_is_skipped_without_a_sign() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    let (_, fetch) = fetcher();
    let id = root.display().to_string();
    assert!(
        fetch
            .tick(&[id], &ON, &NoCredentials, Instant::now())
            .is_empty()
    );
    assert!(fetch.issues().is_empty());
}
