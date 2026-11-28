// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, gate point F-7: every action of strand F has an undo, and the undo brings refs and
//! working files back byte-equal (real `git` is the witness): commit, amend, pull with a merge
//! commit, create branch, switch, and push (with a lease, decided 27.11.2026; refused once
//! someone pushed on top, and on a protected branch unless the repository allows it).

mod sync_fixture;

use rpt_app::AppError;
use rpt_app::sync::{self, Writer};
use sync_fixture::*;
use tk_git_types::actions::GitAction;

/// Runs `action`, checks that it changed something, undoes it and compares with before.
fn undone(w: &Writer<'_>, f: &Fixture, action: GitAction) {
    let before = snapshot(&f.work);
    let r = w
        .apply(&f.work, &action)
        .unwrap_or_else(|e| panic!("{action:?}: {e}"));
    assert_ne!(snapshot(&f.work), before, "{action:?} changed nothing");
    let entry = r.undo.unwrap_or_else(|| panic!("{action:?} has no undo"));
    assert_eq!(sync::last_action(&f.work).unwrap().unwrap().id, entry.id);
    w.undo(&f.work, &entry.id).unwrap();
    assert_eq!(snapshot(&f.work), before, "{action:?}");
}

#[test]
fn f7_every_action_of_the_strand_has_an_undo() {
    let f = fixture();
    let w = writer();
    // Commit: the branch goes back, the files keep their content.
    write(&f.work, "README.md", "# App\nchanged\n");
    write(&f.work, "new.txt", "new\n");
    undone(
        &w,
        &f,
        GitAction::Commit {
            message: "Change".into(),
            paths: vec!["/README.md".into(), "/new.txt".into()],
            staged: false,
        },
    );
    // The direct form of the commit is the same action.
    let head = f.head();
    let c = w.commit(&f.work, "Change", &["README.md".into()]).unwrap();
    assert_ne!(c.oid, head);
    let entry = sync::last_action(&f.work).unwrap().unwrap();
    assert_eq!(entry.action, "commit");
    w.undo(&f.work, &entry.id).unwrap();
    assert_eq!(f.head(), head);
    assert_eq!(read(&f.work, "README.md"), "# App\nchanged\n");

    // Amend (of a commit not on the server yet).
    w.commit(&f.work, "Local", &["new.txt".into()]).unwrap();
    undone(
        &w,
        &f,
        GitAction::Amend {
            message: Some("Local, better".into()),
            paths: vec!["/README.md".into()],
            staged: false,
        },
    );
    // Create a branch, and switch.
    undone(
        &w,
        &f,
        GitAction::CreateBranch {
            name: "feature".into(),
            start: "HEAD".into(),
            switch: false,
        },
    );
    w.create_branch(&f.work, "feature", false).unwrap();
    git(&f.work, &["stash", "-q", "-u"]);
    undone(
        &w,
        &f,
        GitAction::Switch {
            target: "feature".into(),
        },
    );
    undone(
        &w,
        &f,
        GitAction::CreateBranch {
            name: "other".into(),
            start: "HEAD".into(),
            switch: true,
        },
    );
    // Pull with a merge commit.
    f.they_push("theirs.txt", "bob\n", "Bob's");
    undone(&w, &f, GitAction::Pull);
}

#[test]
fn a_push_is_undone_with_a_lease_and_refused_on_top_of_newer_work() {
    let f = fixture();
    let w = writer();
    git(&f.work, &["config", "repotailor.undoProtectedPush", "true"]);
    let base = f.remote_ref("main").unwrap();
    write(&f.work, "a.txt", "a\n");
    let ours = w.commit(&f.work, "Ours", &["a.txt".into()]).unwrap();
    let before = snapshot(&f.work);
    let r = w.push(&f.work).unwrap();
    assert_eq!(f.remote_ref("main").as_deref(), Some(ours.oid.as_str()));
    w.undo(&f.work, &r.undo.unwrap().id).unwrap();
    assert_eq!(f.remote_ref("main").as_deref(), Some(base.as_str()));
    assert_eq!(snapshot(&f.work), before);

    // Pushed again, then someone pushes on top: the undo is refused, the remote keeps both.
    let r = w.push(&f.work).unwrap();
    let theirs = f.they_push("b.txt", "bob\n", "Bob on top");
    let e = w.undo(&f.work, &r.undo.unwrap().id).unwrap_err();
    assert!(
        matches!(&e, AppError::Git { message } if message.contains("revert")),
        "{e:?}"
    );
    assert_eq!(f.remote_ref("main").as_deref(), Some(theirs.as_str()));
}

#[test]
fn a_push_to_a_protected_branch_is_not_taken_back_unless_allowed() {
    let f = fixture();
    let w = writer();
    write(&f.work, "a.txt", "a\n");
    let ours = w.commit(&f.work, "Ours", &["a.txt".into()]).unwrap();
    let id = w.push(&f.work).unwrap().undo.unwrap().id;
    let e = w.undo(&f.work, &id).unwrap_err();
    assert!(e.to_string().contains("protected"), "{e}");
    assert_eq!(f.remote_ref("main").as_deref(), Some(ours.oid.as_str()));
    // A branch that is not protected: no setting needed.
    w.create_branch(&f.work, "topic", true).unwrap();
    write(&f.work, "t.txt", "t\n");
    w.commit(&f.work, "Topic", &["t.txt".into()]).unwrap();
    let id = w.push(&f.work).unwrap().undo.unwrap().id;
    w.undo(&f.work, &id).unwrap();
    assert_eq!(f.remote_ref("topic"), None);
}
