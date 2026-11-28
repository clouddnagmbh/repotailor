// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! E-3, strand A's half: the profile of a repository decides the SSH key (through
//! `ProfileLookup`, here a fake for strand E): only that key is offered, even when another one
//! would be accepted.

mod common;

use std::path::Path;

use common::*;
use rpt_app::AppError;
use rpt_app::profiles::{Profile, ProfileLookup, ProfileReason, ResolvedProfile};
use rpt_app::ssh::HostKeyDecision;
use rpt_ssh::fingerprint;
use tk_git_types::{GitError, GitIdentity};

struct Fixed(Option<String>);

impl ProfileLookup for Fixed {
    fn resolve(&self, _worktree: &Path) -> Result<ResolvedProfile, AppError> {
        Ok(ResolvedProfile {
            profile: Some(Profile {
                id: "work".into(),
                name: "Work".into(),
                identity: GitIdentity {
                    name: "Tess".into(),
                    email: "tess@work.example".into(),
                },
                ssh_key: self.0.clone(),
                signing: None,
                rules: Vec::new(),
                extensions: Default::default(),
            }),
            reason: ProfileReason::Chosen,
        })
    }
}

#[test]
fn the_profile_key_is_the_only_one_offered() {
    need_git!();
    let server = Server::start();
    let author = tmp("pr-author");
    work(author.path(), &[("a.txt", "a\n")]);
    let origin = server.bare("origin.git");
    git(
        author.path(),
        &["push", "-q", origin.to_str().unwrap(), "main"],
    );
    let user = user(Answer::new(HostKeyDecision::TrustOnce));
    let private = ed25519("private");
    let work_key = ed25519("work");
    write_key(user.ssh_dir(), "id_ed25519", &private, None);
    write_key(user.ssh_dir(), "id_work", &work_key, None);
    server.authorize(private.public_key());
    server.authorize(work_key.public_key());
    let somewhere = tmp("pr-repo");

    // The work profile: `id_work` (not a default file name) is found by its fingerprint.
    let client = user.client().for_worktree(
        &Fixed(Some(fingerprint(work_key.public_key()))),
        somewhere.path(),
    );
    let parent = tmp("pr-parent");
    clone(&server.url("origin.git"), parent.path(), &client).unwrap();

    // A profile key the server refuses: the accepted default key is not tried behind its back.
    server
        .authorized
        .lock()
        .unwrap()
        .retain(|k| k.key_data() != work_key.public_key().key_data());
    let parent = tmp("pr-parent2");
    let err = clone(&server.url("origin.git"), parent.path(), &client).unwrap_err();
    assert!(matches!(err, GitError::Auth(_)), "{err:?}");

    // A profile without a key: every key, the default one works.
    let any = user.client().for_worktree(&Fixed(None), somewhere.path());
    clone(&server.url("origin.git"), parent.path(), &any).unwrap();

    // A profile key that is nowhere: said in plain words.
    let gone = user
        .client()
        .for_worktree(&Fixed(Some("SHA256:nothing".into())), somewhere.path());
    let parent = tmp("pr-parent3");
    match clone(&server.url("origin.git"), parent.path(), &gone).unwrap_err() {
        GitError::Failed(m) => assert!(m.contains("SHA256:nothing"), "{m}"),
        other => panic!("{other:?}"),
    }
}
