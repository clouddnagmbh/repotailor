// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand A: SSH in the desktop app. [`setup`] (called once from the builder's setup)
//! installs `rpt-ssh`'s connector for every repository the app opens (`rpt_app::ssh`), with the
//! user's `~/.ssh`, agent and keychain; host-key questions wait in [`PendingHostKeys`] for the
//! dialog (event `ssh:host-key`, commands `ssh_pending_host_keys` and `ssh_answer_host_key`;
//! unanswered for two minutes means rejected). The commands `ssh_*` are the settings page.
//!
//! Passphrases: the app asks for none during a connection; a key without its passphrase in the
//! keychain fails with a sentence that points to the SSH settings (`ssh_set_passphrase`), where
//! it is entered once and kept in the keychain.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rpt_app::AppError;
use rpt_app::profiles::ProfileLookup;
use rpt_app::ssh::{
    HostKeyDecision, HostKeyPrompt, KnownHost, SshAgentStatus, SshKey, SshKeyRequest, SshService,
};
use rpt_ssh::{LocalSsh, PendingHostKeys, SshClient, SshEnv};
use tauri::Emitter as _;
use tauri_plugin_dialog::DialogExt as _;

/// How long a host-key question waits for the user.
const ASK_FOR: Duration = Duration::from_secs(120);

struct Ssh {
    service: LocalSsh,
    pending: PendingHostKeys,
}

static SSH: OnceLock<Ssh> = OnceLock::new();
static PROFILES: OnceLock<Arc<dyn ProfileLookup>> = OnceLock::new();

/// Lets the repository's profile choose its SSH key (strand E calls this from its setup).
pub fn use_profiles(profiles: Arc<dyn ProfileLookup>) {
    let _ = PROFILES.set(profiles);
}

/// Installs the connector and the settings service; `home` is the user's home folder.
pub fn setup(app: &tauri::AppHandle, home: PathBuf, config_dir: PathBuf) {
    let events = app.clone();
    let pending = PendingHostKeys::new(ASK_FOR).with_notify(move |prompt: &HostKeyPrompt| {
        let _ = events.emit("ssh:host-key", prompt);
    });
    let env = SshEnv::user(home, config_dir, Arc::new(pending.clone()));
    let client = SshClient::new(env.clone());
    rpt_app::ssh::install_connector(move |worktree: &Path| {
        let client = match PROFILES.get() {
            Some(profiles) => client.for_worktree(profiles.as_ref(), worktree),
            None => client.clone(),
        };
        Some(Arc::new(client) as Arc<dyn rpt_app::git::types::ssh::SshConnector>)
    });
    let _ = SSH.set(Ssh {
        service: LocalSsh::new(env),
        pending,
    });
}

fn ssh() -> Result<&'static Ssh, AppError> {
    SSH.get()
        .ok_or_else(|| AppError::unsupported("SSH is not set up in this window"))
}

/// Runs `f` on a blocking thread (files, keychain, agent).
async fn blocking<T: Send + 'static>(
    f: impl FnOnce(&'static Ssh) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let ssh = ssh()?;
    tauri::async_runtime::spawn_blocking(move || f(ssh))
        .await
        .map_err(|e| AppError::Io {
            message: format!("SSH failed: {e}"),
        })?
}

#[tauri::command]
pub async fn ssh_keys() -> Result<Vec<SshKey>, AppError> {
    blocking(|s| s.service.keys()).await
}

#[tauri::command]
pub async fn ssh_agent() -> Result<SshAgentStatus, AppError> {
    blocking(|s| s.service.agent()).await
}

#[tauri::command]
pub async fn ssh_generate_key(request: SshKeyRequest) -> Result<SshKey, AppError> {
    blocking(move |s| s.service.generate_key(&request)).await
}

/// An empty `path` opens the file picker (on the Rust side: the capability allows no dialog API).
#[tauri::command]
pub async fn ssh_import_key(app: tauri::AppHandle, path: String) -> Result<SshKey, AppError> {
    let path = if path.is_empty() {
        let picked = app
            .dialog()
            .file()
            .set_title("Import SSH key")
            .blocking_pick_file();
        picked
            .and_then(|p| p.into_path().ok())
            .ok_or_else(|| AppError::invalid("no key file was chosen"))?
            .to_string_lossy()
            .into_owned()
    } else {
        path
    };
    blocking(move |s| s.service.import_key(&path)).await
}

#[tauri::command]
pub async fn ssh_delete_key(id: String) -> Result<(), AppError> {
    blocking(move |s| s.service.delete_key(&id)).await
}

#[tauri::command]
pub async fn ssh_restore_key(id: String) -> Result<SshKey, AppError> {
    blocking(move |s| s.service.restore_key(&id)).await
}

#[tauri::command]
pub async fn ssh_set_passphrase(id: String, passphrase: String) -> Result<(), AppError> {
    blocking(move |s| s.service.set_passphrase(&id, &passphrase)).await
}

#[tauri::command]
pub async fn ssh_forget_passphrase(id: String) -> Result<(), AppError> {
    blocking(move |s| s.service.forget_passphrase(&id)).await
}

#[tauri::command]
pub async fn ssh_known_hosts() -> Result<Vec<KnownHost>, AppError> {
    blocking(|s| s.service.known_hosts()).await
}

#[tauri::command]
pub async fn ssh_remove_known_host(host: String) -> Result<(), AppError> {
    blocking(move |s| s.service.remove_known_host(&host)).await
}

#[tauri::command]
pub async fn ssh_pending_host_keys() -> Result<Vec<HostKeyPrompt>, AppError> {
    Ok(ssh()?.pending.pending())
}

#[tauri::command]
pub async fn ssh_answer_host_key(id: String, decision: HostKeyDecision) -> Result<(), AppError> {
    if ssh()?.pending.answer(&id, decision) {
        Ok(())
    } else {
        Err(AppError::not_found(
            "this host-key question is no longer open (answered or timed out)",
        ))
    }
}
