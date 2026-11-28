// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Signing commits and checking their signatures (wave 1, strand D): the kit's `CommitSigner`
//! and `SignatureVerifier` (`tk_git::sign`) and the `SigningService` of the settings page
//! (`rpt_app::signing`).
//!
//! - **SSH** signatures are SSHSIG (namespace `git`, SHA-512), made in Rust exactly as
//!   `ssh-keygen -Y sign` makes them. The key comes from the SSH agent when it holds it (the app
//!   never sees the private key then), else from the key file; the passphrase of an encrypted key
//!   is read from the OS keychain (slot `repotailor/ssh/<fingerprint>`), never from a file.
//! - **GPG** signatures are made and checked by the installed `gpg` program (`gpg.program`, else
//!   the path), as `git` does it. Its passphrase is asked by `gpg-agent`/Pinentry, never by the
//!   app. Without `gpg`, GPG is off and SSH still works.
//! - **Checking** follows `git verify-commit`: SSH signatures against the allowed signers file
//!   (`gpg.ssh.allowedSignersFile`, default `~/.ssh/allowed_signers`), GPG signatures with
//!   `gpg --verify`; the states are those of `git log --format=%G?`.
//!
//! Which key signs: the repository's profile ([`ProfileLookup`], strand E) when it has signing,
//! else the Git configuration (`commit.gpgsign`, `gpg.format`, `user.signingkey`), like `git
//! commit`. Nothing here writes the Git configuration, and no error or log carries key material
//! or a passphrase.

mod agent;
pub mod allowed;
mod choice;
pub mod gpg;
mod service;
pub mod ssh;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rpt_app::AppError;
use rpt_app::profiles::ProfileLookup;
use tk_git::Repo;
use tk_git::sign::{CommitSigner, SignatureVerifier, Signing};
use tk_git_types::GitError;
use tk_git_types::signing::{GitSignatureCheck, GitSignatureKind, signature_kind, unverified};
use tk_secrets::{SecretSlot, SecretStore};

pub use service::Service;

/// The keychain service RepoTailor keeps its secrets under.
pub const KEYCHAIN_SERVICE: &str = "RepoTailor";

/// The keychain slot of an SSH key's passphrase (`repotailor/ssh/<fingerprint>`, shared with the
/// SSH settings of strand A).
pub fn passphrase_slot(fingerprint: &str) -> SecretSlot {
    SecretSlot {
        space: "repotailor".into(),
        group: "ssh".into(),
        name: fingerprint.into(),
    }
}

/// A value of the user's global Git configuration (no repository): `gpg.program`,
/// `gpg.ssh.allowedSignersFile`.
pub type GlobalConfig = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Where signing finds keys, programs and settings. [`SignEnv::from_process`] is the app's;
/// tests build their own (a temporary home, an isolated configuration, a fake keychain).
#[derive(Clone)]
pub struct SignEnv {
    /// The user's home: `~` in paths, `~/.ssh`.
    pub home: PathBuf,
    /// How repositories are opened to read their configuration (repository, global, system).
    pub options: tk_git::Options,
    /// The global Git configuration, for what has no repository (the settings page).
    pub global: GlobalConfig,
    /// Passphrases of SSH keys.
    pub secrets: Arc<dyn SecretStore + Send + Sync>,
    /// The SSH agent: a Unix socket (`SSH_AUTH_SOCK`) or the OpenSSH pipe on Windows.
    pub agent: Option<PathBuf>,
    /// Folders searched for `gpg` when `gpg.program` does not name a path.
    pub gpg_search: Vec<PathBuf>,
    /// `GNUPGHOME` for the `gpg` runs (`None`: inherited).
    pub gnupg_home: Option<PathBuf>,
}

impl std::fmt::Debug for SignEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignEnv")
            .field("home", &self.home)
            .field("agent", &self.agent)
            .field("gpg_search", &self.gpg_search)
            .field("gnupg_home", &self.gnupg_home)
            .finish_non_exhaustive()
    }
}

impl SignEnv {
    /// The app's environment: the user's home, Git configuration, keychain, agent and path.
    pub fn from_process() -> Self {
        let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let global: GlobalConfig = Arc::new(|key: &str| {
            let file = gix_config::File::from_globals().ok()?;
            file.string(key).map(|v| v.to_string())
        });
        Self {
            home,
            options: rpt_app::git::options(),
            global,
            secrets: Arc::new(tk_secrets::keychain::KeychainStore::new(KEYCHAIN_SERVICE)),
            agent: agent::default_path(),
            gpg_search: gpg::default_search(std::env::var_os("PATH")),
            gnupg_home: None,
        }
    }

    /// `~/…` and relative paths of the Git configuration as `git` reads them (relative paths
    /// against `base`, the working tree).
    pub(crate) fn expand(&self, value: &str, base: &Path) -> PathBuf {
        if value == "~" {
            return self.home.clone();
        }
        if let Some(rest) = value
            .strip_prefix("~/")
            .or_else(|| value.strip_prefix("~\\"))
        {
            return self.home.join(rest);
        }
        let path = PathBuf::from(value);
        if path.is_absolute() {
            path
        } else {
            base.join(path)
        }
    }

    /// The allowed signers file the configuration names, else `~/.ssh/allowed_signers`.
    pub(crate) fn allowed_signers_file(
        &self,
        config: &dyn Fn(&str) -> Option<String>,
        base: &Path,
    ) -> PathBuf {
        match config("gpg.ssh.allowedSignersFile") {
            Some(v) if !v.trim().is_empty() => self.expand(v.trim(), base),
            _ => self.home.join(".ssh").join("allowed_signers"),
        }
    }
}

/// Signs every commit the kit writes for repositories whose profile (or Git configuration) asks
/// for it.
pub struct Signer {
    env: SignEnv,
    profiles: Option<Arc<dyn ProfileLookup>>,
}

impl Signer {
    pub fn new(env: SignEnv, profiles: Option<Arc<dyn ProfileLookup>>) -> Self {
        Self { env, profiles }
    }
}

/// The repository's configuration as `git` sees it (`None` when the folder is no repository).
fn repo_config(env: &SignEnv, workdir: &Path) -> Result<Option<Repo>, GitError> {
    Repo::open_repository(workdir, &env.options)
}

impl CommitSigner for Signer {
    fn sign(&self, workdir: &Path, payload: &[u8]) -> Result<Option<String>, GitError> {
        let repo = repo_config(&self.env, workdir)?;
        let config = |key: &str| repo.as_ref().and_then(|r| r.config_value(key));
        let Some(choice) = choice::choose(self.profiles.as_deref(), workdir, &config)? else {
            return Ok(None);
        };
        let armor = match choice.format {
            rpt_app::signing::SigningFormat::Ssh => {
                ssh::sign(&self.env, choice.key.as_deref(), workdir, payload)?
            }
            rpt_app::signing::SigningFormat::Gpg => {
                let program = gpg::find(&self.env, &config).ok_or_else(|| {
                    GitError::failed(
                        "This commit should be signed with GPG, but no gpg program was found. \
                         Install GnuPG (or set gpg.program), or sign with an SSH key instead.",
                    )
                })?;
                gpg::sign(&self.env, &program, choice.key.as_deref(), payload)?
            }
        };
        Ok(Some(armor))
    }
}

/// Checks SSH and GPG signatures as `git verify-commit` does.
pub struct Verifier {
    env: SignEnv,
}

impl Verifier {
    pub fn new(env: SignEnv) -> Self {
        Self { env }
    }
}

impl SignatureVerifier for Verifier {
    fn verify(
        &self,
        workdir: &Path,
        oid: &str,
        payload: &[u8],
        signature: &str,
    ) -> Result<GitSignatureCheck, GitError> {
        let repo = repo_config(&self.env, workdir)?;
        let config = |key: &str| repo.as_ref().and_then(|r| r.config_value(key));
        match signature_kind(signature) {
            Some(GitSignatureKind::Ssh) => {
                let file = self.env.allowed_signers_file(&config, workdir);
                Ok(ssh::verify(oid, payload, signature, &file))
            }
            Some(GitSignatureKind::Gpg) => match gpg::find(&self.env, &config) {
                Some(program) => gpg::verify(&self.env, &program, oid, payload, signature),
                // Nothing here can check it: GPG is off on this machine.
                None => Ok(unverified(oid, Some(signature))),
            },
            _ => Ok(unverified(oid, Some(signature))),
        }
    }
}

/// The kit's `Signing` for RepoTailor: sign by profile or configuration, verify like `git`.
pub fn signing(env: SignEnv, profiles: Option<Arc<dyn ProfileLookup>>) -> Signing {
    Signing {
        signer: Some(Arc::new(Signer::new(env.clone(), profiles))),
        verifier: Some(Arc::new(Verifier::new(env))),
    }
}

/// The repository whose working tree contains `path` ([`rpt_app::git::open`]), signing and
/// verifying with [`signing`]. Every writer of the kit (commit, amend, merge, cherry-pick,
/// revert, stash) then signs when the profile or the configuration asks for it.
pub fn open(
    path: &Path,
    env: SignEnv,
    profiles: Option<Arc<dyn ProfileLookup>>,
) -> Result<Repo, AppError> {
    Ok(rpt_app::git::open(path)?.with_signing(signing(env, profiles)))
}

/// Signature states of commits (`GitApi.verify`, Tauri command `git_verify`).
pub fn verify(
    path: &Path,
    env: SignEnv,
    oids: &[String],
) -> Result<Vec<GitSignatureCheck>, AppError> {
    let repo = rpt_app::git::open(path)?.with_signing(Signing {
        signer: None,
        verifier: Some(Arc::new(Verifier::new(env))),
    });
    Ok(repo.verify(oids)?)
}
