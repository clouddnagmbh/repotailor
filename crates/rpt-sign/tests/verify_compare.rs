// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! D-3: `verify` gives the states of `git log --format=%G?` for commits signed by real `git`
//! (SSH and GPG): good (`G`), untrusted (`U`), bad (`B`), unknown key (`E`).

mod common;

use common::*;
use tk_git_types::signing::{GitSignatureKind, GitSignatureState};

/// The state RepoTailor reports for git's `%G?` letter.
fn expected(letter: &str) -> GitSignatureState {
    match letter {
        "G" => GitSignatureState::Good,
        "U" => GitSignatureState::Untrusted,
        "B" => GitSignatureState::Bad,
        "E" => GitSignatureState::UnknownKey,
        "X" | "Y" | "R" => GitSignatureState::Expired,
        "N" => GitSignatureState::Unsigned,
        other => panic!("unexpected %G? {other}"),
    }
}

/// A commit like `oid` with another message but its signature (what a forger would try).
fn forged(w: &World, oid: &str) -> String {
    let raw = w.git(&["cat-file", "commit", oid]);
    let (head, msg) = raw.split_once("\n\n").unwrap();
    hash_commit(w, &format!("{head}\n\nforged {msg}"))
}

fn git_commit(w: &World, file: &str, message: &str) -> String {
    w.write(file, message);
    w.git(&["add", file]);
    w.git(&["commit", "-q", "-S", "-m", message]);
    w.head()
}

#[test]
fn ssh_good_untrusted_and_bad_as_git_says() {
    let w = World::new();
    let trusted = w.ssh_key("trusted", "", "ada@example.com");
    let stranger = w.ssh_key("stranger", "", "eve@example.com");
    w.config("gpg.format", "ssh");
    w.allow(&[("ada@example.com", &w.public_key(&trusted))]);

    w.config("user.signingkey", trusted.to_str().unwrap());
    let good = git_commit(&w, "a.txt", "by ada");
    w.config("user.signingkey", stranger.to_str().unwrap());
    let untrusted = git_commit(&w, "b.txt", "by eve");
    let bad = forged(&w, &good);
    let unsigned = w
        .git(&["rev-list", "--max-parents=0", "HEAD"])
        .trim()
        .to_owned();

    let repo = w.repo(None);
    let oids = [
        good.clone(),
        untrusted.clone(),
        bad.clone(),
        unsigned.clone(),
    ];
    let checks = repo.verify(&oids).unwrap();
    for (oid, check) in oids.iter().zip(&checks) {
        let letter = w.git_state(oid);
        assert_eq!(check.state, expected(&letter), "{oid}: git says {letter}");
    }
    assert_eq!(
        checks.iter().map(|c| c.state).collect::<Vec<_>>(),
        vec![
            GitSignatureState::Good,
            GitSignatureState::Untrusted,
            GitSignatureState::Bad,
            GitSignatureState::Unsigned,
        ]
    );
    assert_eq!(checks[0].kind, Some(GitSignatureKind::Ssh));
    assert_eq!(checks[0].signer.as_deref(), Some("ada@example.com"));
    // The fingerprints git reports (%GK).
    assert_eq!(
        checks[0].key.as_deref(),
        Some(w.git(&["log", "-1", "--format=%GK", &good]).trim())
    );
    assert_eq!(
        checks[1].key.as_deref(),
        Some(w.git(&["log", "-1", "--format=%GK", &untrusted]).trim())
    );
    assert_eq!(checks[1].signer, None);

    // A namespace other than `git` is bad, as for `ssh-keygen -Y verify -n git`.
    let raw = w.git(&["cat-file", "commit", &good]);
    let mut cmd = std::process::Command::new("ssh-keygen");
    cmd.args(["-q", "-Y", "sign", "-n", "file", "-f"])
        .arg(&trusted);
    let other = pipe(cmd, payload(&raw).as_bytes());
    let (head, msg) = payload(&raw)
        .split_once("\n\n")
        .map(|(h, m)| (h.to_owned(), m.to_owned()))
        .unwrap();
    let folded = other.trim_end().replace('\n', "\n ");
    let wrong_ns = hash_commit(&w, &format!("{head}\ngpgsig {folded}\n\n{msg}"));
    assert_eq!(w.git_state(&wrong_ns), "B");
    assert_eq!(
        repo.verify(&[wrong_ns]).unwrap()[0].state,
        GitSignatureState::Bad
    );
}

#[test]
fn an_allowed_signer_outside_its_validity_is_untrusted_as_git_says() {
    let w = World::new();
    let key = w.ssh_key("old", "", "ada@example.com");
    w.config("gpg.format", "ssh");
    w.config("user.signingkey", key.to_str().unwrap());
    let file = w.allow(&[]);
    std::fs::write(
        &file,
        format!(
            "ada@example.com valid-before=\"20200101\" {}\n",
            w.public_key(&key)
        ),
    )
    .unwrap();
    let oid = git_commit(&w, "a.txt", "expired trust");
    let letter = w.git_state(&oid);
    let check = &w.repo(None).verify(&[oid]).unwrap()[0];
    assert_eq!(check.state, expected(&letter), "git says {letter}");
}

#[test]
fn gpg_good_untrusted_bad_and_unknown_key_as_git_says() {
    let Some(mine) = Gpg::new("Ada Lovelace <ada@example.com>") else {
        eprintln!("skipped: no gpg installed");
        return;
    };
    let known = Gpg::new("Bob <bob@example.com>").unwrap();
    let unknown = Gpg::new("Eve <eve@example.com>").unwrap();
    // Bob's public key is in Ada's keyring without trust; Eve's is not there at all.
    mine.import(&known.export());

    let mut w = World::new();
    w.config("gpg.program", mine.program.to_str().unwrap());
    let sign_as = |w: &mut World, g: &Gpg, file: &str| {
        w.gnupg_home = Some(g.home.clone());
        w.config("user.signingkey", &g.fingerprint);
        git_commit(w, file, file)
    };
    let good = sign_as(&mut w, &mine, "a.txt");
    let untrusted = sign_as(&mut w, &known, "b.txt");
    let unknown_key = sign_as(&mut w, &unknown, "c.txt");
    w.gnupg_home = Some(mine.home.clone());
    let bad = forged(&w, &good);

    let repo = w.repo(None);
    let oids = [good.clone(), untrusted, unknown_key.clone(), bad];
    let checks = repo.verify(&oids).unwrap();
    for (oid, check) in oids.iter().zip(&checks) {
        let letter = w.git_state(oid);
        assert_eq!(check.state, expected(&letter), "{oid}: git says {letter}");
        assert_eq!(check.kind, Some(GitSignatureKind::Gpg));
    }
    assert_eq!(
        checks.iter().map(|c| c.state).collect::<Vec<_>>(),
        vec![
            GitSignatureState::Good,
            GitSignatureState::Untrusted,
            GitSignatureState::UnknownKey,
            GitSignatureState::Bad,
        ]
    );
    assert_eq!(
        checks[0].signer.as_deref(),
        Some("Ada Lovelace <ada@example.com>")
    );
    assert_eq!(checks[0].key.as_deref(), Some(mine.fingerprint.as_str()));
    // Unknown key: git's %GK is the long key id.
    assert_eq!(
        checks[2].key.as_deref(),
        Some(w.git(&["log", "-1", "--format=%GK", &unknown_key]).trim())
    );

    // Without gpg nothing can check a GPG signature: `unverified`, never a guess.
    let mut env = w.env();
    env.gpg_search = Vec::new();
    w.git(&["config", "--unset", "gpg.program"]);
    let plain = tk_git::Repo::open_repository(w.dir(), &env.options)
        .unwrap()
        .unwrap()
        .with_signing(rpt_sign::signing(env, None));
    assert_eq!(
        plain.verify(&[good]).unwrap()[0].state,
        GitSignatureState::Unverified
    );
}

#[test]
fn ssh_key_types_other_than_ed25519_are_not_checked_never_guessed() {
    // ECDSA and RSA signatures are checked only for Ed25519 in RepoTailor (the ECDSA and RSA
    // crates carry open advisories): `unverified`, where git says G or U.
    let w = World::new();
    let path = w.home.join(".ssh/id_ecdsa");
    let out = std::process::Command::new("ssh-keygen")
        .args(["-q", "-t", "ecdsa", "-N", "", "-C", "ada@example.com", "-f"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(out.status.success());
    w.config("gpg.format", "ssh");
    w.config("user.signingkey", path.to_str().unwrap());
    w.allow(&[("ada@example.com", &w.public_key(&path))]);
    let oid = git_commit(&w, "a.txt", "ecdsa");
    assert_eq!(w.git_state(&oid), "G");
    let check = &w.repo(None).verify(&[oid]).unwrap()[0];
    assert_eq!(check.state, GitSignatureState::Unverified);
    assert!(check.key.as_deref().unwrap().starts_with("SHA256:"));

    // Signing in the app with that key file says how to sign with it instead.
    w.config("commit.gpgsign", "true");
    let repo = w.repo(None);
    let err = w
        .commit(&repo, "b.txt", "b\n", "never")
        .unwrap_err()
        .to_string();
    assert!(err.contains("SSH agent"), "{err}");
}
