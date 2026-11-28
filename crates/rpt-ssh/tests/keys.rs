// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! A-8: key management: generate, import, show the fingerprint, delete only through the trash
//! (and restore byte for byte). The fingerprints are compared with `ssh-keygen -l` where OpenSSH
//! is installed.

mod common;

use std::process::Command;

use common::*;
use rpt_app::ssh::{HostKeyDecision, SshKeyKind, SshKeyRequest, SshService as _};
use rpt_ssh::{LocalSsh, passphrase_slot};
use tk_secrets::SecretStore as _;

fn request(name: &str, kind: SshKeyKind, passphrase: Option<&str>) -> SshKeyRequest {
    SshKeyRequest {
        name: name.into(),
        kind,
        comment: format!("{name}@test"),
        passphrase: passphrase.map(str::to_owned),
        remember: passphrase.is_some(),
    }
}

/// `ssh-keygen -l -E sha256 -f <file>`'s fingerprint, if OpenSSH is installed.
fn keygen_fingerprint(path: &std::path::Path) -> Option<String> {
    let out = Command::new("ssh-keygen")
        .args(["-l", "-E", "sha256", "-f"])
        .arg(path)
        .output()
        .ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .nth(1)
            .unwrap_or_default()
            .to_owned()
    })
}

#[test]
fn generate_shows_the_fingerprint_and_refuses_bad_or_taken_names() {
    let user = user(Answer::new(HostKeyDecision::Reject));
    let secrets = user.secrets.clone();
    let ssh = LocalSsh::new(user.env.clone());
    let ed = ssh
        .generate_key(&request("id_work", SshKeyKind::Ed25519, None))
        .unwrap();
    assert_eq!(ed.kind, SshKeyKind::Ed25519);
    assert!(ed.id.starts_with("SHA256:"));
    assert!(!ed.encrypted && !ed.passphrase_saved && !ed.in_agent);
    assert_eq!(ed.comment, "id_work@test");
    assert!(ed.public_key.starts_with("ssh-ed25519 AAAA"));
    let path = user.ssh_dir().join("id_work");
    assert_eq!(ed.path, path.to_string_lossy());
    assert_eq!(
        std::fs::read_to_string(user.ssh_dir().join("id_work.pub")).unwrap(),
        format!("{}\n", ed.public_key)
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    if let Some(fp) = keygen_fingerprint(&path) {
        assert_eq!(fp, ed.id);
    }

    let ec = ssh
        .generate_key(&request("id_ec", SshKeyKind::Ecdsa, Some("pass phrase")))
        .unwrap();
    assert_eq!(ec.kind, SshKeyKind::Ecdsa);
    assert!(ec.encrypted && ec.passphrase_saved);
    assert_eq!(
        secrets.get(&passphrase_slot(&ec.id)).unwrap().as_deref(),
        Some("pass phrase")
    );
    let encrypted = std::fs::read_to_string(user.ssh_dir().join("id_ec")).unwrap();
    assert!(!encrypted.contains("pass phrase"));
    if let Some(fp) = keygen_fingerprint(&user.ssh_dir().join("id_ec.pub")) {
        assert_eq!(fp, ec.id);
    }

    let rsa = ssh
        .generate_key(&request("id_rsa", SshKeyKind::Rsa, None))
        .unwrap();
    assert_eq!(rsa.kind, SshKeyKind::Rsa);
    assert!(rsa.public_key.starts_with("ssh-rsa "));

    let listed: Vec<String> = ssh.keys().unwrap().into_iter().map(|k| k.name).collect();
    assert_eq!(listed, ["id_ec", "id_rsa", "id_work"]);

    for bad in [
        "",
        "../escape",
        "a/b",
        ".hidden",
        "x.pub",
        "known_hosts",
        "config",
    ] {
        assert!(
            ssh.generate_key(&request(bad, SshKeyKind::Ed25519, None))
                .is_err(),
            "{bad:?} was accepted"
        );
    }
    let taken = ssh
        .generate_key(&request("id_work", SshKeyKind::Ed25519, None))
        .unwrap_err();
    assert!(taken.to_string().contains("already exists"), "{taken}");
    assert_eq!(
        ssh.keys()
            .unwrap()
            .iter()
            .find(|k| k.name == "id_work")
            .unwrap()
            .id,
        ed.id
    );
}

#[test]
fn import_copies_the_key_and_refuses_a_second_copy() {
    let user = user(Answer::new(HostKeyDecision::Reject));
    let ssh = LocalSsh::new(user.env.clone());
    let elsewhere = tmp("keys-elsewhere");
    let key = ed25519("from the old laptop");
    let source = write_key(elsewhere.path(), "laptop_key", &key, Some("secret words"));
    std::fs::remove_file(elsewhere.path().join("laptop_key.pub")).unwrap();
    let imported = ssh.import_key(source.to_str().unwrap()).unwrap();
    assert_eq!(imported.name, "laptop_key");
    assert!(imported.encrypted && !imported.passphrase_saved);
    assert_eq!(
        std::fs::read(user.ssh_dir().join("laptop_key")).unwrap(),
        std::fs::read(&source).unwrap()
    );
    assert!(user.ssh_dir().join("laptop_key.pub").exists());
    let again = ssh.import_key(source.to_str().unwrap()).unwrap_err();
    assert!(again.to_string().contains("already"), "{again}");
    let not_a_key = elsewhere.path().join("notes.txt");
    std::fs::write(&not_a_key, "hello").unwrap();
    assert!(ssh.import_key(not_a_key.to_str().unwrap()).is_err());
}

#[test]
fn delete_goes_through_the_trash_and_restore_brings_the_bytes_back() {
    let user = user(Answer::new(HostKeyDecision::Reject));
    let ssh = LocalSsh::new(user.env.clone());
    let key = ssh
        .generate_key(&request("id_gone", SshKeyKind::Ed25519, None))
        .unwrap();
    let private = std::fs::read(user.ssh_dir().join("id_gone")).unwrap();
    let public = std::fs::read(user.ssh_dir().join("id_gone.pub")).unwrap();
    ssh.delete_key(&key.id).unwrap();
    assert!(!user.ssh_dir().join("id_gone").exists());
    assert!(!user.ssh_dir().join("id_gone.pub").exists());
    assert!(ssh.keys().unwrap().is_empty());
    let trash = user.env.config_dir.join("trash/ssh-keys");
    assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 1);
    assert!(ssh.delete_key(&key.id).is_err());

    // A new file with the same name blocks the restore; nothing is overwritten.
    std::fs::write(user.ssh_dir().join("id_gone"), "mine").unwrap();
    assert!(ssh.restore_key(&key.id).is_err());
    std::fs::remove_file(user.ssh_dir().join("id_gone")).unwrap();

    let back = ssh.restore_key(&key.id).unwrap();
    assert_eq!(back, key);
    assert_eq!(
        std::fs::read(user.ssh_dir().join("id_gone")).unwrap(),
        private
    );
    assert_eq!(
        std::fs::read(user.ssh_dir().join("id_gone.pub")).unwrap(),
        public
    );
    assert!(ssh.restore_key(&key.id).is_err());
    assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 0);
}
