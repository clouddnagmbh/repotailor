// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Acceptance tests of wave 2 that live in `rpt-app` (docs/wellen/welle-2.md), written before the
//! code (work rule 3). The strands moved each gate point into the test binary the gate document
//! names (`timemachine`, `crash`, `undo_all`, `dryrun`, `radar`, `parking`, `rescue`); what is
//! left here are the points of the whole wave. The kit's points (B-2 and the kit parts of A, C,
//! D) are tested in the kit.

// ---- W2-3 (strand B): RepoTailor's own data ---------------------------------------------------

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
/// in `.git` outside these and outside RepoTailor's own places is a stray file.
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
        || (path.starts_with("logs/") && !path.starts_with("logs/refs/repotailor/"))
}

#[test]
fn w2_3_own_data_stays_under_refs_repotailor_and_git_repotailor() {
    use rpt_app::sync::Writer;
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
    git(&work, &["config", "repotailor.undoProtectedPush", "true"]);
    let files_before = git_files(&work);

    // A day's work through RepoTailor: commit, stage, commit from the index, branch, push,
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
    rpt_app::staging::stage(&work, &["b.txt".into()]).unwrap();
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
    let op = rpt_app::undo::state(&work).unwrap().undo.unwrap();
    let u = w.undo_operation(&work, &op.id).unwrap().operation;
    w.redo_operation(&work, &u.id).unwrap();
    assert!(log.count(&work) >= 8);

    // Own refs only under refs/repotailor/.
    for line in git(&work, &["for-each-ref", "--format=%(refname)"]).lines() {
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
            "a ref outside the namespaces: {line}"
        );
    }
    assert!(
        git(&work, &["for-each-ref", "refs/repotailor/"])
            .lines()
            .count()
            > 0,
        "RepoTailor kept its snapshots and backups"
    );
    // Own files only under .git/repotailor/ (and the refs above).
    for f in git_files(&work).difference(&files_before) {
        assert!(
            f.starts_with("repotailor/") || f.starts_with("refs/repotailor/") || gits_own(f),
            "a file outside RepoTailor's places: .git/{f}"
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
    // Dangling objects are normal (a hex id may even contain "bad"): look at the words.
    let problems: String = said
        .lines()
        .filter(|l| !l.starts_with("dangling ") && !l.starts_with("notice:"))
        .collect::<Vec<_>>()
        .join("\n");
    for bad in ["error", "missing", "broken", "bad "] {
        assert!(!problems.contains(bad), "git fsck: {said}");
    }
    // Neither the remote nor a clone of the repository carries any of it.
    assert_eq!(git(&remote, &["for-each-ref", "refs/repotailor/"]), "");
    git(&base, &["clone", "-q", work.to_str().unwrap(), "copy"]);
    let copy = base.join("copy");
    assert!(!copy.join(".git/repotailor").exists());
    assert_eq!(
        git(&copy, &["for-each-ref", "--format=%(refname)"])
            .lines()
            .filter(|l| l.contains("repotailor"))
            .count(),
        0
    );
}
