// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Signing commits and checking signatures (wave 1, strand D). Interface only.
//!
//! The kit hands every commit writer to a `CommitSigner` and `GitApi.verify` to a
//! `SignatureVerifier` (`tk_git::sign::Signing`, `Repo::with_signing`); strand D implements both in
//! `rpt-sign` and chooses the key from the repository's [`ProfileSigning`](crate::profiles::ProfileSigning)
//! (through [`ProfileLookup`](crate::profiles::ProfileLookup)).
//!
//! SSH signatures (SSHSIG) are made in Rust. GPG signatures are made by the installed `gpg`
//! (`gpg.program`, else the path): GPG is optional, its passphrase is asked by `gpg-agent`, the
//! app never sees it. Verification of SSH signatures reads `gpg.ssh.allowedSignersFile` (default
//! `~/.ssh/allowed_signers`), the file OpenSSH and `git verify-commit` read.

use serde::{Deserialize, Serialize};

use crate::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SigningFormat {
    Gpg,
    Ssh,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpgInfo {
    /// The program that will be run.
    pub program: String,
    pub version: String,
}

/// What can be signed with on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SigningCapabilities {
    /// `None`: no `gpg` found; GPG signing is off, SSH signing works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpg: Option<GpgInfo>,
    /// Where the allowed signers are read from and written to.
    pub allowed_signers_file: String,
}

/// A secret key `gpg` holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpgKey {
    pub fingerprint: String,
    pub user_ids: Vec<String>,
    /// Unix seconds; `None`: does not expire.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
}

/// A line of the allowed signers file: whose signatures with which key are trusted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllowedSigner {
    /// Email or name pattern (`ada@example.com`).
    pub principal: String,
    /// `ssh-ed25519 AAAA…`
    pub public_key: String,
}

/// The commands behind the settings page; one method per Tauri command `signing_*`.
pub trait SigningService: Send + Sync {
    fn capabilities(&self) -> Result<SigningCapabilities, AppError>;
    fn gpg_keys(&self) -> Result<Vec<GpgKey>, AppError>;
    fn allowed_signers(&self) -> Result<Vec<AllowedSigner>, AppError>;
    /// Adds a line; the previous file is kept as `<file>.bak`.
    fn allow_signer(&self, signer: &AllowedSigner) -> Result<Vec<AllowedSigner>, AppError>;
    fn remove_signer(
        &self,
        principal: &str,
        public_key: &str,
    ) -> Result<Vec<AllowedSigner>, AppError>;
}
