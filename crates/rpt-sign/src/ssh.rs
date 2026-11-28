// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! SSH signatures of commits (SSHSIG, namespace `git`, SHA-512), byte for byte what `ssh-keygen
//! -Y sign -n git` writes, and their check as `git verify-commit` does it.
//!
//! The key (`user.signingkey` or the profile's fingerprint) may be:
//! - a fingerprint `SHA256:…` (profiles): the agent's key with it, else the key file in `~/.ssh`;
//! - a public key, `key::ssh-ed25519 AAAA…` or `ssh-ed25519 AAAA…`: the agent's key, else a key
//!   file in `~/.ssh` with that public half;
//! - a path (`~/.ssh/id_ed25519` or its `.pub`): the agent when it holds that key, else the file.
//!
//! An encrypted key file is opened with the passphrase from the keychain; without one the commit
//! is refused with what to do. Errors name the key by its fingerprint, never by its contents.

use std::path::{Path, PathBuf};

use ssh_key::public::KeyData;
use ssh_key::{HashAlg, LineEnding, PrivateKey, PublicKey, SshSig};
use tk_git_types::GitError;
use tk_git_types::signing::{GitSignatureCheck, GitSignatureKind, GitSignatureState};

use crate::allowed::{self, Entry};
use crate::{SignEnv, agent, passphrase_slot};

/// The namespace Git signs commits in.
pub const NAMESPACE: &str = "git";

/// The first line of an OpenSSH private key file (split so secret scanners do not take this
/// source for a key).
const PRIVATE_KEY_ARMOR: &str = concat!("-----BEGIN OPENSSH ", "PRIVATE KEY-----");

/// What the configuration or the profile names.
#[derive(Debug, Clone)]
enum Spec {
    Fingerprint(String),
    Public(PublicKey),
    File(PathBuf),
}

fn spec(env: &SignEnv, key: &str, workdir: &Path) -> Result<Spec, GitError> {
    let key = key.trim();
    if key.starts_with("SHA256:") {
        return Ok(Spec::Fingerprint(key.to_owned()));
    }
    let literal = key.strip_prefix("key::").or_else(|| {
        (key.starts_with("ssh-") || key.starts_with("ecdsa-") || key.starts_with("sk-"))
            .then_some(key)
    });
    if let Some(text) = literal {
        return PublicKey::from_openssh(text.trim())
            .map(Spec::Public)
            .map_err(|_| {
                GitError::failed("user.signingkey holds a public key that cannot be read.")
            });
    }
    Ok(Spec::File(env.expand(key, workdir)))
}

fn fingerprint(key: &KeyData) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

/// Key files in `~/.ssh` (private files whose public half is readable without the passphrase).
fn key_files(env: &SignEnv) -> Vec<(PathBuf, PrivateKey)> {
    let dir = env.home.join(".ssh");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<(PathBuf, PrivateKey)> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_none_or(|x| x != "pub"))
        .filter_map(|p| {
            let meta = std::fs::metadata(&p).ok()?;
            if meta.len() > 64 * 1024 {
                return None;
            }
            let text = std::fs::read_to_string(&p).ok()?;
            if !text.trim_start().starts_with(PRIVATE_KEY_ARMOR) {
                return None;
            }
            Some((p, PrivateKey::from_openssh(&text).ok()?))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The public key and, when found, its private key file.
fn resolve(env: &SignEnv, spec: Spec) -> Result<(KeyData, Option<PrivateKey>), GitError> {
    match spec {
        Spec::File(path) => {
            let text = std::fs::read_to_string(&path).map_err(|e| {
                GitError::failed(format!(
                    "Cannot read the SSH signing key {}: {e}",
                    path.display()
                ))
            })?;
            if text.trim_start().starts_with(PRIVATE_KEY_ARMOR) {
                let private = PrivateKey::from_openssh(&text).map_err(|_| {
                    GitError::failed(format!(
                        "{} is not an SSH key RepoTailor can sign with (Ed25519 in the OpenSSH format; other keys sign through the SSH agent).",
                        path.display()
                    ))
                })?;
                return Ok((private.public_key().key_data().clone(), Some(private)));
            }
            let public = PublicKey::from_openssh(text.trim())
                .map_err(|_| GitError::failed(format!("{} is not an SSH key.", path.display())))?;
            // A `.pub` file: its private sibling, if there is one.
            let private = path
                .to_str()
                .and_then(|s| s.strip_suffix(".pub"))
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|t| PrivateKey::from_openssh(t).ok())
                .filter(|k| k.public_key().key_data() == public.key_data());
            Ok((public.key_data().clone(), private))
        }
        Spec::Public(public) => {
            let private = key_files(env)
                .into_iter()
                .find(|(_, k)| k.public_key().key_data() == public.key_data())
                .map(|(_, k)| k);
            Ok((public.key_data().clone(), private))
        }
        Spec::Fingerprint(fp) => {
            if let Some((_, k)) = key_files(env)
                .into_iter()
                .find(|(_, k)| fingerprint(k.public_key().key_data()) == fp)
            {
                return Ok((k.public_key().key_data().clone(), Some(k)));
            }
            if let Some(path) = &env.agent
                && let Ok(keys) = agent::identities(path)
                && let Some(k) = keys.into_iter().find(|k| fingerprint(k) == fp)
            {
                return Ok((k, None));
            }
            Err(GitError::failed(format!(
                "The SSH signing key {fp} is neither in the SSH agent nor in ~/.ssh. Add it to \
                 the agent (ssh-add) or choose another key in the profile."
            )))
        }
    }
}

/// Signs `payload` (the commit without `gpgsig`) and answers the armor `git` stores.
pub fn sign(
    env: &SignEnv,
    key: Option<&str>,
    workdir: &Path,
    payload: &[u8],
) -> Result<String, GitError> {
    let key = key.ok_or_else(|| {
        GitError::failed(
            "This commit should be signed with SSH, but no key is set: choose a signing key in \
             the profile, or set user.signingkey.",
        )
    })?;
    let (public, private) = resolve(env, spec(env, key, workdir)?)?;
    let fp = fingerprint(&public);
    let failed =
        |e: ssh_key::Error| GitError::failed(format!("Cannot sign with the SSH key {fp}: {e}"));

    // The agent first: the private key never enters the app.
    if let Some(path) = &env.agent
        && let Ok(keys) = agent::identities(path)
        && keys.contains(&public)
    {
        let data = SshSig::signed_data(NAMESPACE, HashAlg::Sha512, payload).map_err(failed)?;
        let signature = agent::sign(path, &public, &data)
            .map_err(|e| GitError::failed(format!("Cannot sign with the SSH key {fp}: {e}")))?;
        let sig = SshSig::new(public, NAMESPACE, HashAlg::Sha512, signature).map_err(failed)?;
        return sig.to_pem(LineEnding::LF).map_err(failed);
    }

    let private = private.ok_or_else(|| {
        GitError::failed(format!(
            "The SSH signing key {fp} is not in the SSH agent and its private key file was not \
             found. Add it to the agent (ssh-add) or point user.signingkey at the key file."
        ))
    })?;
    let private = if private.is_encrypted() {
        let passphrase = env
            .secrets
            .get(&passphrase_slot(&fp))
            .map_err(|e| GitError::failed(format!("Cannot read the keychain: {e}")))?
            .ok_or_else(|| {
                GitError::failed(format!(
                    "The SSH key {fp} is protected by a passphrase. Enter it once in Settings › \
                     SSH (RepoTailor keeps it in the keychain), or add the key to the SSH agent."
                ))
            })?;
        private.decrypt(passphrase.as_bytes()).map_err(|_| {
            GitError::failed(format!(
                "The passphrase kept in the keychain does not open the SSH key {fp}. Enter it \
                 again in Settings › SSH."
            ))
        })?
    } else {
        private
    };
    let sig = private
        .sign(NAMESPACE, HashAlg::Sha512, payload)
        .map_err(|e| match e {
            ssh_key::Error::AlgorithmUnknown | ssh_key::Error::AlgorithmUnsupported { .. } => GitError::failed(format!(
                "The SSH key {fp} can only sign through the SSH agent here (add it with ssh-add), \
                 or use an Ed25519 key."
            )),
            other => failed(other),
        })?;
    sig.to_pem(LineEnding::LF).map_err(failed)
}

/// The committer date of a commit payload (Unix seconds), what `git` checks validity against.
pub fn committer_time(payload: &[u8]) -> Option<i64> {
    let header_end = payload
        .windows(2)
        .position(|w| w == b"\n\n")
        .unwrap_or(payload.len());
    let header = std::str::from_utf8(&payload[..header_end]).ok()?;
    let line = header.lines().find(|l| l.starts_with("committer "))?;
    let mut parts = line.rsplitn(3, ' ');
    let _tz = parts.next()?;
    parts.next()?.parse().ok()
}

/// What `git verify-commit` says about an SSH signature, read from the allowed signers `file`:
/// valid and its key trusted there → `good` (signer: the principals); valid, key not there →
/// `untrusted`; not valid → `bad`.
pub fn verify(oid: &str, payload: &[u8], armor: &str, file: &Path) -> GitSignatureCheck {
    let mut check = GitSignatureCheck {
        oid: oid.to_owned(),
        state: GitSignatureState::Bad,
        kind: Some(GitSignatureKind::Ssh),
        signer: None,
        key: None,
    };
    let Ok(sig) = SshSig::from_pem(armor.trim_end()) else {
        return check;
    };
    check.key = Some(fingerprint(sig.public_key()));
    // Only Ed25519 is checked in Rust here (see Cargo.toml): other key types are "not checked",
    // never guessed to be bad.
    if !matches!(sig.public_key(), KeyData::Ed25519(_)) {
        check.state = GitSignatureState::Unverified;
        return check;
    }
    let public = PublicKey::new(sig.public_key().clone(), "");
    if public.verify(NAMESPACE, payload, &sig).is_err() {
        return check;
    }
    let time = committer_time(payload);
    let entries: Vec<Entry> = std::fs::read_to_string(file)
        .map(|t| allowed::parse(&t))
        .unwrap_or_default();
    match entries
        .iter()
        .find(|e| e.trusts(sig.public_key(), NAMESPACE, time))
    {
        Some(e) => {
            check.state = GitSignatureState::Good;
            check.signer = Some(e.principals.clone());
        }
        None => check.state = GitSignatureState::Untrusted,
    }
    check
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn committer_time_from_the_payload() {
        let p = b"tree 1\nauthor A <a> 5 +0000\ncommitter Ada L <a@b> 1700000000 +0100\n\nmsg\ncommitter x 9 +0000\n";
        assert_eq!(committer_time(p), Some(1_700_000_000));
        assert_eq!(committer_time(b"tree 1\n\nmsg"), None);
    }
}
