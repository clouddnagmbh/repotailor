// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand F: the commit, sync, conflict, identity, credential, scan, configuration and
//! pull-request commands, on `rpt_app::sync`. Every command acts on the active tab and runs on a
//! blocking thread. Writes go through the kit's actions (plan, backup ref, journal, undo); push
//! and publish are undoable with a lease (`rpt_app::sync`). Credentials and tokens live in the OS
//! keychain only: the webview can set, delete and ask for them, never read them back.
//!
//! Every write holds the activity guard of strand C's `Workspace` for its tab, so the background
//! fetch rests meanwhile. Who commits comes from the managed `Arc<Profiles>` (strand E, `profiles::commit_identity`:
//! profile, then Git configuration, then what the user typed into the commit form; none: the
//! commit is refused), and every commit ends a "this once" profile choice
//! (`Profiles::finish_commit`). Commit, amend and the merge commit of a pull are signed by strand
//! D's signer (`rpt_sign::signing`) when the profile or `commit.gpgsign` asks for it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use rpt_app::AppError;
use rpt_app::git::types::actions::{GitAction, GitActionResult, GitPlan};
use rpt_app::git::types::index::GitStagedCommit;
use rpt_app::git::types::{GitCommit, GitConflict, GitIdentity, GitPullResult, GitResolution};
use rpt_app::profiles::{Profile, ProfileLookup, Profiles};
use rpt_app::sync::{
    self, NewPullRequest, NewReviewComment, ReviewRepo, SecretStore, SignerSource,
    StoredCredentials, Writer,
};
use rpt_sign::SignEnv;
use tauri::{AppHandle, Manager as _, Runtime, State};

use crate::repos::Workspace;
use crate::tabs::Tabs;

static STORE: OnceLock<Box<dyn SecretStore + Send + Sync>> = OnceLock::new();

/// Strand D's signing for the commits written here: the signer looks up the profile itself.
struct Sign {
    profiles: Option<Arc<dyn ProfileLookup>>,
}

impl SignerSource for Sign {
    fn signing(
        &self,
        _worktree: &Path,
        _profile: Option<&Profile>,
    ) -> Result<rpt_app::sync::Signing, AppError> {
        Ok(rpt_sign::signing(
            SignEnv::from_process(),
            self.profiles.clone(),
        ))
    }
}

/// The HTTPS credentials of the keychain, for every network call of the app (push, pull, fetch,
/// clone): what the user typed into the credentials form, never a file.
pub fn credentials() -> StoredCredentials<'static> {
    StoredCredentials { store: store() }
}

/// Replaces the OS keychain (tests; once, before the first command).
pub fn set_secret_store(store: Box<dyn SecretStore + Send + Sync>) {
    let _ = STORE.set(store);
}

pub(crate) fn store() -> &'static dyn SecretStore {
    STORE.get_or_init(|| Box::new(sync::keychain())).as_ref()
}

/// The config folder, as `builder()` uses it: `$RPT_CONFIG_DIR`, else the app's own.
fn config_dir<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    std::env::var_os("RPT_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| app.path().app_config_dir().ok())
}

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("Git failed: {e}"),
    }
}

/// Runs `f` with a [`Writer`] on the working tree of the active tab, on a blocking thread.
///
/// The writer is the one every Git command of the app uses: the profile of the repository
/// (identity, signing), the stored credentials, and the activity guard that makes the background
/// fetch rest while `f` runs. `tabs` is the app's tab state (`app.state::<Tabs>()`);
/// [`Tabs::active_path`] names the working tree. Fails with `not-found` when no tab is open.
/// An add-on that writes to the repository goes through this, not around it.
pub async fn write<R: Runtime, T: Send + 'static>(
    tabs: &Tabs,
    app: &AppHandle<R>,
    f: impl FnOnce(&Writer<'_>, &Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let path = tabs.active_path()?;
    let config = config_dir(app);
    let profiles = app.try_state::<Arc<Profiles>>().map(|p| Arc::clone(&p));
    // The background fetch (strand C) rests on this repository while the action runs.
    let busy = app
        .try_state::<Workspace>()
        .map(|ws| ws.activity().begin(&path.to_string_lossy()));
    tauri::async_runtime::spawn_blocking(move || {
        let _busy = busy;
        let credentials = credentials();
        let sign = Sign {
            profiles: profiles
                .as_ref()
                .map(|p| Arc::clone(p) as Arc<dyn ProfileLookup>),
        };
        let identity = sync::app_identity(config.as_deref());
        let finish = |worktree: &Path| {
            if let Some(p) = &profiles {
                p.finish_commit(worktree);
            }
        };
        let writer = Writer {
            profiles: profiles.as_deref().map(|p| p as &dyn ProfileLookup),
            committed: Some(&finish),
            signer: Some(&sign),
            credentials: &credentials,
            identity,
            unsaved: false,
        };
        f(&writer, &path)
    })
    .await
    .map_err(failed)?
}

/// Runs `f` on the active working tree on a blocking thread (no writer needed).
async fn on_active<T: Send + 'static>(
    tabs: &Tabs,
    f: impl FnOnce(&Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let path = tabs.active_path()?;
    tauri::async_runtime::spawn_blocking(move || f(&path))
        .await
        .map_err(failed)?
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(failed)?
}

#[tauri::command]
pub async fn git_plan<R: Runtime>(
    action: GitAction,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<GitPlan, AppError> {
    write(&tabs, &app, move |w, p| w.plan(p, &action)).await
}

#[tauri::command]
pub async fn git_apply<R: Runtime>(
    action: GitAction,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<GitActionResult, AppError> {
    write(&tabs, &app, move |w, p| w.apply(p, &action)).await
}

#[tauri::command]
pub async fn git_undo<R: Runtime>(
    id: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<GitActionResult, AppError> {
    // Wave 2: the undo of the operation that holds the entry, itself an operation.
    write(&tabs, &app, move |w, p| w.undo_entry(p, &id)).await
}

#[tauri::command]
pub async fn git_commit<R: Runtime>(
    message: String,
    paths: Vec<String>,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<GitCommit, AppError> {
    write(&tabs, &app, move |w, p| w.commit(p, &message, &paths)).await
}

#[tauri::command]
pub async fn git_commit_staged<R: Runtime>(
    commit: GitStagedCommit,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<GitCommit, AppError> {
    write(&tabs, &app, move |w, p| w.commit_staged(p, &commit)).await
}

#[tauri::command]
pub async fn git_checkout<R: Runtime>(
    branch: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<(), AppError> {
    write(&tabs, &app, move |w, p| w.checkout(p, &branch)).await
}

#[tauri::command]
pub async fn git_create_branch<R: Runtime>(
    name: String,
    checkout: bool,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<(), AppError> {
    write(&tabs, &app, move |w, p| w.create_branch(p, &name, checkout)).await
}

#[tauri::command]
pub async fn git_push<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<(), AppError> {
    write(&tabs, &app, |w, p| w.push(p).map(|_| ())).await
}

#[tauri::command]
pub async fn git_pull<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<GitPullResult, AppError> {
    write(&tabs, &app, |w, p| w.pull(p)).await
}

#[tauri::command]
pub async fn git_conflict<R: Runtime>(
    path: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<GitConflict, AppError> {
    write(&tabs, &app, move |w, p| w.conflict(p, &path)).await
}

#[tauri::command]
pub async fn git_resolve<R: Runtime>(
    path: String,
    resolution: GitResolution,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<(), AppError> {
    write(&tabs, &app, move |w, p| w.resolve(p, &path, resolution)).await
}

#[tauri::command]
pub async fn git_resolve_text<R: Runtime>(
    path: String,
    text: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<(), AppError> {
    write(&tabs, &app, move |w, p| w.resolve_text(p, &path, &text)).await
}

/// Who the next commit is by (`None`: the commit form asks).
#[tauri::command]
pub async fn git_identity<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<Option<GitIdentity>, AppError> {
    write(&tabs, &app, |w, p| w.identity(p)).await
}

#[tauri::command]
pub async fn git_set_identity<R: Runtime>(
    identity: GitIdentity,
    app: AppHandle<R>,
) -> Result<(), AppError> {
    let config = config_dir(&app)
        .ok_or_else(|| AppError::not_found("the app has no config folder for the identity"))?;
    blocking(move || sync::set_identity(&config, &identity)).await
}

#[tauri::command]
pub async fn git_has_credentials(host: String) -> Result<bool, AppError> {
    blocking(move || sync::has_credentials(store(), &host)).await
}

#[tauri::command]
pub async fn git_set_credentials(
    host: String,
    username: String,
    password: String,
) -> Result<(), AppError> {
    blocking(move || sync::set_credentials(store(), &host, &username, &password)).await
}

#[tauri::command]
pub async fn git_delete_credentials(host: String) -> Result<(), AppError> {
    blocking(move || sync::delete_credentials(store(), &host)).await
}

#[tauri::command]
pub async fn git_scan(
    paths: Vec<String>,
    tabs: State<'_, Tabs>,
) -> Result<serde_json::Value, AppError> {
    let found = on_active(&tabs, move |p| sync::scan(p, &paths)).await?;
    serde_json::to_value(found).map_err(failed)
}

#[tauri::command]
pub async fn git_config<R: Runtime>(
    key: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<Option<String>, AppError> {
    let home = app.path().home_dir().ok();
    on_active(&tabs, move |p| sync::config(p, &key, home.as_deref())).await
}

#[tauri::command]
pub async fn review_repo(tabs: State<'_, Tabs>) -> Result<serde_json::Value, AppError> {
    let repo = on_active(&tabs, sync::review_repo).await?;
    serde_json::to_value(repo).map_err(failed)
}

#[tauri::command]
pub async fn review_has_token(host: String) -> Result<bool, AppError> {
    blocking(move || sync::has_token(store(), &host)).await
}

#[tauri::command]
pub async fn review_set_token(host: String, token: String) -> Result<(), AppError> {
    blocking(move || sync::set_token(store(), &host, &token)).await
}

#[tauri::command]
pub async fn review_delete_token(host: String) -> Result<(), AppError> {
    blocking(move || sync::delete_token(store(), &host)).await
}

/// The Git host and project of `origin` of the working tree, or the explanation of what is missing.
fn host_of(p: &Path) -> Result<ReviewRepo, AppError> {
    sync::review_repo(p)?.ok_or_else(|| {
        AppError::not_found(
            "the origin of this repository is on no Git host the app knows (add it under Settings, Hosts)",
        )
    })
}

#[tauri::command]
pub async fn review_create(
    pull: serde_json::Value,
    tabs: State<'_, Tabs>,
) -> Result<serde_json::Value, AppError> {
    let pull: NewPullRequest = serde_json::from_value(pull)
        .map_err(|e| AppError::invalid(format!("not a pull request: {e}")))?;
    let made = on_active(&tabs, move |p| {
        let repo = host_of(p)?;
        sync::create_pull_request_in(p, &repo, store(), &pull)
    })
    .await?;
    serde_json::to_value(made).map_err(failed)
}

/// The open pull requests of the Git host of `origin`, with the token from the keychain.
/// Read-only (undo class: `READ_ONLY`).
#[tauri::command]
pub async fn review_list(tabs: State<'_, Tabs>) -> Result<serde_json::Value, AppError> {
    let pulls = on_active(&tabs, |p| sync::review_list(&host_of(p)?, store())).await?;
    serde_json::to_value(pulls).map_err(failed)
}

/// Opens pull request `number` for review: fetches its head into RepoTailor's own review ref, no
/// checkout (`READ_ONLY`: only `refs/repotailor/review/…`, which every open overwrites).
#[tauri::command]
pub async fn review_open(
    number: u64,
    tabs: State<'_, Tabs>,
) -> Result<serde_json::Value, AppError> {
    let session = on_active(&tabs, move |p| {
        sync::review_open(p, &host_of(p)?, store(), number)
    })
    .await?;
    serde_json::to_value(session).map_err(failed)
}

/// The comments of pull request `number` (`READ_ONLY`).
#[tauri::command]
pub async fn review_comments(
    number: u64,
    tabs: State<'_, Tabs>,
) -> Result<serde_json::Value, AppError> {
    let comments = on_active(&tabs, move |p| {
        sync::review_comments(&host_of(p)?, store(), number)
    })
    .await?;
    serde_json::to_value(comments).map_err(failed)
}

/// The CI status of pull request `number` (`READ_ONLY`).
#[tauri::command]
pub async fn review_ci(number: u64, tabs: State<'_, Tabs>) -> Result<serde_json::Value, AppError> {
    let ci = on_active(&tabs, move |p| {
        sync::review_ci(&host_of(p)?, store(), number)
    })
    .await?;
    serde_json::to_value(ci).map_err(failed)
}

/// Posts one line comment on pull request `number`. Outward-facing: others see it on the Git
/// host and it cannot be taken back from here (undo class `Remote`, like `review_create`), so
/// only the user's own action in the kit's review view calls it.
#[tauri::command]
pub async fn review_comment(
    number: u64,
    comment: serde_json::Value,
    tabs: State<'_, Tabs>,
) -> Result<serde_json::Value, AppError> {
    let comment: NewReviewComment = serde_json::from_value(comment)
        .map_err(|e| AppError::invalid(format!("not a comment: {e}")))?;
    let made = on_active(&tabs, move |p| {
        sync::review_comment(&host_of(p)?, store(), number, &comment)
    })
    .await?;
    serde_json::to_value(made).map_err(failed)
}
