// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Acceptance tests of wave 2 that live in `gt-app` (docs/wellen/welle-2.md), written before the
//! code (work rule 3). Each is ignored and named after its gate point; the strand that builds the
//! feature moves the body into the test binary the gate document names (`timemachine`, `crash`,
//! `undo_all`, `dryrun`, `radar`, `parking`, `rescue`) and deletes the line here in the same
//! commit. The kit's points (B-2 and the kit parts of A, C, D) are tested in the kit.

macro_rules! gate {
    ($($name:ident: $strand:literal, $what:literal;)*) => {$(
        #[test]
        #[ignore = concat!("wave 2, strand ", $strand)]
        fn $name() {
            todo!($what);
        }
    )*};
}

gate! {
    a1_every_operation_is_one_commit_on_the_oplog: "A", "oplog chain, operation.json, refs as git for-each-ref";
    a2_snapshot_keeps_every_changed_and_untracked_file_byte_for_byte: "A", "files/, index/, skipped, no snapshot without change";
    a3_snapshot_changes_nothing_but_refs_gittailor: "A", ".git/index, working files, git status unchanged";
    a4_restore_any_point_gives_that_state: "A", "refs, HEAD, index, files equal the point; restore is undoable";
    a5_a_killed_process_leaves_a_recoverable_state: "A", "crash points and SIGKILL during a large switch; recovery back/keep; git fsck clean";
    a6_retention_removes_old_points_and_keeps_the_rest_restorable: "A", "keep_days, git gc --prune=now, every kept point restorable";
    a7_settings_live_in_git_gittailor_config: "A", "git config -f .git/gittailor/config; off stops the timer only";
    a9_linked_worktrees_have_their_own_snapshots: "A", "main and wt-<name> never mix";
}

// ---- W2-3 (strand B): GitTailor's own data ---------------------------------------------------

mod undo_support;

use std::collections::BTreeSet;
use std::path::Path;

use undo_support::{git, git_out, log, write};

/// Every file in `.git` (paths relative to it), without the object store.
fn git_files(dir: &Path) -> BTreeSet<String> {
    let root = dir.join(".git");
    let mut out = BTreeSet::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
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

/// What Git itself writes while a user works (refs, logs, the index, merge files …): anything new
/// in `.git` outside these and outside GitTailor's own places is a stray file.
fn gits_own(path: &str) -> bool {
    const FILES: [&str; 12] = [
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
        "index.lock",
    ];
    FILES.contains(&path)
        || path.starts_with("refs/heads/")
        || path.starts_with("refs/tags/")
        || path.starts_with("refs/remotes/")
        || path == "refs/stash"
        || (path.starts_with("logs/") && !path.starts_with("logs/refs/gittailor/"))
}

#[test]
fn w2_3_own_data_stays_under_refs_gittailor_and_git_gittailor() {
    use gt_app::sync::Writer;
    use tk_git_types::actions::GitAction;
    use tk_git_types::index::GitStagedCommit;

    let log = log();
    let tmp = tempfile::tempdir().unwrap();
    let base = tk_git::canonical(tmp.path()).unwrap();
    let remote = base.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    let seed = base.join("seed");
    std::fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    write(&seed, "a.txt", "one\ntwo\nthree\n");
    git(&seed, &["add", "-A"]);
    git(&seed, &["commit", "-q", "-m", "init"]);
    git(&seed, &["push", "-q", remote.to_str().unwrap(), "main"]);
    git(&base, &["clone", "-q", remote.to_str().unwrap(), "work"]);
    let work = base.join("work");
    git(&work, &["config", "user.name", "Ada"]);
    git(&work, &["config", "user.email", "ada@example.org"]);
    git(&work, &["config", "gittailor.undoProtectedPush", "true"]);
    let files_before = git_files(&work);

    // A day's work through GitTailor: commit, stage, commit from the index, branch, push,
    // publish, undo and redo; every one an operation with a snapshot.
    let w = Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &tk_git::NoCredentials,
        identity: None,
        unsaved: false,
    };
    write(&work, "a.txt", "one\n2\nthree\n");
    w.commit(&work, "Change", &["a.txt".into()]).unwrap();
    write(&work, "b.txt", "new\n");
    gt_app::staging::stage(&work, &["b.txt".into()]).unwrap();
    w.commit_staged(
        &work,
        &GitStagedCommit {
            message: "Add b".into(),
        },
    )
    .unwrap();
    w.push(&work).unwrap();
    w.create_branch(&work, "topic", true).unwrap();
    w.apply(
        &work,
        &GitAction::Publish {
            branch: "topic".into(),
            remote: "origin".into(),
        },
    )
    .unwrap();
    let op = gt_app::undo::state(&work).unwrap().undo.unwrap();
    let u = w.undo_operation(&work, &op.id).unwrap().operation;
    w.redo_operation(&work, &u.id).unwrap();
    assert!(log.count(&work) >= 8);

    // Own refs only under refs/gittailor/.
    for line in git(&work, &["for-each-ref", "--format=%(refname)"]).lines() {
        assert!(
            [
                "refs/heads/",
                "refs/tags/",
                "refs/remotes/",
                "refs/gittailor/"
            ]
            .iter()
            .any(|p| line.starts_with(p))
                || line == "refs/stash",
            "a ref outside the namespaces: {line}"
        );
    }
    assert!(
        git(&work, &["for-each-ref", "refs/gittailor/"])
            .lines()
            .count()
            > 0,
        "GitTailor kept its snapshots and backups"
    );
    // Own files only under .git/gittailor/ (and the refs above).
    for f in git_files(&work).difference(&files_before) {
        assert!(
            f.starts_with("gittailor/") || f.starts_with("refs/gittailor/") || gits_own(f),
            "a file outside GitTailor's places: .git/{f}"
        );
    }
    // `git fsck` is clean.
    let fsck = git_out(&work, &["fsck", "--strict", "--no-progress"]);
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&fsck.stdout),
        String::from_utf8_lossy(&fsck.stderr)
    );
    assert!(fsck.status.success(), "git fsck: {said}");
    for bad in ["error", "missing", "broken", "bad"] {
        assert!(!said.contains(bad), "git fsck: {said}");
    }
    // Neither the remote nor a clone of the repository carries any of it.
    assert_eq!(git(&remote, &["for-each-ref", "refs/gittailor/"]), "");
    git(&base, &["clone", "-q", work.to_str().unwrap(), "copy"]);
    let copy = base.join("copy");
    assert!(!copy.join(".git/gittailor").exists());
    assert_eq!(
        git(&copy, &["for-each-ref", "--format=%(refname)"])
            .lines()
            .filter(|l| l.contains("gittailor"))
            .count(),
        0
    );
}
