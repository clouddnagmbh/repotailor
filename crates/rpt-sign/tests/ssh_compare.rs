// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! D-1: an SSH signature (`ssh-ed25519`, SSHSIG) of a commit the app writes passes real `git
//! verify-commit` with `gpg.ssh.allowedSignersFile`, and is byte for byte what `ssh-keygen -Y
//! sign -n git` makes of the same payload. Keys from a key file (with and without passphrase,
//! the passphrase from the keychain) and from the SSH agent.

mod common;

use std::process::Command;

use common::*;
use rpt_app::signing::SigningFormat;

fn ssh_setup(w: &World, key: &std::path::Path) {
    w.config("gpg.format", "ssh");
    w.config("user.signingkey", key.to_str().unwrap());
    w.config("commit.gpgsign", "true");
    w.allow(&[("ada@example.com", &w.public_key(key))]);
}

#[test]
fn a_commit_signed_with_a_key_file_passes_git_verify_commit() {
    let w = World::new();
    let key = w.ssh_key("id_ed25519", "", "ada@example.com");
    ssh_setup(&w, &key);
    let repo = w.repo(None);
    let oid = w
        .commit(&repo, "notes.txt", "a\n", "signed in the app")
        .unwrap();

    let (ok, out) = w.git_try(&["verify-commit", "-v", &oid]);
    assert!(ok, "git verify-commit failed: {out}");
    assert!(
        out.contains("Good \"git\" signature for ada@example.com"),
        "{out}"
    );
    assert_eq!(w.git_state(&oid), "G");

    // Byte for byte what ssh-keygen signs (Ed25519 signatures are deterministic).
    let raw = w.git(&["cat-file", "commit", &oid]);
    let mut cmd = Command::new("ssh-keygen");
    cmd.args(["-q", "-Y", "sign", "-n", "git", "-f"]).arg(&key);
    let expected = pipe(cmd, payload(&raw).as_bytes());
    assert_eq!(armor(&raw).unwrap(), expected);

    // And RepoTailor reads it back as git does.
    let checks = repo.verify(std::slice::from_ref(&oid)).unwrap();
    assert_eq!(
        checks[0].state,
        tk_git_types::signing::GitSignatureState::Good
    );
    assert_eq!(checks[0].signer.as_deref(), Some("ada@example.com"));
    assert!(checks[0].key.as_deref().unwrap().starts_with("SHA256:"));
}

#[test]
fn a_public_key_file_or_literal_signs_through_the_matching_private_key() {
    let w = World::new();
    let key = w.ssh_key("id_ed25519", "", "ada@example.com");
    ssh_setup(&w, &key);
    // `user.signingkey` names the .pub file (as GitHub's guide does).
    w.config("user.signingkey", &format!("{}.pub", key.display()));
    let repo = w.repo(None);
    let oid = w.commit(&repo, "a.txt", "a\n", "pub file").unwrap();
    assert!(w.git_try(&["verify-commit", &oid]).0);
    // ... or the key itself, `key::ssh-ed25519 AAAA…`.
    w.config("user.signingkey", &format!("key::{}", w.public_key(&key)));
    let repo = w.repo(None);
    let oid = w.commit(&repo, "b.txt", "b\n", "literal").unwrap();
    assert!(w.git_try(&["verify-commit", &oid]).0);
}

#[test]
fn an_encrypted_key_is_opened_with_the_passphrase_from_the_keychain() {
    let w = World::new();
    let key = w.ssh_key("id_ed25519", "correct horse", "ada@example.com");
    ssh_setup(&w, &key);
    let before = w.head();

    // No passphrase in the keychain: refused in plain words, nothing is committed.
    let repo = w.repo(None);
    let err = w
        .commit(&repo, "a.txt", "a\n", "locked")
        .unwrap_err()
        .to_string();
    assert!(err.contains("protected by a passphrase"), "{err}");
    assert!(err.contains("SHA256:"), "{err}");
    assert_eq!(w.head(), before);

    let fp = ssh_key::PublicKey::from_openssh(&w.public_key(&key))
        .unwrap()
        .fingerprint(ssh_key::HashAlg::Sha256)
        .to_string();
    tk_secrets::SecretStore::set(
        &*w.secrets,
        &rpt_sign::passphrase_slot(&fp),
        "correct horse",
    )
    .unwrap();
    let oid = w.commit(&repo, "a.txt", "a\n", "unlocked").unwrap();
    let (ok, out) = w.git_try(&["verify-commit", &oid]);
    assert!(ok, "{out}");
}

#[cfg(unix)]
#[test]
fn the_agent_signs_and_the_private_key_stays_in_it() {
    let w = World::new();
    let key = w.ssh_key("agent_key", "", "ada@example.com");
    let private = ssh_key::PrivateKey::read_openssh_file(&key).unwrap();
    let public = w.public_key(&key);
    // The key file is gone: only the agent can sign.
    std::fs::remove_file(&key).unwrap();
    let mut w = w;
    w.agent = Some(agent(w.tmp.path(), vec![private]));
    w.config("gpg.format", "ssh");
    w.config("user.signingkey", &format!("key::{public}"));
    w.config("commit.gpgsign", "true");
    w.allow(&[("ada@example.com", &public)]);
    let repo = w.repo(None);
    let oid = w.commit(&repo, "a.txt", "a\n", "by the agent").unwrap();
    let (ok, out) = w.git_try(&["verify-commit", &oid]);
    assert!(ok, "{out}");

    // The profile names the key by its fingerprint only.
    let fp = ssh_key::PublicKey::from_openssh(&public)
        .unwrap()
        .fingerprint(ssh_key::HashAlg::Sha256)
        .to_string();
    w.git(&["config", "--unset", "user.signingkey"]);
    w.git(&["config", "--unset", "commit.gpgsign"]);
    let repo = w.repo(Some(profile(SigningFormat::Ssh, &fp, true)));
    let oid = w.commit(&repo, "b.txt", "b\n", "profile, agent").unwrap();
    assert!(w.git_try(&["verify-commit", &oid]).0);
}

#[test]
fn the_profile_chooses_the_key_by_fingerprint() {
    let w = World::new();
    let key = w.ssh_key("work", "", "ada@work.example");
    w.allow(&[("ada@example.com", &w.public_key(&key))]);
    let fp = ssh_key::PublicKey::from_openssh(&w.public_key(&key))
        .unwrap()
        .fingerprint(ssh_key::HashAlg::Sha256)
        .to_string();
    // No signing in the Git configuration at all: the profile asks for it.
    let repo = w.repo(Some(profile(SigningFormat::Ssh, &fp, true)));
    let oid = w.commit(&repo, "a.txt", "a\n", "profile").unwrap();
    let (ok, out) = w.git_try(&["verify-commit", &oid]);
    assert!(ok, "{out}");

    // An unknown fingerprint is refused, nothing is committed.
    let before = w.head();
    let repo = w.repo(Some(profile(SigningFormat::Ssh, "SHA256:nope", true)));
    let err = w
        .commit(&repo, "b.txt", "b\n", "never")
        .unwrap_err()
        .to_string();
    assert!(err.contains("SHA256:nope"), "{err}");
    assert_eq!(w.head(), before);
}
