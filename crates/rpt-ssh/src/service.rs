// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The key management behind the settings page (`rpt_app::ssh::SshService`): the files in
//! `~/.ssh`, the agent, the keychain, `known_hosts`. Undo (contract rule 4): a generated or
//! imported key is taken back by deleting it, a deleted key and removed `known_hosts` lines wait
//! in the trash folder, a saved passphrase is forgotten again.

use std::path::Path;

use rpt_app::AppError;
use rpt_app::ssh::{KnownHost, SshAgentStatus, SshKey, SshKeyRequest, SshService};
use serde::{Deserialize, Serialize};

use crate::keys::{self, KeyFile, passphrase_slot};
use crate::{SshEnv, agent, connector, trash};

/// `trash/ssh-keys/<id>/origin.json`.
#[derive(Debug, Serialize, Deserialize)]
struct Origin {
    /// The folder the key files came from.
    folder: String,
    /// Their names, the private key first.
    files: Vec<String>,
}

const ORIGIN: &str = "origin.json";

/// [`SshService`] on the user's files.
#[derive(Clone)]
pub struct LocalSsh {
    env: SshEnv,
}

fn secret_error(e: tk_secrets::SecretError) -> AppError {
    AppError::Io {
        message: format!("the keychain refused: {e}"),
    }
}

impl LocalSsh {
    pub fn new(env: SshEnv) -> Self {
        Self { env }
    }

    pub fn env(&self) -> &SshEnv {
        &self.env
    }

    fn agent_fingerprints(&self) -> Vec<String> {
        let source = self.env.agent.clone();
        connector::block_on(async move { agent::status(&source).await })
            .map(|s| s.fingerprints)
            .unwrap_or_default()
    }

    fn saved(&self, id: &str) -> bool {
        matches!(self.env.secrets.get(&passphrase_slot(id)), Ok(Some(_)))
    }

    fn wire(&self, key: &KeyFile, agent: &[String]) -> SshKey {
        let id = key.id();
        key.to_wire(agent.contains(&id), key.encrypted && self.saved(&id))
    }

    fn found(&self, path: &Path) -> Result<SshKey, AppError> {
        let key = KeyFile::read(path).ok_or_else(|| {
            AppError::invalid(format!("{} is not a private SSH key", path.display()))
        })?;
        Ok(self.wire(&key, &self.agent_fingerprints()))
    }
}

impl SshService for LocalSsh {
    fn keys(&self) -> Result<Vec<SshKey>, AppError> {
        let agent = self.agent_fingerprints();
        Ok(keys::scan(&self.env.ssh_dir)
            .iter()
            .map(|k| self.wire(k, &agent))
            .collect())
    }

    fn agent(&self) -> Result<SshAgentStatus, AppError> {
        let source = self.env.agent.clone();
        connector::block_on(async move { agent::status(&source).await }).ok_or_else(|| {
            AppError::Io {
                message: "the SSH agent did not answer".into(),
            }
        })
    }

    fn generate_key(&self, request: &SshKeyRequest) -> Result<SshKey, AppError> {
        keys::check_name(&request.name)?;
        let passphrase = request.passphrase.as_deref().filter(|p| !p.is_empty());
        let (private, public) = keys::generate(request.kind, &request.comment, passphrase)?;
        let path = keys::write_new(&self.env.ssh_dir, &request.name, &private, &public)?;
        let key = KeyFile::read(&path)
            .ok_or_else(|| AppError::invalid("the new key cannot be read back"))?;
        if let Some(p) = passphrase
            && request.remember
        {
            self.env
                .secrets
                .set(&passphrase_slot(&key.id()), p)
                .map_err(secret_error)?;
        }
        Ok(self.wire(&key, &self.agent_fingerprints()))
    }

    fn import_key(&self, path: &str) -> Result<SshKey, AppError> {
        let source = Path::new(path);
        let key = KeyFile::read(source).ok_or_else(|| {
            AppError::invalid(format!(
                "{path} is not a private SSH key RepoTailor can use"
            ))
        })?;
        if let Some(existing) = keys::scan(&self.env.ssh_dir)
            .into_iter()
            .find(|k| k.id() == key.id())
        {
            return Err(AppError::invalid(format!(
                "this key is already in {} as {}",
                self.env.ssh_dir.display(),
                existing.name()
            )));
        }
        let name = key.name();
        keys::check_name(&name)?;
        let private = std::fs::read_to_string(source)?;
        let public = format!(
            "{}\n",
            key.public
                .to_openssh()
                .map_err(|e| AppError::invalid(format!("cannot read the public key: {e}")))?
        );
        let written = keys::write_new(&self.env.ssh_dir, &name, &private, &public)?;
        self.found(&written)
    }

    fn delete_key(&self, id: &str) -> Result<(), AppError> {
        let key = keys::find(&self.env.ssh_dir, id)?;
        let dir = trash::key_dir(&self.env.trash_dir(), id);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)?;
        }
        std::fs::create_dir_all(&dir)?;
        keys::restrict(&dir, true)?;
        let files = keys::files_of(&key);
        let origin = Origin {
            folder: self.env.ssh_dir.to_string_lossy().into_owned(),
            files: files
                .iter()
                .filter_map(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()))
                .collect(),
        };
        let json = serde_json::to_vec_pretty(&origin)
            .map_err(|e| AppError::invalid(format!("cannot describe the key: {e}")))?;
        trash::write_atomic(&dir.join(ORIGIN), &json)?;
        for (file, name) in files.iter().zip(&origin.files) {
            trash::move_file(file, &dir.join(name))?;
        }
        Ok(())
    }

    fn restore_key(&self, id: &str) -> Result<SshKey, AppError> {
        let dir = trash::key_dir(&self.env.trash_dir(), id);
        let origin: Origin = std::fs::read(dir.join(ORIGIN))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or_else(|| AppError::not_found(format!("the key {id} is not in the trash")))?;
        let folder = Path::new(&origin.folder);
        keys::create_ssh_dir(folder)?;
        if let Some(clash) = origin.files.iter().find(|n| folder.join(n).exists()) {
            return Err(AppError::invalid(format!(
                "{} exists again: move it away before restoring",
                folder.join(clash).display()
            )));
        }
        for name in &origin.files {
            trash::move_file(&dir.join(name), &folder.join(name))?;
        }
        std::fs::remove_dir_all(&dir)?;
        let first = origin
            .files
            .first()
            .ok_or_else(|| AppError::invalid("the trash entry names no file"))?;
        self.found(&folder.join(first))
    }

    fn set_passphrase(&self, id: &str, passphrase: &str) -> Result<(), AppError> {
        let key = keys::find(&self.env.ssh_dir, id)?;
        if !key.encrypted {
            return Err(AppError::invalid(format!(
                "{} has no passphrase",
                key.name()
            )));
        }
        if key.load(Some(passphrase)).is_err() {
            return Err(AppError::invalid(format!(
                "this is not the passphrase of {}",
                key.name()
            )));
        }
        self.env
            .secrets
            .set(&passphrase_slot(id), passphrase)
            .map_err(secret_error)
    }

    fn forget_passphrase(&self, id: &str) -> Result<(), AppError> {
        self.env
            .secrets
            .delete(&passphrase_slot(id))
            .map_err(secret_error)
    }

    fn known_hosts(&self) -> Result<Vec<KnownHost>, AppError> {
        self.env.known_hosts().list()
    }

    fn remove_known_host(&self, host: &str) -> Result<(), AppError> {
        let trash = self.env.trash_dir();
        self.env.known_hosts().remove(host, |lines| {
            trash::keep_known_hosts(&trash, host, lines).map(|_| ())
        })?;
        Ok(())
    }
}
