// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand E: the AI basics (`rpt_app::ai::AiService`): settings and keys of this device,
//! the policy of the active repository, preview, run (events `ai://event`), cancel.
//!
//! The service is created on the first AI command, not at startup: the app loads no AI settings
//! and builds no network layer until the user uses AI (the budgets of `perf/budgets.toml`). Keys
//! live in the keychain behind `sync::store()`, the settings in `<config>/ai.json`. No command
//! here writes to a repository; `ai_run` only reads it and talks to the provider the user chose.
//!
//! Measurement mode (like `RPT_PERF_DIR`): with `RPT_AI_CANARY=1` the app asks for an explanation
//! of `HEAD` of the first open repository 3 s after the start, once, so `scripts/check-network.mjs
//! --with-ai` can prove that only the chosen provider is contacted. Without the variable nothing
//! happens.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use rpt_app::AppError;
use rpt_app::ai::{
    AiPolicy, AiPreview, AiProviderKind, AiService as _, AiSettings, AiTask, AiTaskEvent,
    AiTaskResult, ExplainTarget, NativeAi,
};
use rpt_app::sync::{SecretError, SecretSlot, SecretStore};
use tauri::{AppHandle, Emitter as _, Manager as _, Runtime, State};

use crate::tabs::Tabs;

type Emit = Box<dyn Fn(AiTaskEvent) + Send + Sync>;

struct Shell {
    config_dir: PathBuf,
    emit: Emit,
    ai: OnceLock<NativeAi>,
}

static SHELL: OnceLock<Shell> = OnceLock::new();

/// The keychain behind `sync::store()`, as the service wants it (looked up on every use, so a
/// store set by a test after startup is the one used).
struct Keychain;

impl SecretStore for Keychain {
    fn get(&self, slot: &SecretSlot) -> Result<Option<String>, SecretError> {
        crate::sync::store().get(slot)
    }
    fn set(&self, slot: &SecretSlot, value: &str) -> Result<(), SecretError> {
        crate::sync::store().set(slot, value)
    }
    fn delete(&self, slot: &SecretSlot) -> Result<(), SecretError> {
        crate::sync::store().delete(slot)
    }
}

/// The secrets of this device (AI keys, credentials and tokens of the remotes), for masking the
/// summary of a failed operation before it is logged.
struct StoredSecrets;

impl rpt_app::mask::SecretSource for StoredSecrets {
    fn secrets(&self, worktree: &Path) -> Vec<String> {
        let Ok(ai) = service() else { return Vec::new() };
        let settings = ai.settings().ok().flatten().unwrap_or_default();
        ai.stored_secrets(worktree, &settings).unwrap_or_default()
    }
}

/// Where the AI settings live and how events go out (the window, or a test's collector). Once.
pub fn setup_with(config_dir: &Path, emit: Emit) {
    rpt_app::mask::install_secret_source(Arc::new(StoredSecrets));
    let _ = SHELL.set(Shell {
        config_dir: config_dir.to_path_buf(),
        emit,
        ai: OnceLock::new(),
    });
}

fn shell() -> Result<&'static Shell, AppError> {
    SHELL
        .get()
        .ok_or_else(|| AppError::unsupported("AI is not set up in this window"))
}

/// The app's AI service (built on first use: settings in the config folder, keys in the
/// keychain, native transport). Calls through it take the whole path of the app's AI commands:
/// masking, preview, policy and a provider override
/// ([`rpt_app::ai::install_provider_override`]). Fails with `unsupported` before [`setup`].
pub fn service() -> Result<&'static NativeAi, AppError> {
    let shell = shell()?;
    if let Some(ai) = shell.ai.get() {
        return Ok(ai);
    }
    let ai = NativeAi::native(&shell.config_dir, Arc::new(Keychain))?;
    Ok(shell.ai.get_or_init(|| ai))
}

/// Strand E: remembers where the settings are and how events reach the window (nothing is read
/// and nothing is started until the first AI command).
pub fn setup<R: Runtime>(app: &AppHandle<R>) {
    let config_dir = std::env::var_os("RPT_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| app.path().app_config_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let handle = app.clone();
    setup_with(
        &config_dir,
        Box::new(move |event| {
            let _ = handle.emit(rpt_app::ai::EVENT, event);
        }),
    );
    if std::env::var_os("RPT_AI_CANARY").is_some() {
        canary(app.clone());
    }
}

/// Measurement mode, see the module documentation.
fn canary<R: Runtime>(app: AppHandle<R>) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        let Some(tabs) = app.try_state::<Tabs>() else {
            return;
        };
        let Ok(path) = tabs.active_path() else { return };
        let task = AiTask::Explain {
            target: ExplainTarget::Commit { rev: "HEAD".into() },
        };
        let result = service().and_then(|ai| ai.run(&path, "canary", &task, &|_| {}));
        if let Err(e) = result {
            eprintln!("RepoTailor: AI canary: {e}");
        }
    });
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Git {
            message: format!("AI failed: {e}"),
        })?
}

#[tauri::command]
pub async fn ai_settings() -> Result<Option<AiSettings>, AppError> {
    blocking(|| service()?.settings()).await
}

#[tauri::command]
pub async fn ai_set_settings(settings: Option<AiSettings>) -> Result<(), AppError> {
    blocking(move || service()?.set_settings(settings.as_ref())).await
}

#[tauri::command]
pub async fn ai_has_key(provider: AiProviderKind) -> Result<bool, AppError> {
    blocking(move || service()?.has_key(provider)).await
}

#[tauri::command]
pub async fn ai_delete_key(provider: AiProviderKind) -> Result<(), AppError> {
    blocking(move || service()?.delete_key(provider)).await
}

#[tauri::command]
pub async fn ai_has_profile_key(profile: String) -> Result<bool, AppError> {
    blocking(move || service()?.has_profile_key(&profile)).await
}

#[tauri::command]
pub async fn ai_set_profile_key(profile: String, key: String) -> Result<(), AppError> {
    blocking(move || service()?.set_profile_key(&profile, &key)).await
}

#[tauri::command]
pub async fn ai_delete_profile_key(profile: String) -> Result<(), AppError> {
    blocking(move || service()?.delete_profile_key(&profile)).await
}

#[tauri::command]
pub async fn ai_policy(tabs: State<'_, Tabs>) -> Result<AiPolicy, AppError> {
    let path = tabs.active_path()?;
    blocking(move || service()?.policy(&path)).await
}

#[tauri::command]
pub async fn ai_set_device_opt_out(off: bool, tabs: State<'_, Tabs>) -> Result<(), AppError> {
    let path = tabs.active_path()?;
    blocking(move || service()?.set_device_opt_out(&path, off)).await
}

#[tauri::command]
pub async fn ai_preview(task: AiTask, tabs: State<'_, Tabs>) -> Result<AiPreview, AppError> {
    let path = tabs.active_path()?;
    blocking(move || service()?.preview(&path, &task)).await
}

#[tauri::command]
pub async fn ai_confirm_preview(profile: String) -> Result<(), AppError> {
    blocking(move || service()?.confirm_preview(&profile)).await
}

/// Runs `task` under the caller's `id`; the events go out as `ai://event` (`AiTaskEvent`).
#[tauri::command]
pub async fn ai_run(
    id: String,
    task: AiTask,
    tabs: State<'_, Tabs>,
) -> Result<AiTaskResult, AppError> {
    let path = tabs.active_path()?;
    blocking(move || {
        let emit = &shell()?.emit;
        service()?.run(&path, &id, &task, &|event| {
            emit(AiTaskEvent {
                id: id.clone(),
                event: event.clone(),
            })
        })
    })
    .await
}

#[tauri::command]
pub async fn ai_cancel(id: String) -> Result<(), AppError> {
    blocking(move || service()?.cancel(&id)).await
}
