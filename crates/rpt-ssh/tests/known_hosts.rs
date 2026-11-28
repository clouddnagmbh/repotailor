// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! A-4: `known_hosts`. An unknown host is asked about (with its fingerprint); "always" writes a
//! line `ssh-keygen -F` finds; a changed key is refused and can only be trusted once (after the
//! old entry is removed, "always" works again); without anyone to answer (CLI without a terminal,
//! MCP) the connection is rejected.

mod common;

use std::io::Read as _;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use common::*;
use rpt_app::ssh::{HostKeyDecision, HostKeyProblem, SshService as _};
use rpt_ssh::{LocalSsh, PendingHostKeys, RejectHostKeys, SshClient, fingerprint};
use tk_git_types::GitError;
use tk_git_types::ssh::{SshConnector as _, SshTarget};

fn target(server: &Server) -> SshTarget {
    SshTarget {
        user: Some("git".into()),
        host: "127.0.0.1".into(),
        port: Some(server.port),
        path: "/origin.git".into(),
    }
}

/// Connects and reads the first bytes of the ref advertisement.
fn connect(client: &SshClient, server: &Server) -> Result<(), GitError> {
    let mut stream = client.exec(&target(server), "git-upload-pack '/origin.git'")?;
    let mut first = [0u8; 4];
    stream
        .reader
        .read_exact(&mut first)
        .map_err(|e| GitError::Failed(e.to_string()))?;
    Ok(())
}

fn setup(answer: Arc<dyn rpt_app::ssh::HostKeyPrompter>) -> (Server, User) {
    let server = Server::start();
    let author = tmp("kh-author");
    work(author.path(), &[("a.txt", "a\n")]);
    let origin = server.bare("origin.git");
    git(
        author.path(),
        &["push", "-q", origin.to_str().unwrap(), "main"],
    );
    let user = user(answer);
    let key = ed25519("tester");
    write_key(user.ssh_dir(), "id_ed25519", &key, None);
    server.authorize(key.public_key());
    (server, user)
}

fn known_hosts(user: &User) -> Option<String> {
    std::fs::read_to_string(user.ssh_dir().join("known_hosts")).ok()
}

#[test]
fn an_unknown_host_is_asked_about_and_always_writes_a_line_ssh_keygen_finds() {
    need_git!();
    let answer = Answer::new(HostKeyDecision::TrustAlways);
    let (server, user) = setup(answer.clone());
    connect(&user.client(), &server).unwrap();
    {
        let asked = answer.asked.lock().unwrap();
        assert_eq!(asked.len(), 1);
        let prompt = &asked[0];
        assert_eq!(prompt.problem, HostKeyProblem::Unknown);
        assert_eq!(prompt.host, format!("[127.0.0.1]:{}", server.port));
        assert_eq!(prompt.key_type, "ssh-ed25519");
        assert_eq!(
            prompt.fingerprint,
            fingerprint(server.host_key.public_key())
        );
        assert!(prompt.fingerprint.starts_with("SHA256:"));
        assert_eq!(prompt.previous_fingerprint, None);
    }
    let file = known_hosts(&user).unwrap();
    assert_eq!(file, server.known_hosts_line());
    // The next connection asks nothing.
    connect(&user.client(), &server).unwrap();
    assert_eq!(answer.count(), 1);
    // `ssh-keygen -F` finds the line (where OpenSSH is installed).
    if let Ok(out) = Command::new("ssh-keygen")
        .args(["-F", &format!("[127.0.0.1]:{}", server.port), "-f"])
        .arg(user.ssh_dir().join("known_hosts"))
        .output()
    {
        assert!(out.status.success(), "ssh-keygen -F did not find the host");
        assert!(String::from_utf8_lossy(&out.stdout).contains("ssh-ed25519"));
    }
    // And the settings page lists it.
    let listed = LocalSsh::new(user.env.clone()).known_hosts().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        listed[0].fingerprint,
        fingerprint(server.host_key.public_key())
    );
    assert!(!listed[0].hashed);
}

#[test]
fn trust_once_connects_and_writes_nothing_reject_refuses() {
    need_git!();
    let answer = Answer::new(HostKeyDecision::TrustOnce);
    let (server, user) = setup(answer.clone());
    connect(&user.client(), &server).unwrap();
    assert_eq!(known_hosts(&user), None);
    answer.set(HostKeyDecision::Reject);
    let err = connect(&user.client(), &server).unwrap_err();
    match err {
        GitError::Failed(m) => assert!(m.contains("not trusted"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(answer.count(), 2);
    assert_eq!(known_hosts(&user), None);
}

#[test]
fn nobody_to_ask_rejects() {
    need_git!();
    let (server, user) = setup(Arc::new(RejectHostKeys));
    assert!(matches!(
        connect(&user.client(), &server),
        Err(GitError::Failed(_))
    ));
    assert_eq!(known_hosts(&user), None);
}

#[test]
fn a_changed_key_is_refused_once_only_and_always_after_removing_the_old_entry() {
    need_git!();
    let answer = Answer::new(HostKeyDecision::TrustAlways);
    let (server, user) = setup(answer.clone());
    let impostor = ed25519("old");
    let old_line = format!(
        "[127.0.0.1]:{} {}\n",
        server.port,
        impostor
            .public_key()
            .to_openssh()
            .unwrap()
            .rsplit_once(' ')
            .unwrap()
            .0
    );
    let other_host = "github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl\n";
    let file = format!("{other_host}{old_line}");
    std::fs::write(user.ssh_dir().join("known_hosts"), &file).unwrap();

    // "Always" is not allowed for a changed key.
    let err = connect(&user.client(), &server).unwrap_err();
    match &err {
        GitError::Failed(m) => assert!(m.contains("changed"), "{m}"),
        other => panic!("{other:?}"),
    }
    {
        let asked = answer.asked.lock().unwrap();
        assert_eq!(asked[0].problem, HostKeyProblem::Changed);
        assert_eq!(
            asked[0].previous_fingerprint.as_deref(),
            Some(fingerprint(impostor.public_key()).as_str())
        );
    }
    assert_eq!(known_hosts(&user).unwrap(), file);
    // Rejected: refused, unchanged.
    answer.set(HostKeyDecision::Reject);
    assert!(connect(&user.client(), &server).is_err());
    // Once: connects, still unchanged.
    answer.set(HostKeyDecision::TrustOnce);
    connect(&user.client(), &server).unwrap();
    assert_eq!(known_hosts(&user).unwrap(), file);

    // Remove the old entry (it goes to the trash), then "always" works.
    let ssh = LocalSsh::new(user.env.clone());
    ssh.remove_known_host(&format!("[127.0.0.1]:{}", server.port))
        .unwrap();
    assert_eq!(known_hosts(&user).unwrap(), other_host);
    let trash = user.env.config_dir.join("trash/known_hosts");
    let kept: Vec<_> = std::fs::read_dir(&trash).unwrap().flatten().collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read_to_string(kept[0].path()).unwrap(), old_line);
    answer.set(HostKeyDecision::TrustAlways);
    connect(&user.client(), &server).unwrap();
    assert_eq!(
        known_hosts(&user).unwrap(),
        format!("{other_host}{}", server.known_hosts_line())
    );
}

#[test]
fn hashed_entries_are_known() {
    need_git!();
    let answer = Answer::new(HostKeyDecision::Reject);
    let (server, user) = setup(answer.clone());
    let path = user.ssh_dir().join("known_hosts");
    std::fs::write(&path, server.known_hosts_line()).unwrap();
    let Ok(out) = Command::new("ssh-keygen")
        .arg("-H")
        .arg("-f")
        .arg(&path)
        .output()
    else {
        eprintln!("skipped: ssh-keygen is not installed");
        return;
    };
    assert!(out.status.success());
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("|1|"));
    connect(&user.client(), &server).unwrap();
    assert_eq!(answer.count(), 0);
    let listed = LocalSsh::new(user.env.clone()).known_hosts().unwrap();
    assert!(listed[0].hashed);
}

#[test]
fn the_app_answers_through_the_pending_questions() {
    need_git!();
    let pending = PendingHostKeys::new(Duration::from_secs(20));
    let (server, user) = setup(Arc::new(pending.clone()));
    let client = user.client();
    let port = server.port;
    let connecting = std::thread::spawn(move || {
        let r = connect(&client, &server);
        (r, server)
    });
    let prompt = loop {
        if let Some(p) = pending.pending().into_iter().next() {
            break p;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(prompt.host, format!("[127.0.0.1]:{port}"));
    assert!(!pending.answer("hk-unknown", HostKeyDecision::TrustOnce));
    assert!(pending.answer(&prompt.id, HostKeyDecision::TrustOnce));
    let (result, _server) = connecting.join().unwrap();
    result.unwrap();
    assert!(pending.pending().is_empty());
    // Unanswered questions time out as a rejection.
    let short = PendingHostKeys::new(Duration::from_millis(50));
    let prompt = rpt_app::ssh::HostKeyPrompt {
        id: String::new(),
        host: "h".into(),
        key_type: "ssh-ed25519".into(),
        fingerprint: "SHA256:x".into(),
        problem: HostKeyProblem::Unknown,
        previous_fingerprint: None,
    };
    use rpt_app::ssh::HostKeyPrompter as _;
    assert_eq!(short.ask(&prompt), HostKeyDecision::Reject);
    assert!(short.pending().is_empty());
}
