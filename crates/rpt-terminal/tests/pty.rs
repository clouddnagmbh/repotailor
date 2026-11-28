// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! A-1 (PTY) and A-2 (a `git commit` typed in the terminal is reported) of wave 7. Unix only: the
//! tests drive `/bin/sh` and, for A-2, real `git` (only in tests).
#![cfg(unix)]

use std::{
    path::Path,
    process::Command,
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use rpt_terminal::{
    DEFAULT_SIZE, TerminalEvent, TerminalService, TerminalSize, TerminalSpawn, Terminals,
};

fn terminals() -> (Terminals, Receiver<TerminalEvent>) {
    let (tx, rx) = channel();
    let tx = std::sync::Mutex::new(tx);
    (
        Terminals::with_sink(move |e| {
            let _ = tx.lock().unwrap().send(e);
        }),
        rx,
    )
}

fn spawn(t: &Terminals, dir: &Path) -> rpt_terminal::TerminalSession {
    t.spawn(&TerminalSpawn {
        worktree: dir.to_string_lossy().into_owned(),
        shell: Some("/bin/sh".into()),
        size: DEFAULT_SIZE,
    })
    .unwrap()
}

fn type_line(t: &Terminals, id: &str, line: &str) {
    t.write(id, &STANDARD.encode(format!("{line}\n"))).unwrap();
}

/// Collects output of `id` until `needle` shows up (in output text) or `secs` pass.
fn wait_for(rx: &Receiver<TerminalEvent>, id: &str, needle: &str, secs: u64) -> (String, bool) {
    let end = Instant::now() + Duration::from_secs(secs);
    let mut text = String::new();
    while Instant::now() < end {
        if let Ok(TerminalEvent::Output { session, data }) =
            rx.recv_timeout(Duration::from_millis(100))
            && session == id
        {
            text.push_str(&String::from_utf8_lossy(&STANDARD.decode(data).unwrap()));
            if text.contains(needle) {
                return (text, true);
            }
        }
    }
    (text, false)
}

#[test]
fn a1_shell_starts_in_the_worktree_io_resize_exit_several_sessions() {
    let dir = tempfile::tempdir().unwrap();
    let dir_path = dir.path().canonicalize().unwrap();
    let other = tempfile::tempdir().unwrap();
    let (t, rx) = terminals();
    let a = spawn(&t, &dir_path);
    let b = spawn(&t, other.path());
    assert_ne!(a.id, b.id);
    assert_eq!(a.exited, None);
    assert_eq!(t.list(None).unwrap().len(), 2);
    let only_a = t.list(Some(&a.worktree)).unwrap();
    assert_eq!(only_a.len(), 1);
    assert_eq!(only_a[0].id, a.id);

    // Input and output; the working directory and the marker.
    type_line(&t, &a.id, "echo cwd=$(pwd) marker=$REPOTAILOR");
    let (text, ok) = wait_for(
        &rx,
        &a.id,
        &format!("cwd={} marker=1", dir_path.display()),
        10,
    );
    assert!(ok, "output was: {text}");

    // Resize reaches the shell.
    t.resize(&a.id, TerminalSize { rows: 31, cols: 97 })
        .unwrap();
    assert_eq!(
        t.list(Some(&a.worktree)).unwrap()[0].size,
        TerminalSize { rows: 31, cols: 97 }
    );
    // Under load the shell may answer before it has handled SIGWINCH; ask again a few times. A
    // size that never arrives still fails.
    let mut seen = String::new();
    let mut ok = false;
    for _ in 0..5 {
        type_line(&t, &a.id, "echo size=$(stty size)");
        let (text, found) = wait_for(&rx, &a.id, "size=31 97", 4);
        seen.push_str(&text);
        if found {
            ok = true;
            break;
        }
    }
    assert!(ok, "output was: {seen}");

    // The sessions are independent: closing one leaves the other.
    t.close(&b.id).unwrap();
    assert_eq!(t.list(None).unwrap().len(), 1);
    assert!(t.write(&b.id, "").is_err());
    type_line(&t, &a.id, "echo still=here");
    assert!(wait_for(&rx, &a.id, "still=here", 10).1);

    // The shell ends with its exit code.
    type_line(&t, &a.id, "exit 7");
    let end = Instant::now() + Duration::from_secs(10);
    let mut code = None;
    while code.is_none() && Instant::now() < end {
        if let Ok(TerminalEvent::Exit { session, code: c }) =
            rx.recv_timeout(Duration::from_millis(100))
            && session == a.id
        {
            code = Some(c);
        }
    }
    assert_eq!(code, Some(7));
    assert_eq!(t.list(None).unwrap()[0].exited, Some(7));
    t.close(&a.id).unwrap();
    assert!(t.list(None).unwrap().is_empty());
}

#[test]
fn a_missing_worktree_is_not_found() {
    let (t, _rx) = terminals();
    let err = t
        .spawn(&TerminalSpawn {
            worktree: "/definitely/not/here".into(),
            shell: Some("/bin/sh".into()),
            size: DEFAULT_SIZE,
        })
        .unwrap_err();
    assert!(matches!(err, rpt_app::AppError::NotFound { .. }));
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn wait_changed(rx: &Receiver<TerminalEvent>, id: &str, secs: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if let Ok(TerminalEvent::Changed { session }) = rx.recv_timeout(Duration::from_millis(100))
            && session == id
        {
            return true;
        }
    }
    false
}

fn drain(rx: &Receiver<TerminalEvent>) {
    while rx.recv_timeout(Duration::from_millis(500)).is_ok() {}
}

#[test]
fn a2_a_git_commit_in_the_terminal_is_reported_as_changed() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().canonicalize().unwrap();
    git(&p, &["init", "-q", "-b", "main"]);
    git(&p, &["config", "user.name", "T"]);
    git(&p, &["config", "user.email", "t@example.com"]);
    git(&p, &["commit", "-q", "--allow-empty", "-m", "first"]);
    let (t, rx) = terminals();
    let s = spawn(&t, &p);
    // Let the shell start up; nothing moved yet, so nothing is reported.
    type_line(&t, &s.id, "echo ready");
    assert!(wait_for(&rx, &s.id, "ready", 10).1);
    assert!(
        !wait_changed(&rx, &s.id, 1),
        "no change yet, nothing to report"
    );
    drain(&rx);

    type_line(
        &t,
        &s.id,
        "echo x > f.txt && git add f.txt && git commit -q -m second",
    );
    assert!(wait_changed(&rx, &s.id, 15), "the commit was not reported");

    // A command that only reads reports nothing (`git status` may refresh the index, a change).
    drain(&rx);
    type_line(&t, &s.id, "git log --oneline > /dev/null");
    assert!(!wait_changed(&rx, &s.id, 2));

    // A branch created in the shell is reported too (refs).
    type_line(&t, &s.id, "git branch topic");
    assert!(wait_changed(&rx, &s.id, 15));
}
