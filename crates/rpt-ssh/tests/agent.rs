// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! A-3: keys held by the agent are used without the app reading the private key. The agent here
//! is an agent on a Unix socket in the test, holding the key in memory only; there is no key file
//! in `~/.ssh` at all. Windows (OpenSSH pipe, Pageant) is a run by hand.

#![cfg(unix)]

mod common;

use std::sync::atomic::Ordering;

use common::*;
use rpt_app::ssh::{HostKeyDecision, SshAgentSource, SshService as _};
use rpt_ssh::{AgentSource, LocalSsh, fingerprint};

#[test]
fn the_agent_signs_and_no_key_file_is_read() {
    need_git!();
    let server = Server::start();
    let author = tmp("ag-author");
    work(author.path(), &[("a.txt", "a\n")]);
    let origin = server.bare("origin.git");
    git(
        author.path(),
        &["push", "-q", origin.to_str().unwrap(), "main"],
    );

    let mut user = user(Answer::new(HostKeyDecision::TrustAlways));
    let held = ed25519("in the agent");
    let other = ed25519("also in the agent");
    server.authorize(held.public_key());
    let (socket, signed) = agent(user.home.path(), &[other.clone(), held.clone()]);
    user.env.agent = AgentSource::Path(socket);
    // A key file the server does not accept: the agent's key must win without it.
    write_key(user.ssh_dir(), "id_ed25519", &ed25519("file"), None);
    #[cfg(unix)]
    {
        // The file cannot even be read: authentication must not need it.
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(
            user.ssh_dir().join("id_ed25519"),
            std::fs::Permissions::from_mode(0o000),
        )
        .unwrap();
    }

    let status = LocalSsh::new(user.env.clone()).agent().unwrap();
    assert_eq!(status.source, SshAgentSource::Openssh);
    // The agent decides the order (russh's agent keeps its keys in a hash map).
    let mut listed = status.fingerprints.clone();
    listed.sort();
    let mut expected = vec![
        fingerprint(other.public_key()),
        fingerprint(held.public_key()),
    ];
    expected.sort();
    assert_eq!(listed, expected);

    let parent = tmp("ag-parent");
    let dir = clone(&server.url("origin.git"), parent.path(), &user.client()).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), "a\n");
    assert!(
        signed.load(Ordering::SeqCst) >= 1,
        "the agent signed nothing"
    );

    // A profile key that the agent holds is the only one offered.
    let profile = user
        .client()
        .with_key(Some(fingerprint(other.public_key())));
    let parent2 = tmp("ag-parent2");
    let err = clone(&server.url("origin.git"), parent2.path(), &profile).unwrap_err();
    assert!(matches!(err, tk_git_types::GitError::Auth(_)), "{err:?}");
    let profile = user.client().with_key(Some(fingerprint(held.public_key())));
    clone(&server.url("origin.git"), parent2.path(), &profile).unwrap();

    // Without an agent: the source is none.
    user.env.agent = AgentSource::None;
    let none = LocalSsh::new(user.env.clone()).agent().unwrap();
    assert_eq!(none.source, SshAgentSource::None);
    assert!(none.fingerprints.is_empty());
}
