// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand C, gate points C-1 and C-2 (and the files around them): tab summaries and the
//! worktree list against real `git` (the comparison tool of tests; the app never needs it), the
//! device settings, recent repositories, clone and init.

use std::path::{Path, PathBuf};
use std::process::Command;

use rpt_app::workspace::{self, CloneRequest, SyncSettings, TerminalSettings};
use rpt_app::{AppError, RepoSet, RepoTab};
use tk_git::NoCredentials;
use tk_git_types::repos::GitOperation;

fn git_cmd(dir: &Path, args: &[&str]) -> Command {
    let mut c = Command::new("git");
    c.args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org");
    c
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = git_cmd(dir, args).output().expect("git is installed");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit_all(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

fn canon(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap()
}

/// A bare "server", a clone "work" that is ahead by one and behind by two, with a mix of changes.
struct Fixture {
    _dir: tempfile::TempDir,
    work: PathBuf,
    server: PathBuf,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = canon(dir.path());
    let server = root.join("server.git");
    std::fs::create_dir(&server).unwrap();
    git(&server, &["init", "-q", "--bare", "-b", "main"]);
    let work = root.join("work");
    let other = root.join("other");
    git(&root, &["clone", "-q", server.to_str().unwrap(), "work"]);
    git(&work, &["checkout", "-q", "-b", "main"]);
    write(&work, "a.txt", "a\n");
    write(&work, "b.txt", "b\n");
    write(&work, "dir/c.txt", "c\n");
    commit_all(&work, "first");
    git(&work, &["push", "-q", "-u", "origin", "main"]);
    git(&root, &["clone", "-q", server.to_str().unwrap(), "other"]);
    // Behind: another clone pushes two commits.
    write(&other, "o1.txt", "1\n");
    commit_all(&other, "other one");
    write(&other, "o2.txt", "2\n");
    commit_all(&other, "other two");
    git(&other, &["push", "-q", "origin", "main"]);
    git(&work, &["fetch", "-q"]);
    // Ahead: one local commit.
    write(&work, "l.txt", "l\n");
    commit_all(&work, "local");
    // Changes: modified, staged, deleted, two untracked files in a new folder.
    write(&work, "a.txt", "a changed\n");
    write(&work, "dir/c.txt", "c changed\n");
    git(&work, &["add", "dir/c.txt"]);
    std::fs::remove_file(work.join("b.txt")).unwrap();
    write(&work, "fresh/one.txt", "1\n");
    write(&work, "fresh/two.txt", "2\n");
    Fixture {
        _dir: dir,
        work,
        server,
    }
}

type GitSummary = (Option<String>, Option<String>, u32, u32, u32);

/// `git status --porcelain=v2 --branch -uall`: (branch, upstream, ahead, behind, entries).
fn git_status(dir: &Path) -> GitSummary {
    let out = git(dir, &["status", "--porcelain=v2", "--branch", "-uall"]);
    let (mut branch, mut upstream, mut ahead, mut behind, mut entries) = (None, None, 0, 0, 0);
    for line in out.lines() {
        if let Some(h) = line.strip_prefix("# branch.head ") {
            branch = (h != "(detached)").then(|| h.to_owned());
        } else if let Some(u) = line.strip_prefix("# branch.upstream ") {
            upstream = Some(u.to_owned());
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            let mut it = ab.split(' ');
            ahead = it.next().unwrap().trim_start_matches('+').parse().unwrap();
            behind = it.next().unwrap().trim_start_matches('-').parse().unwrap();
        } else if !line.starts_with('#') {
            entries += 1;
        }
    }
    (branch, upstream, ahead, behind, entries)
}

fn assert_summary_matches_git(dir: &Path) {
    let id = dir.display().to_string();
    let s = workspace::summary(&id, dir).unwrap();
    let (branch, upstream, ahead, behind, changes) = git_status(dir);
    assert_eq!(s.id, id);
    assert_eq!(s.branch, branch, "branch of {}", dir.display());
    assert_eq!(s.upstream, upstream, "upstream");
    assert_eq!((s.ahead, s.behind), (ahead, behind), "ahead/behind");
    assert_eq!(s.changes, changes, "changes");
}

#[test]
fn c1_summary_matches_git_status() {
    let f = fixture();
    assert_summary_matches_git(&f.work);
    let s = workspace::summary("x", &f.work).unwrap();
    assert_eq!(
        (s.branch.as_deref(), s.upstream.as_deref()),
        (Some("main"), Some("origin/main"))
    );
    assert_eq!((s.ahead, s.behind), (1, 2));
    // a.txt, dir/c.txt, b.txt, fresh/one.txt, fresh/two.txt
    assert_eq!(s.changes, 5);
    assert_eq!(s.operation, None);
}

#[test]
fn c1_summary_of_a_clean_detached_and_unborn_repository() {
    let f = fixture();
    git(&f.work, &["stash", "-u", "-q"]);
    assert_summary_matches_git(&f.work);
    git(&f.work, &["checkout", "-q", "--detach", "HEAD"]);
    assert_summary_matches_git(&f.work);
    let s = workspace::summary("x", &f.work).unwrap();
    assert_eq!(s.branch, None);

    let dir = tempfile::tempdir().unwrap();
    let fresh = canon(dir.path());
    git(&fresh, &["init", "-q", "-b", "main"]);
    write(&fresh, "new.txt", "n\n");
    assert_summary_matches_git(&fresh);
}

#[test]
fn c1_summary_names_a_merge_that_stopped_on_conflicts() {
    let f = fixture();
    git(&f.work, &["stash", "-u", "-q"]);
    write(&f.work, "a.txt", "mine\n");
    commit_all(&f.work, "mine");
    git(&f.work, &["checkout", "-q", "-b", "theirs", "HEAD~1"]);
    write(&f.work, "a.txt", "theirs\n");
    commit_all(&f.work, "theirs");
    git(&f.work, &["checkout", "-q", "main"]);
    let status = git_cmd(&f.work, &["merge", "theirs"]).output().unwrap();
    assert!(!status.status.success(), "the merge must conflict");
    assert_summary_matches_git(&f.work);
    let s = workspace::summary("x", &f.work).unwrap();
    assert_eq!(s.operation, Some(GitOperation::Merge));
}

#[test]
fn c1_summary_of_a_folder_that_is_no_repository_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let err = workspace::summary("x", dir.path()).unwrap_err();
    assert!(matches!(err, AppError::NotFound { .. }), "{err:?}");
}

type GitWorktree = (String, Option<String>, String, bool, bool);

/// `git worktree list --porcelain` as (path, branch, head, locked, prunable) records.
fn git_worktrees(dir: &Path) -> Vec<GitWorktree> {
    let out = git(dir, &["worktree", "list", "--porcelain"]);
    out.split("\n\n")
        .filter(|b| !b.trim().is_empty())
        .map(|block| {
            let (mut path, mut branch, mut head, mut locked, mut prunable) =
                (String::new(), None, String::new(), false, false);
            for line in block.lines() {
                if let Some(p) = line.strip_prefix("worktree ") {
                    path = p.to_owned();
                } else if let Some(h) = line.strip_prefix("HEAD ") {
                    head = h.to_owned();
                } else if let Some(b) = line.strip_prefix("branch ") {
                    branch = Some(b.trim_start_matches("refs/heads/").to_owned());
                } else if line == "locked" || line.starts_with("locked ") {
                    locked = true;
                } else if line.starts_with("prunable") {
                    prunable = true;
                }
            }
            (path, branch, head, locked, prunable)
        })
        .collect()
}

fn assert_worktrees_match_git(from: &Path) {
    let ours = workspace::worktrees(from).unwrap();
    let theirs = git_worktrees(from);
    assert_eq!(ours.len(), theirs.len(), "{ours:?} vs {theirs:?}");
    // The main working tree comes first; the linked ones are compared by path.
    assert!(ours[0].main && ours.iter().skip(1).all(|w| !w.main));
    assert_eq!(ours[0].path, theirs[0].0);
    let mut ours_sorted: Vec<_> = ours.iter().collect();
    ours_sorted.sort_by_key(|w| w.path.clone());
    let mut theirs_sorted = theirs.clone();
    theirs_sorted.sort_by_key(|t| t.0.clone());
    for (o, t) in ours_sorted.iter().zip(&theirs_sorted) {
        assert_eq!(o.path, t.0);
        assert_eq!(o.branch, t.1, "branch of {}", o.path);
        assert_eq!(o.head, t.2, "head of {}", o.path);
        assert_eq!(o.locked, t.3, "locked {}", o.path);
        assert_eq!(o.missing, t.4, "missing {}", o.path);
    }
}

#[test]
fn c2_worktrees_match_git_worktree_list() {
    let f = fixture();
    let root = f.work.parent().unwrap().to_path_buf();
    assert_worktrees_match_git(&f.work);
    assert_eq!(workspace::worktrees(&f.work).unwrap().len(), 1);

    git(&f.work, &["stash", "-u", "-q"]);
    let feature = root.join("wt-feature");
    git(
        &f.work,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            feature.to_str().unwrap(),
        ],
    );
    let detached = root.join("wt-detached");
    git(
        &f.work,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            detached.to_str().unwrap(),
        ],
    );
    let locked = root.join("wt-locked");
    git(
        &f.work,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "frozen",
            locked.to_str().unwrap(),
        ],
    );
    git(&f.work, &["worktree", "lock", locked.to_str().unwrap()]);
    let gone = root.join("wt-gone");
    git(
        &f.work,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "gone",
            gone.to_str().unwrap(),
        ],
    );
    std::fs::remove_dir_all(&gone).unwrap();
    // Packed refs: the branch values are then not loose files.
    git(&f.work, &["pack-refs", "--all"]);

    assert_worktrees_match_git(&f.work);
    // The same list from inside a linked worktree.
    assert_worktrees_match_git(&feature);
    let from_linked = workspace::worktrees(&feature).unwrap();
    assert_eq!(from_linked[0].path, f.work.display().to_string());
    let ours = workspace::worktrees(&f.work).unwrap();
    assert!(ours.iter().any(|w| w.locked));
    assert!(ours.iter().any(|w| w.missing));
    assert!(ours.iter().any(|w| w.branch.is_none() && !w.main));
}

#[test]
fn settings_default_roundtrip_and_never_overwrite_a_damaged_file() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        SyncSettings::load(dir.path()).unwrap(),
        SyncSettings::default()
    );
    let stored = SyncSettings {
        background_fetch: false,
        interval_secs: 10,
    }
    .save(dir.path())
    .unwrap();
    assert_eq!(stored.interval_secs, 60, "raised to the minimum");
    assert!(!stored.background_fetch);
    assert_eq!(SyncSettings::load(dir.path()).unwrap(), stored);
    assert!(!dir.path().join("settings.json.tmp").exists());

    // Keys of other parts of the app survive a save.
    let file = dir.path().join("settings.json");
    std::fs::write(
        &file,
        r#"{ "version": 1, "sync": { "background_fetch": true, "interval_secs": 120 }, "theme": "dark" }"#,
    )
    .unwrap();
    SyncSettings::default().save(dir.path()).unwrap();
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("\"theme\"")
    );

    for damaged in ["{ not json", r#"{ "version": 2, "sync": {} }"#] {
        std::fs::write(&file, damaged).unwrap();
        assert!(SyncSettings::load(dir.path()).is_err());
        assert!(SyncSettings::default().save(dir.path()).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), damaged);
    }
}

#[test]
fn terminal_settings_live_in_settings_json_beside_the_other_pages() {
    let dir = tempfile::tempdir().unwrap();
    // Nothing stored yet: `None`, so the app can bring over what an older version kept in the window.
    assert_eq!(TerminalSettings::load(dir.path()).unwrap(), None);

    let stored = TerminalSettings {
        enabled: true,
        shell: "/bin/zsh".into(),
        font_size: 99,
    }
    .save(dir.path())
    .unwrap();
    assert_eq!(stored.font_size, 28, "clamped to the largest size");
    assert_eq!(TerminalSettings::load(dir.path()).unwrap(), Some(stored));
    let small = TerminalSettings {
        enabled: false,
        shell: String::new(),
        font_size: 1,
    }
    .save(dir.path())
    .unwrap();
    assert_eq!(small.font_size, 9);

    // The sync page and unknown keys survive, and the terminal survives a save of the sync page.
    let file = dir.path().join("settings.json");
    SyncSettings {
        background_fetch: false,
        interval_secs: 600,
    }
    .save(dir.path())
    .unwrap();
    assert_eq!(TerminalSettings::load(dir.path()).unwrap(), Some(small));
    let text = std::fs::read_to_string(&file)
        .unwrap()
        .replace("\"version\": 1", "\"version\": 1, \"theme\": \"dark\"");
    std::fs::write(&file, text).unwrap();
    TerminalSettings::default().save(dir.path()).unwrap();
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(after.contains("\"theme\""));
    assert!(after.contains("\"interval_secs\": 600"));

    // A damaged or newer file is an error and is never overwritten.
    for damaged in ["{ not json", r#"{ "version": 2, "terminal": {} }"#] {
        std::fs::write(&file, damaged).unwrap();
        assert!(TerminalSettings::load(dir.path()).is_err());
        assert!(TerminalSettings::default().save(dir.path()).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), damaged);
    }
}

fn tab(path: &Path) -> RepoTab {
    RepoTab {
        id: path.display().to_string(),
        name: path.file_name().unwrap().to_string_lossy().into_owned(),
        location: path.display().to_string(),
        linked: false,
    }
}

fn recent_names(config: &Path) -> Vec<String> {
    workspace::recent(config)
        .unwrap()
        .into_iter()
        .map(|t| t.name)
        .collect()
}

#[test]
fn recent_repositories_are_newest_first_without_duplicates_and_without_gone_folders() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let repos: Vec<PathBuf> = ["a", "b", "c"]
        .iter()
        .map(|n| {
            let p = dir.path().join(n);
            std::fs::create_dir(&p).unwrap();
            p
        })
        .collect();
    assert!(workspace::recent(&config).unwrap().is_empty());

    let mut set = RepoSet::default();
    set.open(tab(&repos[0]));
    set.open(tab(&repos[1]));
    workspace::record_recent(&config, &set).unwrap();
    set.close(&repos[1].display().to_string()).unwrap();
    set.close(&repos[0].display().to_string()).unwrap();
    workspace::record_recent(&config, &set).unwrap();
    let mut set = RepoSet::default();
    set.open(tab(&repos[2]));
    set.open(tab(&repos[0]));
    workspace::record_recent(&config, &set).unwrap();

    assert_eq!(recent_names(&config), ["a", "c", "b"]);
    std::fs::remove_dir(&repos[2]).unwrap();
    assert_eq!(recent_names(&config), ["a", "b"]);

    // A damaged file is neither read as empty nor overwritten.
    let file = config.join("recent.json");
    std::fs::write(&file, "nope").unwrap();
    assert!(workspace::recent(&config).is_err());
    assert!(workspace::record_recent(&config, &set).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "nope");
}

fn request(url: &str, name: Option<&str>, branch: Option<&str>) -> CloneRequest {
    CloneRequest {
        url: url.to_owned(),
        parent: None,
        name: name.map(str::to_owned),
        branch: branch.map(str::to_owned),
    }
}

#[test]
fn c5_clone_from_a_repository_on_this_machine_and_init() {
    let f = fixture();
    let server = f.server.display().to_string();
    let parent = tempfile::tempdir().unwrap();
    let parent = canon(parent.path());
    // Clone by the default folder name.
    let cloned =
        workspace::clone_repository(&request(&server, None, None), &parent, &NoCredentials)
            .unwrap();
    assert_eq!(cloned, parent.join("server"));
    assert_eq!(
        git(&cloned, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
        "main"
    );
    assert_eq!(
        git(&cloned, &["rev-parse", "HEAD"]),
        git(&f.server, &["rev-parse", "main"])
    );
    // Its summary is clean and in sync.
    let s = workspace::summary("c", &cloned).unwrap();
    assert_eq!((s.ahead, s.behind, s.changes), (0, 0, 0));

    // Another folder name and a branch.
    git(&f.work, &["push", "-q", "origin", "main:topic"]);
    let named = workspace::clone_repository(
        &request(&server, Some("mine"), Some("topic")),
        &parent,
        &NoCredentials,
    )
    .unwrap();
    assert_eq!(named, parent.join("mine"));
    assert_eq!(
        git(&named, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
        "topic"
    );

    // Refusals leave nothing behind.
    let nothing = parent.join("nothing").display().to_string();
    for req in [
        request(&server, Some("a/b"), None),
        request(&server, Some("mine"), None),
        request(&nothing, None, None),
        request("", None, None),
    ] {
        let before = std::fs::read_dir(&parent).unwrap().count();
        assert!(workspace::clone_repository(&req, &parent, &NoCredentials).is_err());
        assert_eq!(std::fs::read_dir(&parent).unwrap().count(), before);
    }

    // SSH waits for strand A and says so.
    let err = workspace::clone_repository(
        &request("git@example.invalid:acme/x.git", None, None),
        &parent,
        &NoCredentials,
    )
    .unwrap_err();
    assert!(
        matches!(err, AppError::Unsupported { .. } | AppError::Git { .. }),
        "{err:?}"
    );

    // Init in an existing folder, then again.
    let fresh = parent.join("fresh");
    std::fs::create_dir(&fresh).unwrap();
    let made = workspace::init_repository(&fresh).unwrap();
    assert_eq!(made, fresh);
    assert!(git(&made, &["status", "--porcelain"]).is_empty());
    assert!(workspace::init_repository(&fresh).is_err());
}
