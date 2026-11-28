// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! D-4: every writer of the core signs when the profile asks for it (commit, commit of the
//! index, amend, merge, cherry-pick, revert, stash), and each signature passes real `git
//! verify-commit`. Without signing in the profile or the configuration nothing is signed.

mod common;

use common::*;
use rpt_app::signing::SigningFormat;
use tk_git::{ActionOptions, NoCredentials};
use tk_git_types::actions::GitAction;
use tk_git_types::index::GitStagedCommit;

fn act(json: &str) -> GitAction {
    serde_json::from_str(json).unwrap()
}

fn verified(w: &World, rev: &str) {
    let (ok, out) = w.git_try(&["verify-commit", rev]);
    assert!(ok, "{rev} does not verify: {out}");
}

fn unsigned(w: &World, rev: &str) {
    let raw = w.git(&["cat-file", "commit", rev]);
    assert!(!raw.contains("\ngpgsig "), "{rev} is signed:\n{raw}");
}

fn ssh_profile(
    w: &World,
    sign_commits: bool,
) -> std::sync::Arc<dyn rpt_app::profiles::ProfileLookup> {
    let key = w.ssh_key("id_ed25519", "", "ada@example.com");
    w.allow(&[("ada@example.com", &w.public_key(&key))]);
    let fp = ssh_key::PublicKey::from_openssh(&w.public_key(&key))
        .unwrap()
        .fingerprint(ssh_key::HashAlg::Sha256)
        .to_string();
    profile(SigningFormat::Ssh, &fp, sign_commits)
}

#[test]
fn every_writer_signs_when_the_profile_asks() {
    let w = World::new();
    let repo = w.repo(Some(ssh_profile(&w, true)));
    let opts = ActionOptions {
        unsaved: false,
        credentials: &NoCredentials,
        identity: None,
    };
    let go = |json: &str| {
        repo.apply(&act(json), &opts).unwrap();
    };

    // Commit (without staging) and commit of the index.
    let c = w.commit(&repo, "notes.txt", "a\n", "commit").unwrap();
    verified(&w, &c);
    w.write("notes.txt", "b\n");
    repo.stage(&["/notes.txt".to_owned()]).unwrap();
    let c = repo
        .commit_staged(
            &GitStagedCommit {
                message: "staged".into(),
            },
            None,
        )
        .unwrap();
    verified(&w, &c.oid);

    // Merge: a real merge commit.
    go(r#"{"action":"create-branch","name":"other","start":"HEAD","switch":true}"#);
    let on_other = w.commit(&repo, "other.txt", "o\n", "on other").unwrap();
    go(r#"{"action":"switch","target":"main"}"#);
    w.commit(&repo, "main.txt", "m\n", "on main").unwrap();
    go(r#"{"action":"merge","from":"other"}"#);
    let parents = w.git(&["rev-list", "--parents", "-n", "1", "HEAD"]);
    assert_eq!(parents.split_whitespace().count(), 3, "{parents}");
    verified(&w, "HEAD");

    // Revert and cherry-pick.
    let later = w.commit(&repo, "later.txt", "l\n", "later").unwrap();
    go(&format!(r#"{{"action":"revert","commit":"{later}"}}"#));
    verified(&w, "HEAD");
    go(r#"{"action":"create-branch","name":"third","start":"HEAD~3","switch":true}"#);
    let on_third = w.commit(&repo, "third.txt", "t\n", "on third").unwrap();
    go(r#"{"action":"switch","target":"main"}"#);
    go(&format!(
        r#"{{"action":"cherry-pick","commit":"{on_third}"}}"#
    ));
    verified(&w, "HEAD");
    assert_eq!(w.git(&["log", "-1", "--format=%s"]).trim(), "on third");

    // Amend.
    go(r#"{"action":"amend","message":"reworded"}"#);
    verified(&w, "HEAD");
    assert_eq!(w.git(&["log", "-1", "--format=%s"]).trim(), "reworded");
    let _ = on_other;
}

/// The kit routes the commits of a stash (index, working tree, untracked) through the signer.
#[test]
fn stash_commits_are_signed_when_the_profile_asks() {
    let w = World::new();
    let repo = w.repo(Some(ssh_profile(&w, true)));
    let opts = ActionOptions {
        unsaved: false,
        credentials: &NoCredentials,
        identity: None,
    };
    w.write("README.md", "parked\n");
    w.write("untracked.txt", "u\n");
    repo.apply(&act(r#"{"action":"stash","message":"parked"}"#), &opts)
        .unwrap();
    verified(&w, "stash@{0}");
    verified(&w, "stash@{0}^2");
    // The untracked-files commit, when the kit wrote one, is signed as well.
    if w.git_try(&["rev-parse", "--verify", "-q", "stash@{0}^3"]).0 {
        verified(&w, "stash@{0}^3");
    }
    let list = w.git(&["stash", "list"]);
    assert!(list.contains("parked"), "{list}");
}

#[test]
fn nothing_is_signed_unless_the_profile_or_the_configuration_asks() {
    let w = World::new();
    // No profile, no `commit.gpgsign`.
    let repo = w.repo(None);
    let c = w.commit(&repo, "a.txt", "a\n", "plain").unwrap();
    unsigned(&w, &c);
    // A profile that signs only when asked (`sign_commits: false`).
    let repo = w.repo(Some(ssh_profile(&w, false)));
    let c = w.commit(&repo, "b.txt", "b\n", "not asked").unwrap();
    unsigned(&w, &c);
    // ... signs when the configuration asks for every commit (`commit.gpgsign`).
    w.config("commit.gpgsign", "true");
    let c = w.commit(&repo, "c.txt", "c\n", "asked").unwrap();
    verified(&w, &c);
    // A profile without signing leaves it to the configuration.
    let lookup = std::sync::Arc::new(Profiles(None));
    let repo = w.repo(Some(lookup));
    w.git(&["config", "--unset", "commit.gpgsign"]);
    let c = w.commit(&repo, "d.txt", "d\n", "plain again").unwrap();
    unsigned(&w, &c);
}

#[test]
fn opening_through_rpt_sign_signs_for_the_app() {
    // `rpt_sign::open` is what the app's writers open repositories with.
    let w = World::new();
    let lookup = ssh_profile(&w, true);
    let mut env = w.env();
    env.options = rpt_app::git::options();
    let repo = rpt_sign::open(w.dir(), env, Some(lookup)).unwrap();
    let c = w.commit(&repo, "a.txt", "a\n", "through open").unwrap();
    verified(&w, &c);
}
