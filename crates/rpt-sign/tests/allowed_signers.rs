// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! D-6: the allowed signers are managed in OpenSSH's own file, the one
//! `gpg.ssh.allowedSignersFile` names (default `~/.ssh/allowed_signers`): what the app adds,
//! `ssh-keygen -Y find-principals` and `git verify-commit` find; what it removes, they no longer
//! trust; each change keeps the previous file as `.bak`; other lines stay byte for byte.

mod common;

use std::process::Command;

use common::*;
use rpt_app::signing::{AllowedSigner, SigningService as _};

#[test]
fn the_default_file_is_in_dot_ssh() {
    let w = World::new();
    let service = rpt_sign::Service::new(w.env());
    let caps = service.capabilities().unwrap();
    assert_eq!(
        caps.allowed_signers_file,
        w.home.join(".ssh/allowed_signers").display().to_string()
    );
    assert_eq!(service.allowed_signers().unwrap(), Vec::new());
    // The global configuration names another one (`~` expanded as git does).
    w.global.lock().unwrap().insert(
        "gpg.ssh.allowedSignersFile".into(),
        "~/trust/signers".into(),
    );
    let caps = service.capabilities().unwrap();
    assert_eq!(
        caps.allowed_signers_file,
        w.home.join("trust/signers").display().to_string()
    );
}

#[test]
fn added_signers_are_found_by_ssh_keygen_and_git() {
    let w = World::new();
    let key = w.ssh_key("id_ed25519", "", "laptop");
    let file = w.home.join(".ssh/allowed_signers");
    let header = "# my signers\n\nbob@example.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFF3l5NTlUeKI4ovvgHnzfjLDNAB43IEVM+cxni1m2+O bob\n";
    std::fs::write(&file, header).unwrap();
    w.config("gpg.ssh.allowedSignersFile", file.to_str().unwrap());
    w.config("gpg.format", "ssh");
    w.config("user.signingkey", key.to_str().unwrap());
    w.write("a.txt", "a\n");
    w.git(&["add", "a.txt"]);
    w.git(&["commit", "-q", "-S", "-m", "signed"]);
    assert_eq!(w.git_state("HEAD"), "U");

    let service = rpt_sign::Service::new(w.env());
    let ada = AllowedSigner {
        principal: "ada@example.com".into(),
        public_key: w.public_key(&key),
    };
    let list = service.allow_signer(&ada).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[1].principal, "ada@example.com");
    // Without the comment: the key itself.
    assert_eq!(
        list[1].public_key,
        w.public_key(&key).rsplit_once(' ').unwrap().0
    );
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.starts_with(header), "{text}");
    assert_eq!(
        std::fs::read_to_string(format!("{}.bak", file.display())).unwrap(),
        header
    );
    // Adding it again changes nothing.
    assert_eq!(service.allow_signer(&ada).unwrap(), list);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);

    // OpenSSH finds the principal, git trusts the signature.
    let raw = w.git(&["cat-file", "commit", "HEAD"]);
    let sig = w.tmp.path().join("sig");
    std::fs::write(&sig, armor(&raw).unwrap()).unwrap();
    let out = Command::new("ssh-keygen")
        .args(["-Y", "find-principals", "-f"])
        .arg(&file)
        .arg("-s")
        .arg(&sig)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "ada@example.com"
    );
    assert_eq!(w.git_state("HEAD"), "G");

    // Removing it: git no longer trusts it, the previous file is the .bak.
    let list = service
        .remove_signer("ada@example.com", &ada.public_key)
        .unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), header);
    assert_eq!(
        std::fs::read_to_string(format!("{}.bak", file.display())).unwrap(),
        text
    );
    assert_eq!(w.git_state("HEAD"), "U");

    // Undo is restoring the .bak (class `Trash`): adding back gives the same file.
    service.allow_signer(&ada).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

#[test]
fn names_with_spaces_are_quoted_and_bad_input_is_refused() {
    let w = World::new();
    let key = w.ssh_key("id_ed25519", "", "laptop");
    let service = rpt_sign::Service::new(w.env());
    let list = service
        .allow_signer(&AllowedSigner {
            principal: "Ada Lovelace".into(),
            public_key: w.public_key(&key),
        })
        .unwrap();
    assert_eq!(list[0].principal, "Ada Lovelace");
    let text = std::fs::read_to_string(w.home.join(".ssh/allowed_signers")).unwrap();
    assert!(
        text.starts_with("\"Ada Lovelace\" namespaces=\"git\" ssh-ed25519 "),
        "{text}"
    );

    let err = service
        .allow_signer(&AllowedSigner {
            principal: "ada@example.com".into(),
            public_key: "not a key".into(),
        })
        .unwrap_err();
    assert!(matches!(err, rpt_app::AppError::Invalid { .. }), "{err:?}");
    let err = service
        .allow_signer(&AllowedSigner {
            principal: " ".into(),
            public_key: w.public_key(&key),
        })
        .unwrap_err();
    assert!(matches!(err, rpt_app::AppError::Invalid { .. }), "{err:?}");
    let err = service
        .remove_signer("nobody@example.com", &w.public_key(&key))
        .unwrap_err();
    assert!(matches!(err, rpt_app::AppError::NotFound { .. }), "{err:?}");
    // Nothing of that touched the file.
    assert_eq!(
        std::fs::read_to_string(w.home.join(".ssh/allowed_signers")).unwrap(),
        text
    );
}
