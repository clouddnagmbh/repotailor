// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! A-6: `~/.ssh/config`: a `Host` alias with `HostName`, `User`, `Port` and `IdentityFile` is
//! what the connection uses; the rules of OpenSSH (first value wins, patterns, `!`, the URL's user
//! before the configured one).

mod common;

#[cfg(unix)]
use std::path::{Path, PathBuf};

use common::*;
use rpt_app::ssh::HostKeyDecision;
#[cfg(unix)]
use rpt_ssh::SshConfig;
use tk_git_types::GitError;

// Unix paths in the expectations; the code is the same on Windows.
#[cfg(unix)]
#[test]
fn resolution_follows_openssh() {
    let text = "\
# global part first
Port 2200

Host *.corp !build.corp
  User staff
  IdentityFile %d/.ssh/corp_%r

Host work alias2
  HostName %h.example.com
  User deploy
  Port 2222
  IdentityFile ~/.ssh/work
  IdentityFile=\"/abs/with space\"

Match host work
  User never

Host *
  User fallback
  HostName fallback.example.com
  IdentityFile ~/.ssh/id_all
";
    let config = SshConfig::parse(text);
    let home = Path::new("/home/t");
    let work = config.resolve("work", None, home, "t");
    assert_eq!(work.host_name, "work.example.com");
    assert_eq!(work.user.as_deref(), Some("deploy"));
    // The global `Port` comes first in the file, so it wins.
    assert_eq!(work.port, Some(2200));
    assert_eq!(
        work.identity_files,
        vec![
            PathBuf::from("/home/t/.ssh/work"),
            PathBuf::from("/abs/with space"),
            PathBuf::from("/home/t/.ssh/id_all"),
        ]
    );

    let corp = config.resolve("git.corp", Some("ci"), home, "t");
    assert_eq!(corp.host_name, "fallback.example.com");
    assert_eq!(corp.user.as_deref(), Some("staff"));
    // `%r` is the URL's user when it names one.
    assert_eq!(
        corp.identity_files[0],
        PathBuf::from("/home/t/.ssh/corp_ci")
    );

    let build = config.resolve("build.corp", None, home, "t");
    assert_eq!(build.user.as_deref(), Some("fallback"));

    let plain = SshConfig::parse("").resolve("github.com", None, home, "t");
    assert_eq!(plain.host_name, "github.com");
    assert_eq!(plain.user, None);
    assert_eq!(plain.port, None);
    assert!(plain.identity_files.is_empty());
}

#[test]
fn an_alias_brings_host_name_user_port_and_key() {
    need_git!();
    let server = Server::start();
    *server.user.lock().unwrap() = "deploy".into();
    let author = tmp("cfg-author");
    work(author.path(), &[("a.txt", "a\n")]);
    let origin = server.bare("origin.git");
    git(
        author.path(),
        &["push", "-q", origin.to_str().unwrap(), "main"],
    );

    let user = user(Answer::new(HostKeyDecision::Reject));
    // A default key the server does not accept, and the configured one it does.
    write_key(user.ssh_dir(), "id_ed25519", &ed25519("default"), None);
    let work_key = ed25519("work");
    write_key(&user.ssh_dir().join("keys"), "work_key", &work_key, None);
    server.authorize(work_key.public_key());
    std::fs::write(
        user.ssh_dir().join("known_hosts"),
        server.known_hosts_line(),
    )
    .unwrap();
    std::fs::write(
        user.ssh_dir().join("config"),
        format!(
            "Host other\n  HostName nowhere.invalid\n\nHost work\n  HostName 127.0.0.1\n  User deploy\n  \
             Port {}\n  IdentityFile ~/.ssh/keys/work_key\n",
            server.port
        ),
    )
    .unwrap();

    let parent = tmp("cfg-parent");
    let dir = clone("work:origin.git", parent.path(), &user.client()).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "a\n");
    let execs = server.execs.lock().unwrap().clone();
    assert_eq!(execs[0].user, "deploy");

    // The URL's user comes before the configured one: the server refuses `git`.
    let parent = tmp("cfg-parent2");
    let err = clone("git@work:origin.git", parent.path(), &user.client()).unwrap_err();
    assert!(
        matches!(&err, GitError::Auth(host) if host == "work"),
        "{err:?}"
    );
}
