// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! D-2: a GPG signature made through the installed `gpg` (from `gpg.program` or the path) passes
//! real `git verify-commit`. Without `gpg` the app says so in plain words and GPG is off; SSH
//! still signs. The tests that need `gpg` skip (with a note) where it is not installed.

mod common;

use common::*;
use rpt_app::signing::{SigningFormat, SigningService as _};

macro_rules! need_gpg {
    ($uid:expr) => {
        match Gpg::new($uid) {
            Some(g) => g,
            None => {
                eprintln!("skipped: no gpg installed");
                return;
            }
        }
    };
}

#[test]
fn a_commit_signed_through_gpg_passes_git_verify_commit() {
    let gpg = need_gpg!("Ada Lovelace <ada@example.com>");
    let mut w = World::new();
    w.gnupg_home = Some(gpg.home.clone());
    w.config("commit.gpgsign", "true");
    w.config("user.signingkey", &gpg.fingerprint);
    // The program `gpg.program` names, as git runs it.
    w.config("gpg.program", gpg.program.to_str().unwrap());
    let repo = w.repo(None);
    let oid = w.commit(&repo, "a.txt", "a\n", "gpg signed").unwrap();
    let (ok, out) = w.git_try(&["verify-commit", "-v", &oid]);
    assert!(ok, "git verify-commit failed: {out}");
    assert_eq!(w.git_state(&oid), "G");
    let raw = w.git(&["cat-file", "commit", &oid]);
    assert!(
        armor(&raw)
            .unwrap()
            .starts_with("-----BEGIN PGP SIGNATURE-----\n")
    );

    // Without user.signingkey gpg signs as the committer, as git does.
    w.git(&["config", "--unset", "user.signingkey"]);
    w.git(&["config", "--unset", "gpg.program"]);
    let repo = w.repo(None);
    let oid = w.commit(&repo, "b.txt", "b\n", "as the committer").unwrap();
    assert!(w.git_try(&["verify-commit", &oid]).0);

    // A profile with a GPG key.
    w.git(&["config", "--unset", "commit.gpgsign"]);
    let repo = w.repo(Some(profile(SigningFormat::Gpg, &gpg.fingerprint, true)));
    let oid = w.commit(&repo, "c.txt", "c\n", "profile").unwrap();
    assert!(w.git_try(&["verify-commit", &oid]).0);

    // The settings page sees gpg and its key.
    let service = rpt_sign::Service::new(w.env());
    let caps = service.capabilities().unwrap();
    let info = caps.gpg.expect("gpg found");
    assert!(!info.version.is_empty());
    let keys = service.gpg_keys().unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].fingerprint, gpg.fingerprint);
    assert_eq!(
        keys[0].user_ids,
        vec!["Ada Lovelace <ada@example.com>".to_owned()]
    );
}

#[test]
fn a_missing_key_is_refused_in_plain_words_and_nothing_is_committed() {
    let gpg = need_gpg!("Ada Lovelace <ada@example.com>");
    let mut w = World::new();
    w.gnupg_home = Some(gpg.home.clone());
    w.config("commit.gpgsign", "true");
    w.config("user.signingkey", "0000000000000000");
    let before = w.head();
    let repo = w.repo(None);
    let err = w
        .commit(&repo, "a.txt", "a\n", "never")
        .unwrap_err()
        .to_string();
    assert!(
        err.starts_with("gpg did not sign the commit with the key 0000000000000000"),
        "{err}"
    );
    assert_eq!(w.head(), before);
}

#[test]
fn without_gpg_gpg_is_off_and_ssh_still_signs() {
    let w = World::new();
    let mut env = w.env();
    env.gpg_search = Vec::new();
    // No gpg anywhere: the settings page says so.
    let service = rpt_sign::Service::new(env.clone());
    assert_eq!(service.capabilities().unwrap().gpg, None);
    assert_eq!(service.gpg_keys().unwrap(), Vec::new());

    // A commit that should be signed with GPG is refused with what to do.
    w.config("commit.gpgsign", "true");
    let repo = tk_git::Repo::open_repository(w.dir(), &env.options)
        .unwrap()
        .unwrap()
        .with_signing(rpt_sign::signing(env.clone(), None));
    let before = w.head();
    let err = w
        .commit(&repo, "a.txt", "a\n", "never")
        .unwrap_err()
        .to_string();
    assert!(err.contains("no gpg program was found"), "{err}");
    assert!(err.contains("SSH"), "{err}");
    assert_eq!(w.head(), before);
    // A gpg.program that does not exist is the same.
    w.config("gpg.program", "/nonexistent/gpg");
    let err = w
        .commit(&repo, "a.txt", "a\n", "never")
        .unwrap_err()
        .to_string();
    assert!(err.contains("no gpg program was found"), "{err}");

    // SSH signs all the same.
    let key = w.ssh_key("id_ed25519", "", "ada@example.com");
    w.config("gpg.format", "ssh");
    w.config("user.signingkey", key.to_str().unwrap());
    w.allow(&[("ada@example.com", &w.public_key(&key))]);
    let oid = w.commit(&repo, "a.txt", "a\n", "ssh").unwrap();
    assert!(w.git_try(&["verify-commit", &oid]).0);
}
