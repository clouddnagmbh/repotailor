// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! A-1: clone, fetch and push over `ssh://` and `user@host:path` against the SSH server in the
//! test (russh, Ed25519 host and user keys) through RepoTailor's connector and the kit's core.

mod common;

use common::*;
use rpt_app::ssh::HostKeyDecision;
use tk_git::NoCredentials;

/// A server with `origin.git` (two commits by Ada), a user whose Ed25519 key it accepts and
/// whose `known_hosts` trusts it, and an alias `forge` for it in `~/.ssh/config`.
fn setup() -> (Server, User, Tmp) {
    let server = Server::start();
    let author = tmp("author");
    work(author.path(), &[("a.txt", "one\n"), ("b.txt", "two\n")]);
    let origin = server.bare("origin.git");
    git(
        author.path(),
        &["push", "-q", origin.to_str().unwrap(), "main"],
    );
    let user = user(Answer::new(HostKeyDecision::Reject));
    let key = ed25519("tester@laptop");
    write_key(user.ssh_dir(), "id_ed25519", &key, None);
    server.authorize(key.public_key());
    std::fs::write(
        user.ssh_dir().join("known_hosts"),
        server.known_hosts_line(),
    )
    .unwrap();
    std::fs::write(
        user.ssh_dir().join("config"),
        format!("Host forge\n  HostName 127.0.0.1\n  Port {}\n", server.port),
    )
    .unwrap();
    (server, user, author)
}

#[test]
fn clone_fetch_and_push_over_ssh_urls() {
    need_git!();
    let (server, user, author) = setup();
    let origin = server.root.path().join("origin.git");
    let client = user.client();

    // Clone over ssh://.
    let parent = tmp("parent");
    let dir = clone(&server.url("origin.git"), parent.path(), &client).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("b.txt")).unwrap(), "two\n");
    assert_eq!(
        git(&dir, &["rev-parse", "HEAD"]),
        git(&origin, &["rev-parse", "main"])
    );
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
    let exec = server.execs.lock().unwrap()[0].clone();
    assert_eq!(exec.user, "git");
    assert_eq!(exec.command, "git-upload-pack '/origin.git'");

    // Fetch (the pull's fetch) a new commit.
    std::fs::write(author.path().join("a.txt"), "one more\n").unwrap();
    git(author.path(), &["commit", "-qam", "more"]);
    git(
        author.path(),
        &["push", "-q", origin.to_str().unwrap(), "main"],
    );
    git(&dir, &["config", "user.name", "Tess"]);
    git(&dir, &["config", "user.email", "tess@example.com"]);
    let repo = common::repo(&dir, &client);
    repo.pull(&NoCredentials, None).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "one more\n"
    );
    assert_eq!(
        git(&dir, &["rev-parse", "origin/main"]),
        git(&origin, &["rev-parse", "main"])
    );

    // Push a fast-forward.
    std::fs::write(dir.join("c.txt"), "from tess\n").unwrap();
    let repo = common::repo(&dir, &client);
    repo.commit("from tess", &["c.txt".to_owned()], None)
        .unwrap();
    repo.push(&NoCredentials).unwrap();
    assert_eq!(
        git(&origin, &["rev-parse", "main"]),
        git(&dir, &["rev-parse", "HEAD"])
    );
    assert_eq!(git(&origin, &["fsck", "--no-progress"]), "");
    assert_eq!(
        server.execs.lock().unwrap().last().unwrap().command,
        "git-receive-pack '/origin.git'"
    );
}

#[test]
fn the_scp_form_goes_through_the_alias_of_the_ssh_config() {
    need_git!();
    let (server, user, _author) = setup();
    let parent = tmp("parent-scp");
    let dir = clone("git@forge:origin.git", parent.path(), &user.client()).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "one\n");
    assert_eq!(
        server.execs.lock().unwrap()[0].command,
        "git-upload-pack 'origin.git'"
    );
    // Push a new branch back the same way.
    git(&dir, &["config", "user.name", "Tess"]);
    git(&dir, &["config", "user.email", "tess@example.com"]);
    git(&dir, &["switch", "-q", "-c", "topic"]);
    std::fs::write(dir.join("t.txt"), "topic\n").unwrap();
    let repo = common::repo(&dir, &user.client());
    repo.commit("topic", &["t.txt".to_owned()], None).unwrap();
    repo.push(&NoCredentials).unwrap();
    assert_eq!(
        git(
            &server.root.path().join("origin.git"),
            &["rev-parse", "topic"]
        ),
        git(&dir, &["rev-parse", "HEAD"])
    );
}

#[test]
fn an_empty_repository_clones_and_takes_the_first_push() {
    need_git!();
    let (server, user, _author) = setup();
    let empty = server.bare("empty.git");
    let parent = tmp("parent-empty");
    let dir = clone(&server.url("empty.git"), parent.path(), &user.client()).unwrap();
    git(&dir, &["config", "user.name", "Tess"]);
    git(&dir, &["config", "user.email", "tess@example.com"]);
    std::fs::write(dir.join("x.txt"), "x\n").unwrap();
    let repo = common::repo(&dir, &user.client());
    repo.commit("first", &["x.txt".to_owned()], None).unwrap();
    repo.push(&NoCredentials).unwrap();
    assert_eq!(
        git(&empty, &["rev-parse", "main"]),
        git(&dir, &["rev-parse", "HEAD"])
    );
}

#[test]
fn the_command_layer_uses_the_installed_connector() {
    need_git!();
    let (server, user, author) = setup();
    let origin = server.root.path().join("origin.git");
    let client = user.client();
    rpt_app::ssh::install_connector(move |_worktree| {
        Some(std::sync::Arc::new(client.clone())
            as std::sync::Arc<dyn tk_git_types::ssh::SshConnector>)
    });
    let parent = tmp("parent-app");
    let dir = rpt_app::ssh::clone("git@forge:origin.git", parent.path(), &NoCredentials).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "one\n");
    git(&dir, &["config", "user.name", "Tess"]);
    git(&dir, &["config", "user.email", "tess@example.com"]);
    s_commit(author.path(), &origin);
    rpt_app::git::open(&dir)
        .unwrap()
        .pull(&NoCredentials, None)
        .unwrap();
    assert_eq!(
        git(&dir, &["rev-parse", "HEAD"]),
        git(&origin, &["rev-parse", "main"])
    );

    // The clone dialog (strand C, C-5) clones over SSH through the same connector.
    let request = rpt_app::workspace::CloneRequest {
        url: "git@forge:origin.git".into(),
        parent: None,
        name: Some("named".into()),
        branch: None,
    };
    let named =
        rpt_app::workspace::clone_repository(&request, parent.path(), &NoCredentials).unwrap();
    assert_eq!(named, parent.path().join("named"));
    assert_eq!(
        git(&named, &["rev-parse", "HEAD"]),
        git(&origin, &["rev-parse", "main"])
    );
}

/// One more commit on the server's `main`.
fn s_commit(author: &std::path::Path, origin: &std::path::Path) {
    std::fs::write(author.join("z.txt"), "z\n").unwrap();
    git(author, &["add", "z.txt"]);
    git(author, &["commit", "-qm", "z"]);
    git(author, &["push", "-q", origin.to_str().unwrap(), "main"]);
}
