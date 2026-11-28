// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! D-7: no key material and no passphrase in logs or error texts. Every error and every debug
//! form the signing code produces is searched for the passphrase and for pieces of the private
//! key; so are all files of the repository and the home after signing (the key file aside).

mod common;

use common::*;
use rpt_app::signing::{AllowedSigner, SigningFormat, SigningService as _};

const PASSPHRASE: &str = "Tr0ub4dor&3-very-secret";

/// Pieces of the private key: of its file's body (those not also in the public key, which the
/// file carries in the clear) and of the Ed25519 secret itself (hex).
fn key_pieces(key: &std::path::Path) -> Vec<String> {
    let text = std::fs::read_to_string(key).unwrap();
    let mut public = key.as_os_str().to_owned();
    public.push(".pub");
    let public = std::fs::read_to_string(public).unwrap();
    let body: String = text.lines().filter(|l| !l.starts_with("-----")).collect();
    let mut pieces: Vec<String> = body
        .as_bytes()
        .chunks(12)
        .filter(|c| c.len() == 12)
        .map(|c| String::from_utf8(c.to_vec()).unwrap())
        .filter(|p| !public.contains(p.as_str()))
        .collect();
    let private = ssh_key::PrivateKey::from_openssh(&text)
        .unwrap()
        .decrypt(PASSPHRASE)
        .unwrap();
    let seed = private.key_data().ed25519().unwrap().private.to_bytes();
    let hex: String = seed.iter().map(|b| format!("{b:02x}")).collect();
    pieces.extend(
        hex.as_bytes()
            .chunks(12)
            .filter(|c| c.len() == 12)
            .map(|c| String::from_utf8(c.to_vec()).unwrap()),
    );
    pieces
}

fn assert_clean(what: &str, text: &str, pieces: &[String]) {
    assert!(
        !text.contains(PASSPHRASE),
        "{what} shows the passphrase: {text}"
    );
    for p in pieces {
        assert!(
            !text.contains(p.as_str()),
            "{what} shows a piece of the private key: {text}"
        );
    }
}

#[test]
fn errors_and_files_carry_no_secret() {
    let w = World::new();
    let key = w.ssh_key("id_ed25519", PASSPHRASE, "ada@example.com");
    let pieces = key_pieces(&key);
    w.config("gpg.format", "ssh");
    w.config("user.signingkey", key.to_str().unwrap());
    w.config("commit.gpgsign", "true");
    w.allow(&[("ada@example.com", &w.public_key(&key))]);
    let fp = ssh_key::PublicKey::from_openssh(&w.public_key(&key))
        .unwrap()
        .fingerprint(ssh_key::HashAlg::Sha256)
        .to_string();
    let slot = rpt_sign::passphrase_slot(&fp);
    let mut texts: Vec<(String, String)> = Vec::new();
    let repo = w.repo(None);

    // Locked key (no passphrase yet).
    let e = w.commit(&repo, "a.txt", "a\n", "x").unwrap_err();
    texts.push(("locked".into(), format!("{e} {e:?}")));
    // A wrong passphrase in the keychain: the message does not repeat what is stored.
    let wrong = format!("{PASSPHRASE}-wrong");
    tk_secrets::SecretStore::set(&*w.secrets, &slot, &wrong).unwrap();
    let e = w.commit(&repo, "a.txt", "a\n", "x").unwrap_err();
    let text = format!("{e} {e:?}");
    assert!(!text.contains(&wrong), "{text}");
    texts.push(("wrong passphrase".into(), text));
    // A profile pointing at a key that is not there; a profile pointing at the key's path.
    let missing = w.repo(Some(profile(SigningFormat::Ssh, "SHA256:missing", true)));
    let e = w.commit(&missing, "a.txt", "a\n", "x").unwrap_err();
    texts.push(("missing key".into(), format!("{e} {e:?}")));
    // A key file that is not a key.
    std::fs::write(
        w.home.join(".ssh/broken"),
        "-----BEGIN OPENSSH PRIVATE KEY-----\nnope\n",
    )
    .unwrap();
    w.config(
        "user.signingkey",
        w.home.join(".ssh/broken").to_str().unwrap(),
    );
    let e = w.commit(&repo, "a.txt", "a\n", "x").unwrap_err();
    texts.push(("broken key".into(), format!("{e} {e:?}")));
    w.config("user.signingkey", key.to_str().unwrap());

    // The right one: signs.
    tk_secrets::SecretStore::set(&*w.secrets, &slot, PASSPHRASE).unwrap();
    let oid = w.commit(&repo, "a.txt", "a\n", "signed").unwrap();
    assert!(w.git_try(&["verify-commit", &oid]).0);

    // The settings page's answers and errors, and the debug form of the environment.
    let service = rpt_sign::Service::new(w.env());
    texts.push((
        "signers".into(),
        format!("{:?}", service.allowed_signers().unwrap()),
    ));
    let e = service
        .allow_signer(&AllowedSigner {
            principal: "ada@example.com".into(),
            public_key: std::fs::read_to_string(&key).unwrap(),
        })
        .unwrap_err();
    texts.push(("private key as signer".into(), format!("{e} {e:?}")));
    texts.push(("env".into(), format!("{:?} {service:?}", w.env())));
    texts.push((
        "verify".into(),
        format!("{:?}", repo.verify(&[oid]).unwrap()),
    ));

    for (what, text) in &texts {
        assert_clean(what, text, &pieces);
    }

    // No file of the repository or the home holds the passphrase (the keychain does).
    for (path, bytes) in files(w.dir()).into_iter().chain(files(&w.home)) {
        if path == key {
            continue;
        }
        assert!(
            !contains(&bytes, PASSPHRASE.as_bytes()),
            "{} holds the passphrase",
            path.display()
        );
    }
}

#[test]
fn gpg_errors_carry_no_secret() {
    let Some(gpg) = Gpg::new("Ada Lovelace <ada@example.com>") else {
        eprintln!("skipped: no gpg installed");
        return;
    };
    let mut w = World::new();
    w.gnupg_home = Some(gpg.home.clone());
    w.config("commit.gpgsign", "true");
    w.config("user.signingkey", "nobody@example.com");
    let repo = w.repo(None);
    let e = w
        .commit(&repo, "a.txt", "a\n", "x")
        .unwrap_err()
        .to_string();
    // gpg's own words, without its status lines.
    assert!(!e.contains("[GNUPG:]"), "{e}");
    let secret = gpg.run(&[
        "--batch",
        "--pinentry-mode",
        "loopback",
        "--passphrase",
        "",
        "--armor",
        "--export-secret-keys",
        &gpg.fingerprint,
    ]);
    let body: String = secret
        .lines()
        .filter(|l| !l.starts_with("-----") && !l.is_empty())
        .collect();
    for piece in body.as_bytes().chunks(12).filter(|c| c.len() == 12) {
        assert!(!e.contains(std::str::from_utf8(piece).unwrap()), "{e}");
    }
}
