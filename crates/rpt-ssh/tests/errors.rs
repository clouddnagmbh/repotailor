// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! A-7: a wrong key or refused access is `git-auth` with the host; network trouble is `git` in
//! plain words (and never a stack of library errors).

mod common;

use common::*;
use rpt_app::AppError;
use rpt_app::ssh::HostKeyDecision;
use tk_git_types::GitError;

fn origin_server() -> Server {
    let server = Server::start();
    let author = tmp("er-author");
    work(author.path(), &[("a.txt", "a\n")]);
    let origin = server.bare("origin.git");
    git(
        author.path(),
        &["push", "-q", origin.to_str().unwrap(), "main"],
    );
    server
}

fn app(err: GitError) -> AppError {
    AppError::from(err)
}

#[test]
fn a_wrong_or_missing_key_is_git_auth_with_the_host() {
    need_git!();
    let server = origin_server();
    let user = user(Answer::new(HostKeyDecision::TrustOnce));
    let parent = tmp("er-parent");
    // No key at all.
    let err = clone(&server.url("origin.git"), parent.path(), &user.client()).unwrap_err();
    let host = format!("127.0.0.1:{}", server.port);
    assert_eq!(
        app(err),
        AppError::GitAuth {
            message: host.clone()
        }
    );
    // A key the server does not accept.
    write_key(user.ssh_dir(), "id_ed25519", &ed25519("wrong"), None);
    let err = clone(&server.url("origin.git"), parent.path(), &user.client()).unwrap_err();
    assert_eq!(app(err), AppError::GitAuth { message: host });
    // Nothing is left behind.
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
}

fn git_message(err: GitError) -> String {
    match app(err) {
        AppError::Git { message } => message,
        other => panic!("expected kind git, got {other:?}"),
    }
}

#[test]
fn network_trouble_is_git_in_plain_words() {
    let user = user(Answer::new(HostKeyDecision::TrustOnce));
    let parent = tmp("er-net");

    // Nobody listens on the port.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let m = git_message(
        clone(
            &format!("ssh://git@127.0.0.1:{port}/x.git"),
            parent.path(),
            &user.client(),
        )
        .unwrap_err(),
    );
    assert!(
        m.contains(&format!("cannot reach 127.0.0.1:{port}")) && m.contains("refused"),
        "{m}"
    );

    // The name does not exist (`.invalid` never resolves).
    let m = git_message(
        clone(
            "git@no-such-host.invalid:x.git",
            parent.path(),
            &user.client(),
        )
        .unwrap_err(),
    );
    assert!(
        m.contains("no-such-host.invalid") && m.contains("could not be found"),
        "{m}"
    );

    // Something that is no SSH server closes the connection.
    let fake = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = fake.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for conn in fake.incoming().flatten() {
            use std::io::Write as _;
            let mut conn = conn;
            let _ = conn.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n");
        }
    });
    let m = git_message(
        clone(
            &format!("ssh://git@127.0.0.1:{port}/x.git"),
            parent.path(),
            &user.client(),
        )
        .unwrap_err(),
    );
    assert!(m.contains(&format!("127.0.0.1:{port}")), "{m}");
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
}

#[test]
fn a_missing_repository_says_what_the_server_said() {
    need_git!();
    let server = origin_server();
    let user = user(Answer::new(HostKeyDecision::TrustOnce));
    let key = ed25519("ok");
    write_key(user.ssh_dir(), "id_ed25519", &key, None);
    server.authorize(key.public_key());
    let parent = tmp("er-missing");
    let m = git_message(
        clone(
            &server.url("nothing-here.git"),
            parent.path(),
            &user.client(),
        )
        .unwrap_err(),
    );
    assert!(m.contains("nothing-here.git"), "{m}");
    assert!(m.contains(&format!("127.0.0.1:{}", server.port)), "{m}");
}
