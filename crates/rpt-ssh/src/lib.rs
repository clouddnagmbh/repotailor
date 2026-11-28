// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! SSH for RepoTailor (wave 1, strand A): the russh connector the kit's Git core runs
//! `git-upload-pack` and `git-receive-pack` through (seam N10, [`SshClient`]), and the key
//! management behind the settings page ([`LocalSsh`], `rpt_app::ssh::SshService`).
//!
//! The files are the truth (product principle 1): keys are the files in `~/.ssh`, trusted hosts
//! the lines of `~/.ssh/known_hosts`, and `~/.ssh/config` says which host, user, port and key a
//! name stands for, all in OpenSSH's own formats, so `ssh` and RepoTailor always agree. Secrets
//! stay local (principle 4): a key's passphrase lives in the OS keychain only (slot
//! `repotailor/ssh/<fingerprint>`), never in a file, a log or an error. Keys held by the agent
//! (`SSH_AUTH_SOCK`; on Windows the OpenSSH pipe or Pageant) are used without reading any key
//! file. Nothing is lost (principle 3): a deleted key and removed `known_hosts` lines go to the
//! trash folder of the app first.
//!
//! What is read from `~/.ssh/config`: `Host` (patterns with `*`, `?` and `!`), `HostName`,
//! `User`, `Port` and `IdentityFile`, first value wins as in OpenSSH. `Match`, `Include`,
//! `ProxyJump`, `ProxyCommand`, certificates and FIDO keys are not supported (wave 1 leaves them
//! out on purpose).

mod agent;
mod config;
mod connector;
mod keys;
mod known_hosts;
mod prompt;
mod service;
mod trash;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub use agent::AgentSource;
pub use config::{HostConfig, SshConfig};
pub use connector::SshClient;
pub use keys::{KeyFile, fingerprint, passphrase_slot};
pub use known_hosts::{HostCheck, KnownHosts, host_key_name};
pub use prompt::{PassphrasePrompter, PendingHostKeys, RejectHostKeys};
pub use service::LocalSsh;

use rpt_app::ssh::HostKeyPrompter;
use tk_secrets::SecretStore;

/// The secret store the passphrases live in (the OS keychain in the app, memory in tests).
pub type Secrets = Arc<dyn SecretStore + Send + Sync>;

/// Everything the connector and the key management work with. One per app (or CLI run); the
/// paths are fixed so tests point them at temporary folders.
#[derive(Clone)]
pub struct SshEnv {
    /// `~/.ssh`: keys, `known_hosts`, `config`.
    pub ssh_dir: PathBuf,
    /// The app's config folder; the trash folder is `<config_dir>/trash`.
    pub config_dir: PathBuf,
    /// Where the agent is.
    pub agent: AgentSource,
    pub secrets: Secrets,
    /// Answers unknown and changed host keys.
    pub host_keys: Arc<dyn HostKeyPrompter>,
    /// Asks for the passphrase of an encrypted key that has none in the keychain; `None`: such a
    /// key is skipped and the error says where to enter its passphrase.
    pub passphrases: Option<Arc<dyn PassphrasePrompter>>,
    /// For connecting and for the server's first answer.
    pub timeout: Duration,
    /// The local user name (`%u` in `IdentityFile`).
    pub local_user: String,
    /// The home folder (`~` and `%d` in `IdentityFile`).
    pub home: PathBuf,
}

impl SshEnv {
    /// The user's own setup: `~/.ssh`, the agent from the environment, the OS keychain.
    pub fn user(home: PathBuf, config_dir: PathBuf, host_keys: Arc<dyn HostKeyPrompter>) -> Self {
        let local_user = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_default();
        Self {
            ssh_dir: home.join(".ssh"),
            config_dir,
            agent: AgentSource::Auto,
            secrets: Arc::new(tk_secrets::keychain::KeychainStore::new("RepoTailor")),
            host_keys,
            passphrases: None,
            timeout: Duration::from_secs(20),
            local_user,
            home,
        }
    }

    pub(crate) fn trash_dir(&self) -> PathBuf {
        self.config_dir.join("trash")
    }

    pub(crate) fn known_hosts(&self) -> KnownHosts {
        KnownHosts::new(self.ssh_dir.join("known_hosts"))
    }
}
