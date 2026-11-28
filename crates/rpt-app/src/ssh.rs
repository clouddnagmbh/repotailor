// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! SSH for fetch, clone and push (wave 1, strand A). Interface only: the types the UI, the CLI and
//! the MCP server share, and the service they call. The implementation (russh, agent,
//! `known_hosts`, keychain) is the crate `rpt-ssh`; the Git side is `tk_git`'s `SshConnector`.
//!
//! Where things live (principle 1, the files are the truth): keys in `~/.ssh` and `known_hosts`
//! in `~/.ssh/known_hosts`, both in OpenSSH's own formats, so `ssh` and RepoTailor agree. Key
//! passphrases are secrets: the OS keychain (`tk-secrets`, slot `repotailor/ssh/<fingerprint>`),
//! never a file, never a log (principle 4). Deleting a key moves the files to the trash folder.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use tk_git_types::ssh::SshConnector;

use crate::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SshKeyKind {
    Ed25519,
    Rsa,
    Ecdsa,
}

/// A private key file in `~/.ssh` (its public half is read, the private half never leaves Rust).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshKey {
    /// The fingerprint, `SHA256:…`: the stable id.
    pub id: String,
    /// File name of the private key.
    pub name: String,
    /// Absolute path, for display.
    pub path: String,
    pub kind: SshKeyKind,
    pub comment: String,
    /// The one-line public key (`ssh-ed25519 AAAA… comment`).
    pub public_key: String,
    /// The private key is protected by a passphrase.
    pub encrypted: bool,
    /// The agent holds this key.
    pub in_agent: bool,
    /// The passphrase is in the keychain.
    pub passphrase_saved: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SshAgentSource {
    None,
    /// `SSH_AUTH_SOCK` on macOS and Unix, the `openssh-ssh-agent` pipe on Windows.
    Openssh,
    /// Windows only.
    Pageant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshAgentStatus {
    pub source: SshAgentSource,
    /// Fingerprints of the keys the agent holds.
    pub fingerprints: Vec<String>,
}

/// What `ssh_generate_key` creates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshKeyRequest {
    /// File name in `~/.ssh` (`id_ed25519_work`); refused when it exists.
    pub name: String,
    pub kind: SshKeyKind,
    pub comment: String,
    /// `None`: unprotected. The passphrase goes to the keychain when `remember` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passphrase: Option<String>,
    #[serde(default)]
    pub remember: bool,
}

/// One line of `known_hosts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownHost {
    /// `host` or `[host]:port`; hashed entries show as `|1|…` with `hashed` set.
    pub host: String,
    pub key_type: String,
    /// `SHA256:…`
    pub fingerprint: String,
    pub hashed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HostKeyProblem {
    /// First contact: the host is not in `known_hosts`.
    Unknown,
    /// The host is known with another key: possibly an attack. Never trusted automatically.
    Changed,
}

/// The question a connection asks before it goes on (`id` answers it: `ssh_answer_host_key`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostKeyPrompt {
    pub id: String,
    pub host: String,
    pub key_type: String,
    pub fingerprint: String,
    pub problem: HostKeyProblem,
    /// With `Changed`: the fingerprint on file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HostKeyDecision {
    /// Connect now, write nothing.
    TrustOnce,
    /// Connect and add the key to `known_hosts` (refused for `Changed`: remove the old entry first).
    TrustAlways,
    Reject,
}

/// Who answers a [`HostKeyPrompt`]: the desktop app asks in a dialog (event `ssh:host-key`), the CLI
/// at the terminal, the MCP server and every non-interactive run reject (`Reject`).
pub trait HostKeyPrompter: Send + Sync {
    fn ask(&self, prompt: &HostKeyPrompt) -> HostKeyDecision;
}

/// The key management behind the settings page and the CLI; one method per Tauri command
/// `ssh_*`. Strand A implements it in `rpt-ssh`.
pub trait SshService: Send + Sync {
    fn keys(&self) -> Result<Vec<SshKey>, AppError>;
    fn agent(&self) -> Result<SshAgentStatus, AppError>;
    fn generate_key(&self, request: &SshKeyRequest) -> Result<SshKey, AppError>;
    /// Copies a key file into `~/.ssh`.
    fn import_key(&self, path: &str) -> Result<SshKey, AppError>;
    /// Moves the key files to the trash folder (undo: `restore_key`).
    fn delete_key(&self, id: &str) -> Result<(), AppError>;
    fn restore_key(&self, id: &str) -> Result<SshKey, AppError>;
    fn set_passphrase(&self, id: &str, passphrase: &str) -> Result<(), AppError>;
    fn forget_passphrase(&self, id: &str) -> Result<(), AppError>;
    fn known_hosts(&self) -> Result<Vec<KnownHost>, AppError>;
    /// Removes the entries of `host` (the lines are kept in the trash folder).
    fn remove_known_host(&self, host: &str) -> Result<(), AppError>;
}

/// Picks the SSH connector for the repository whose working tree is the argument (its profile
/// decides the key, strand E).
pub type ConnectorFor = dyn Fn(&Path) -> Option<Arc<dyn SshConnector>> + Send + Sync;

static CONNECTORS: RwLock<Option<Arc<ConnectorFor>>> = RwLock::new(None);

/// Makes SSH remotes work in this process: the desktop app installs `rpt-ssh`'s connector at
/// start, the CLI and the MCP server theirs (with a prompter that fits them). Until then, and in
/// tests that install nothing, SSH remotes answer `unsupported`. Installing again replaces it.
pub fn install_connector(
    connector_for: impl Fn(&Path) -> Option<Arc<dyn SshConnector>> + Send + Sync + 'static,
) {
    *CONNECTORS.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(connector_for));
}

/// The connector for the repository at `worktree` ([`crate::git::open`] passes it to the kit's
/// `Repo::with_ssh`); `None` when none is installed.
pub fn connector_for(worktree: &Path) -> Option<Arc<dyn SshConnector>> {
    let installed = CONNECTORS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()?;
    installed(worktree)
}

/// Clones `url` (HTTPS, SSH `ssh://…` or `user@host:path`, or a repository on this machine) into
/// `<parent>/<name>` with the installed SSH connector (chosen for `parent`); returns the new
/// working tree. What strand C's clone dialog calls.
pub fn clone(
    url: &str,
    parent: &Path,
    credentials: &dyn tk_git::CredentialSource,
) -> Result<PathBuf, AppError> {
    let home = std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .or_else(|| std::env::var_os("USERPROFILE").filter(|h| !h.is_empty()))
        .map(PathBuf::from);
    Ok(tk_git::clone_with_ssh(
        url,
        parent,
        home.as_deref(),
        credentials,
        &crate::git::options(),
        connector_for(parent),
    )?)
}
