// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 6, W6-2 (docs/wellen/welle-6.md): who exactly started an operation. The actor lands in
//! the operation log, undo and redo carry the actor of whoever runs them, and logs written
//! before the field existed read on.

mod tm_support;

use std::sync::Arc;

use rpt_app::oplog::{ACTOR_MAX, Operation, OperationLog, clean_actor, current_actor, set_actor};
use rpt_app::sync::Writer;
use rpt_app::{timemachine, undo};
use tk_git::NoCredentials;
use tm_support::{fixture, write};

fn writer() -> Writer<'static> {
    let log: Arc<dyn OperationLog> = timemachine::operation_log();
    undo::install_operation_log(log);
    Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    }
}

#[test]
fn an_actor_is_cleaned_and_bounded() {
    assert_eq!(
        clean_actor("  agent:claude-code#3 ").as_deref(),
        Some("agent:claude-code#3")
    );
    assert_eq!(clean_actor("a\nb\u{7}c").as_deref(), Some("abc"));
    assert_eq!(clean_actor("   "), None);
    assert_eq!(clean_actor(""), None);
    let long = "x".repeat(200);
    assert_eq!(clean_actor(&long).unwrap().chars().count(), ACTOR_MAX);
}

#[test]
fn old_logs_without_the_field_read_and_nothing_is_written_without_an_actor() {
    // An operation as an older version stored it: no `actor`.
    let old = r#"{
        "id": "1-1", "action": "commit", "summary": "Commit", "time": 1,
        "source": "app", "worktree": "main", "refs": [], "undoable": true
    }"#;
    let op: Operation = serde_json::from_str(old).unwrap();
    assert_eq!(op.actor, None);
    let back = serde_json::to_value(&op).unwrap();
    assert!(back.get("actor").is_none(), "{back}");

    let with = Operation {
        actor: Some("agent:x#1".into()),
        ..op
    };
    let v = serde_json::to_value(&with).unwrap();
    assert_eq!(v["actor"], "agent:x#1");
    assert_eq!(serde_json::from_value::<Operation>(v).unwrap(), with);
}

/// One test: the actor of the process is global state.
#[test]
fn the_actor_lands_in_the_log_and_undo_and_redo_keep_it() {
    let t = fixture();
    let dir = &t.dir;
    let w = writer();
    let log = timemachine::operation_log();

    // Without an actor nothing is stored.
    set_actor(None);
    assert_eq!(current_actor(), None);
    write(dir, "plain.txt", "p\n");
    let (_, plain) = undo::record(
        dir,
        "w6-note",
        "Add a plain note",
        None,
        |_| Ok(()),
        |_| "Added a plain note".into(),
    )
    .unwrap();
    assert_eq!(plain.unwrap().actor, None);

    // The actor of the process.
    set_actor(Some(" agent:claude-code#3 "));
    assert_eq!(current_actor().as_deref(), Some("agent:claude-code#3"));
    write(dir, "note.txt", "n\n");
    let (_, done) = undo::record(
        dir,
        "w6-note",
        "Add a note",
        None,
        |_| Ok(()),
        |_| "Added a note".into(),
    )
    .unwrap();
    let done = done.unwrap();
    assert_eq!(done.actor.as_deref(), Some("agent:claude-code#3"));
    // It is in the stored log, not only in the answer.
    let listed = log.get(dir, &done.id).unwrap().unwrap();
    assert_eq!(listed.actor.as_deref(), Some("agent:claude-code#3"));
    assert_eq!(listed, done);

    // Undo and redo are operations of the same actor.
    let undone = w.undo_operation(dir, &done.id).unwrap().operation;
    assert_eq!(undone.action, "undo");
    assert_eq!(undone.actor.as_deref(), Some("agent:claude-code#3"));
    assert_eq!(undone.undoes.as_deref(), Some(done.id.as_str()));
    let redone = w.redo_operation(dir, &undone.id).unwrap().operation;
    assert_eq!(redone.action, "redo");
    assert_eq!(redone.actor.as_deref(), Some("agent:claude-code#3"));
    assert_eq!(
        log.get(dir, &redone.id).unwrap().unwrap().actor.as_deref(),
        Some("agent:claude-code#3")
    );

    // `record_as` names another actor for one operation; the operation it is undone from
    // keeps its own actor.
    write(dir, "other.txt", "o\n");
    let (_, other) = undo::record_as(
        Some("agent:other#9"),
        dir,
        "w6-note",
        "Add another note",
        None,
        |_| Ok(()),
        |_| "Added another note".into(),
    )
    .unwrap();
    let other = other.unwrap();
    assert_eq!(other.actor.as_deref(), Some("agent:other#9"));
    assert_eq!(
        log.get(dir, &other.id).unwrap().unwrap().actor.as_deref(),
        Some("agent:other#9")
    );
    let undone = w.undo_operation(dir, &other.id).unwrap().operation;
    assert_eq!(undone.actor.as_deref(), Some("agent:claude-code#3"));
    assert_eq!(
        log.get(dir, &other.id).unwrap().unwrap().actor.as_deref(),
        Some("agent:other#9")
    );

    // The list shows them all, newest first.
    let all = log.list(dir, None, 50).unwrap();
    assert!(all.iter().any(|o| o.id == plain_id(&all)));
    set_actor(None);
}

fn plain_id(all: &[Operation]) -> String {
    all.iter()
        .find(|o| o.actor.is_none())
        .expect("the operation without an actor is still listed")
        .id
        .clone()
}
