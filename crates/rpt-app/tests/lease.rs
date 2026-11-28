// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand B (docs/wellen/welle-3.md): force push with lease as an operation with a
//! backup and an undo with a lease (B-3), protected branches from `.git/repotailor/config` (B-4)
//! and no push without a lease on any path (B-5), against a bare remote on this machine. Real
//! `git` builds the fixtures and is the witness; the code under test never runs it.

mod sync_fixture;
mod undo_support;

use std::path::Path;

use rpt_app::lease::{self, ForcePushRequest, ProtectedBranches, ProtectedSource};
use rpt_app::sync::Writer;
use sync_fixture::*;
use tk_git_types::actions::{GitAction, GitBlockReason};

/// `name` committed, pushed with an upstream, then rewritten locally (`git commit --amend`):
/// (the pushed tip, the rewritten tip).
fn published_and_rewritten(f: &Fixture, name: &str) -> (String, String) {
    git(&f.work, &["checkout", "-q", "-B", name]);
    let file = format!("{}.txt", name.replace('/', "-"));
    write(&f.work, &file, "one\n");
    git(&f.work, &["add", "-A"]);
    git(&f.work, &["commit", "-q", "-m", &format!("{name}: one")]);
    git(&f.work, &["push", "-q", "-u", "origin", name]);
    let pushed = git(&f.work, &["rev-parse", "HEAD"]);
    write(&f.work, &file, "one, better\n");
    git(&f.work, &["add", "-A"]);
    git(
        &f.work,
        &[
            "commit",
            "-q",
            "--amend",
            "-m",
            &format!("{name}: one, better"),
        ],
    );
    (pushed, git(&f.work, &["rev-parse", "HEAD"]))
}

/// Someone else pushes a commit on top of the remote's `branch`.
fn they_push_on(f: &Fixture, branch: &str) -> String {
    git(&f.other, &["fetch", "-q", "origin"]);
    git(
        &f.other,
        &["checkout", "-q", "-B", branch, &format!("origin/{branch}")],
    );
    write(&f.other, "theirs.txt", &format!("theirs on {branch}\n"));
    git(&f.other, &["add", "-A"]);
    git(&f.other, &["commit", "-q", "-m", "theirs"]);
    git(&f.other, &["push", "-q", "origin", branch]);
    let id = git(&f.other, &["rev-parse", "HEAD"]);
    git(&f.other, &["checkout", "-q", "main"]);
    id
}

fn planned(w: &Writer<'_>, work: &Path, branch: Option<&str>) -> lease::ForcePushPlan {
    lease::plan(
        w,
        work,
        &ForcePushRequest {
            branch: branch.map(str::to_owned),
            expect: String::new(),
        },
    )
    .unwrap()
}

fn request(plan: &lease::ForcePushPlan, branch: Option<&str>) -> ForcePushRequest {
    ForcePushRequest {
        branch: branch.map(str::to_owned),
        expect: plan.expect.clone(),
    }
}

fn backups(dir: &Path) -> Vec<(String, String)> {
    git(
        dir,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/repotailor/backup/",
        ],
    )
    .lines()
    .filter_map(|l| l.split_once(' '))
    .map(|(a, b)| (a.to_owned(), b.to_owned()))
    .collect()
}

fn own_config(f: &Fixture, args: &[&str]) -> String {
    let mut all = vec!["config", "-f", ".git/repotailor/config"];
    all.extend_from_slice(args);
    git(&f.work, &all)
}

#[test]
fn b3_force_push_keeps_a_backup_and_undo_resets_with_lease() {
    let log = undo_support::log();
    let f = fixture();
    let w = writer();
    let (pushed, rewritten) = published_and_rewritten(&f, "feature");

    // The plan: what the remote loses, the lease, the backup.
    let plan = planned(&w, &f.work, None);
    assert!(plan.plan.blocked.is_none(), "{:?}", plan.plan.blocked);
    assert_eq!(plan.branch, "feature");
    assert_eq!(plan.remote, "origin");
    assert_eq!(plan.remote_ref, "refs/heads/feature");
    assert_eq!(plan.expect, pushed);
    assert_eq!(plan.local, rewritten);
    assert!(plan.integrated);
    assert_eq!(
        plan.overwritten
            .iter()
            .map(|c| c.oid.as_str())
            .collect::<Vec<_>>(),
        [pushed.as_str()]
    );
    assert!(plan.plan.backup && plan.plan.undoable && plan.plan.network);

    let before = snapshot(&f.work);
    let done = lease::push(&w, &f.work, &request(&plan, None)).unwrap();
    assert_eq!(done.operation.action, lease::ACTION);
    assert!(done.operation.snapshot.is_some(), "a snapshot before it");
    assert_eq!(log.all(&f.work).last().unwrap().id, done.operation.id);
    assert_eq!(f.remote_ref("refs/heads/feature"), Some(rewritten.clone()));
    let kept: Vec<_> = backups(&f.work)
        .into_iter()
        .filter(|(n, _)| n.ends_with("/remote-origin-feature"))
        .collect();
    assert_eq!(kept.len(), 1, "one backup of the overwritten remote tip");
    assert_eq!(kept[0].1, pushed);

    // Undo puts the remote back with a lease; the working copy looks as before.
    w.undo_operation(&f.work, &done.operation.id).unwrap();
    assert_eq!(f.remote_ref("refs/heads/feature"), Some(pushed.clone()));
    assert_eq!(snapshot(&f.work), before);

    // Again, and then someone pushes on top: the undo is refused, their work stays.
    let plan = planned(&w, &f.work, None);
    let done = lease::push(&w, &f.work, &request(&plan, None)).unwrap();
    let theirs = they_push_on(&f, "feature");
    let err = w.undo_operation(&f.work, &done.operation.id).unwrap_err();
    assert!(err.to_string().contains("revert"), "{err}");
    assert_eq!(f.remote_ref("refs/heads/feature"), Some(theirs));
}

#[test]
fn b3_undo_on_a_protected_branch_needs_the_repository_to_allow_it() {
    undo_support::log();
    let f = fixture();
    let w = writer();
    published_and_rewritten(&f, "topic");
    let plan = planned(&w, &f.work, None);
    let done = lease::push(&w, &f.work, &request(&plan, None)).unwrap();
    // The branch became protected after the push.
    lease::set_protected(
        &f.work,
        &ProtectedBranches {
            patterns: vec!["topic".into()],
            source: ProtectedSource::Repository,
        },
    )
    .unwrap();
    let err = w.undo_operation(&f.work, &done.operation.id).unwrap_err();
    assert!(err.to_string().contains("protected"), "{err}");
    assert_eq!(f.remote_ref("refs/heads/topic"), Some(plan.local.clone()));
    git(&f.work, &["config", "repotailor.undoProtectedPush", "true"]);
    w.undo_operation(&f.work, &done.operation.id).unwrap();
    assert_eq!(f.remote_ref("refs/heads/topic"), Some(plan.expect));
}

#[test]
fn b4_protected_branches_from_git_repotailor_config() {
    undo_support::log();
    let f = fixture();
    let w = writer();
    // Default: main, master, release/*.
    assert_eq!(
        lease::protected(&f.work).unwrap(),
        ProtectedBranches::default_set()
    );
    let (main_pushed, _) = published_and_rewritten(&f, "main");
    let plan = planned(&w, &f.work, Some("main"));
    assert_eq!(plan.expect, main_pushed);
    let b = plan.plan.blocked.clone().expect("main is protected");
    assert_eq!(b.reason, GitBlockReason::Protected);
    let err = lease::push(&w, &f.work, &request(&plan, Some("main"))).unwrap_err();
    assert!(err.to_string().contains("protected"), "{err}");
    assert_eq!(f.remote_ref("refs/heads/main"), Some(main_pushed.clone()));
    published_and_rewritten(&f, "release/1.0");
    let p = planned(&w, &f.work, Some("release/1.0"));
    assert_eq!(p.plan.blocked.unwrap().reason, GitBlockReason::Protected);
    // A rebase of a protected branch's published commits is blocked the same way.
    git(
        &f.work,
        &["checkout", "-q", "-B", "release/2.0", "origin/main"],
    );
    write(&f.work, "r2.txt", "two\n");
    git(&f.work, &["add", "-A"]);
    git(&f.work, &["commit", "-q", "-m", "release 2.0"]);
    git(&f.work, &["push", "-q", "-u", "origin", "release/2.0"]);
    let rebase = GitAction::Rebase {
        branch: Some("release/2.0".into()),
        onto: "main".into(),
        upstream: None,
        steps: Vec::new(),
        autosquash: false,
        allow_published: true,
    };
    let blocked = w
        .plan(&f.work, &rebase)
        .unwrap()
        .blocked
        .expect("protected");
    assert_eq!(
        blocked.reason,
        GitBlockReason::Protected,
        "{}",
        blocked.message
    );

    // Own patterns replace the default; Git reads them.
    std::fs::create_dir_all(f.work.join(".git/repotailor")).unwrap();
    git(
        &f.work,
        &[
            "config",
            "-f",
            ".git/repotailor/config",
            "timeMachine.keepDays",
            "7",
        ],
    );
    let own = lease::set_protected(
        &f.work,
        &ProtectedBranches {
            patterns: vec!["prod-*".into(), "release/*".into()],
            source: ProtectedSource::Repository,
        },
    )
    .unwrap();
    assert_eq!(own.source, ProtectedSource::Repository);
    assert_eq!(
        own_config(&f, &["--get-all", "protected.branch"]),
        "prod-*\nrelease/*"
    );
    assert_eq!(
        own_config(&f, &["--get", "timeMachine.keepDays"]),
        "7",
        "other sections stay"
    );
    assert!(planned(&w, &f.work, Some("main")).plan.blocked.is_none());
    assert_eq!(
        planned(&w, &f.work, Some("release/1.0"))
            .plan
            .blocked
            .unwrap()
            .reason,
        GitBlockReason::Protected
    );
    // The kit sees the same patterns through `git::open` (rebase, undo of a push).
    let repo = rpt_app::git::open(&f.work).unwrap();
    assert_eq!(repo.protected_pattern("prod-eu").as_deref(), Some("prod-*"));
    assert!(!rpt_app::sync::is_protected(&repo, "main"));

    // `none`: nothing is protected.
    let none = lease::set_protected(
        &f.work,
        &ProtectedBranches {
            patterns: Vec::new(),
            source: ProtectedSource::Repository,
        },
    )
    .unwrap();
    assert!(none.patterns.is_empty());
    assert_eq!(own_config(&f, &["--get", "protected.none"]), "true");
    assert!(
        planned(&w, &f.work, Some("release/1.0"))
            .plan
            .blocked
            .is_none()
    );

    // Default again: the section goes, the default is back.
    let back = lease::set_protected(&f.work, &ProtectedBranches::default_set()).unwrap();
    assert_eq!(back, ProtectedBranches::default_set());
    assert!(
        !std::fs::read_to_string(f.work.join(".git/repotailor/config"))
            .unwrap()
            .contains("[protected]")
    );
    assert!(rpt_app::sync::is_protected(
        &rpt_app::git::open(&f.work).unwrap(),
        "main"
    ));

    // Invalid patterns and a damaged file are refused; a damaged file protects the default.
    assert!(
        lease::set_protected(
            &f.work,
            &ProtectedBranches {
                patterns: vec!["has space".into()],
                source: ProtectedSource::Repository,
            },
        )
        .is_err()
    );
    std::fs::write(f.work.join(".git/repotailor/config"), "[protected\n").unwrap();
    assert!(lease::set_protected(&f.work, &ProtectedBranches::default_set()).is_err());
    assert_eq!(
        std::fs::read_to_string(f.work.join(".git/repotailor/config")).unwrap(),
        "[protected\n",
        "never overwritten"
    );
    assert!(rpt_app::sync::is_protected(
        &rpt_app::git::open(&f.work).unwrap(),
        "main"
    ));
    std::fs::remove_file(f.work.join(".git/repotailor/config")).unwrap();

    // Without the product's opt-in the kit plans the force push blocked: the plain write
    // path (`Writer::apply`) cannot force push.
    published_and_rewritten(&f, "feature");
    let p = planned(&w, &f.work, None);
    let action = GitAction::ForcePush {
        branch: None,
        expect: p.expect.clone(),
    };
    let blocked = w.plan(&f.work, &action).unwrap().blocked.unwrap();
    assert_eq!(blocked.reason, GitBlockReason::Unsupported);
    assert!(w.apply(&f.work, &action).is_err());
    assert_eq!(f.remote_ref("refs/heads/feature"), Some(p.expect));
}

#[test]
fn b5_no_code_path_pushes_without_a_lease() {
    // Every way RepoTailor updates a branch or tag on a remote, each with someone else's push in
    // between that this working copy has not fetched: none of them overwrites their commit.
    undo_support::log();
    let f = fixture();
    let w = writer();

    // 1. Push (fast-forward only): refused.
    write(&f.work, "ours.txt", "ours\n");
    w.commit(&f.work, "Ours", &["ours.txt".into()]).unwrap();
    let theirs = f.they_push("README.md", "# theirs\n", "Theirs");
    assert!(w.push(&f.work).is_err());
    assert_eq!(f.remote_ref("refs/heads/main"), Some(theirs));
    git(&f.work, &["reset", "-q", "--hard", "origin/main"]);

    // 2. Publish of a branch someone published meanwhile: refused.
    git(&f.work, &["checkout", "-q", "-b", "same"]);
    write(&f.work, "same.txt", "ours\n");
    w.commit(&f.work, "Ours on same", &["same.txt".into()])
        .unwrap();
    git(&f.other, &["checkout", "-q", "-b", "same"]);
    write(&f.other, "same.txt", "theirs\n");
    git(&f.other, &["add", "-A"]);
    git(&f.other, &["commit", "-q", "-m", "theirs on same"]);
    git(&f.other, &["push", "-q", "origin", "same"]);
    let theirs_same = git(&f.other, &["rev-parse", "HEAD"]);
    assert!(
        w.apply(
            &f.work,
            &GitAction::Publish {
                branch: "same".into(),
                remote: "origin".into(),
            },
        )
        .is_err()
    );
    assert_eq!(f.remote_ref("refs/heads/same"), Some(theirs_same));
    git(&f.other, &["checkout", "-q", "main"]);

    // 3. Force push with a lease that is no longer true: refused, nothing sent.
    let (_, _) = published_and_rewritten(&f, "feature");
    let plan = planned(&w, &f.work, None);
    let theirs = they_push_on(&f, "feature");
    let err = lease::push(&w, &f.work, &request(&plan, None)).unwrap_err();
    assert!(err.to_string().contains("someone pushed"), "{err}");
    assert_eq!(f.remote_ref("refs/heads/feature"), Some(theirs.clone()));
    assert!(
        !backups(&f.work)
            .iter()
            .any(|(n, _)| n.contains("remote-origin-feature")),
        "no backup of a push that did not happen"
    );
    // A force push without the lease the plan showed is refused before anything is sent.
    let err = lease::push(
        &w,
        &f.work,
        &ForcePushRequest {
            branch: None,
            expect: String::new(),
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("Plan the force push"), "{err}");
    assert_eq!(f.remote_ref("refs/heads/feature"), Some(theirs));

    // 4. Undo of a push after someone pushed on top: refused.
    git(
        &f.work,
        &["checkout", "-q", "--no-track", "-b", "plain", "origin/main"],
    );
    write(&f.work, "base.txt", "base\n");
    w.commit(&f.work, "Base", &["base.txt".into()]).unwrap();
    w.push(&f.work).unwrap();
    write(&f.work, "pushed.txt", "pushed\n");
    w.commit(&f.work, "Pushed", &["pushed.txt".into()]).unwrap();
    w.push(&f.work).unwrap();
    let op = undo_support::log().all(&f.work).last().unwrap().clone();
    assert_eq!(op.action, "push");
    let theirs = they_push_on(&f, "plain");
    assert!(w.undo_operation(&f.work, &op.id).is_err());
    assert_eq!(f.remote_ref("refs/heads/plain"), Some(theirs));

    // 5. Undo of a publish after someone pushed on top: refused (it would delete the branch).
    git(&f.work, &["checkout", "-q", "-b", "fresh"]);
    w.push(&f.work).unwrap();
    let op = undo_support::log().all(&f.work).last().unwrap().clone();
    assert_eq!(op.action, "publish");
    let theirs = they_push_on(&f, "fresh");
    assert!(w.undo_operation(&f.work, &op.id).is_err());
    assert_eq!(f.remote_ref("refs/heads/fresh"), Some(theirs));

    // 6. Redo of an undone force push after someone pushed on top of the restored tip.
    let (pushed, _) = published_and_rewritten(&f, "again");
    let plan = planned(&w, &f.work, None);
    let done = lease::push(&w, &f.work, &request(&plan, None)).unwrap();
    let undo = w.undo_operation(&f.work, &done.operation.id).unwrap();
    assert_eq!(f.remote_ref("refs/heads/again"), Some(pushed));
    let theirs = they_push_on(&f, "again");
    assert!(w.redo_operation(&f.work, &undo.operation.id).is_err());
    assert_eq!(f.remote_ref("refs/heads/again"), Some(theirs));

    // 7. A tag someone pushed with another value is not replaced.
    git(&f.other, &["tag", "v9", "HEAD"]);
    git(&f.other, &["push", "-q", "origin", "v9"]);
    let their_tag = f.remote_ref("refs/tags/v9");
    git(&f.work, &["tag", "v9", "HEAD"]);
    assert_ne!(Some(git(&f.work, &["rev-parse", "v9"])), their_tag);
    assert!(
        w.apply(
            &f.work,
            &GitAction::PushTag {
                name: "v9".into(),
                remote: "origin".into(),
            },
        )
        .is_err()
    );
    assert_eq!(f.remote_ref("refs/tags/v9"), their_tag);
}

#[test]
fn push_many_is_one_operation_with_one_undo() {
    // Strand C's "push the stack": several branches, one operation, one undo.
    let log = undo_support::log();
    let f = fixture();
    let w = writer();
    let (a_pushed, a_new) = published_and_rewritten(&f, "stack/a");
    let (b_pushed, b_new) = published_and_rewritten(&f, "stack/b");
    let req = |b: &str| request(&planned(&w, &f.work, Some(b)), Some(b));
    let before = snapshot(&f.work);
    let ops = log.count(&f.work);
    let done = lease::push_many(&w, &f.work, &[req("stack/a"), req("stack/b")]).unwrap();
    assert_eq!(log.count(&f.work), ops + 1, "one operation");
    assert_eq!(done.operation.kit_undo.len(), 2, "one kit step per branch");
    assert_eq!(f.remote_ref("refs/heads/stack/a"), Some(a_new));
    assert_eq!(f.remote_ref("refs/heads/stack/b"), Some(b_new));
    w.undo_operation(&f.work, &done.operation.id).unwrap();
    assert_eq!(f.remote_ref("refs/heads/stack/a"), Some(a_pushed.clone()));
    assert_eq!(f.remote_ref("refs/heads/stack/b"), Some(b_pushed));
    assert_eq!(snapshot(&f.work), before);

    // A blocked plan sends nothing at all.
    let theirs = they_push_on(&f, "stack/b");
    git(&f.work, &["fetch", "-q", "origin"]);
    let err = lease::push_many(&w, &f.work, &[req("stack/a"), req("stack/b")]).unwrap_err();
    assert!(err.to_string().contains("Someone pushed"), "{err}");
    assert_eq!(f.remote_ref("refs/heads/stack/a"), Some(a_pushed));
    assert_eq!(f.remote_ref("refs/heads/stack/b"), Some(theirs));
}
