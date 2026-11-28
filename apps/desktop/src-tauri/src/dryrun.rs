// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 2, strand C: dry runs in memory (`rpt_app::dryrun`), acting on the active tab. Only
//! `dryrun_accept` writes; running and discarding touch memory only. The dry runs live in the
//! managed [`DryRuns`] (managed on first use); every command first drops those of other repositories (a tab switch
//! drops them). A dry run opens the repository as a write does (secret scanner, the profile's
//! identity, strand D's signing), so the previewed commit ids are the ones accepting writes;
//! accepting holds the activity guard like every write and is recorded in the operation log.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rpt_app::AppError;
use rpt_app::dryrun::{DryRun, DryRunService, DryRuns, GitDryRun, Repo, WriteRepos};
use rpt_app::git::types::actions::{GitAction, GitUndoEntry};
use rpt_app::git::types::{GitDiff, GitIdentity};
use rpt_app::oplog::{
    Operation, OperationLog, OperationResult, OperationStart, PendingOperation, Recovery,
    RecoveryChoice,
};
use rpt_app::profiles::{Profile, ProfileLookup, Profiles};
use rpt_app::sync::{self, SignerSource, Writer};
use rpt_sign::SignEnv;
use tauri::{AppHandle, Manager as _, Runtime, State};

use crate::repos::Workspace;
use crate::tabs::Tabs;

/// Strand D's signing, as `sync.rs` uses it.
struct Sign {
    profiles: Option<Arc<dyn ProfileLookup>>,
}

impl SignerSource for Sign {
    fn signing(&self, _: &Path, _: Option<&Profile>) -> Result<rpt_app::sync::Signing, AppError> {
        Ok(rpt_sign::signing(
            SignEnv::from_process(),
            self.profiles.clone(),
        ))
    }
}

/// Repositories opened as the app's writes open them.
struct AppRepos {
    profiles: Option<Arc<Profiles>>,
    identity: Option<GitIdentity>,
}

impl WriteRepos for AppRepos {
    fn open(&self, worktree: &Path) -> Result<Repo, AppError> {
        let sign = Sign {
            profiles: self
                .profiles
                .as_ref()
                .map(|p| Arc::clone(p) as Arc<dyn ProfileLookup>),
        };
        Writer {
            profiles: self.profiles.as_deref().map(|p| p as &dyn ProfileLookup),
            committed: None,
            signer: Some(&sign),
            // Nothing a dry run does goes to the network.
            credentials: &rpt_app::workspace::NoCredentials,
            identity: self.identity.clone(),
            unsaved: false,
        }
        .open(worktree)
    }
    fn identity(&self) -> Option<GitIdentity> {
        self.identity.clone()
    }
    fn committed(&self, worktree: &Path) {
        if let Some(p) = &self.profiles {
            p.finish_commit(worktree);
        }
    }
}

/// Until strand A manages the real `GitOperationLog` as `Arc<dyn OperationLog>`: the kit's
/// journal entry and backup ref of an accepted dry run are its undo; nothing else is recorded.
struct JournalOnly;

impl OperationLog for JournalOnly {
    fn begin(&self, _: &Path, start: OperationStart) -> Result<PendingOperation, AppError> {
        Ok(PendingOperation {
            id: String::new(),
            start,
            time: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
            worktree: rpt_app::oplog::MAIN_WORKTREE.into(),
            snapshot: None,
            kit_undo: Vec::new(),
        })
    }
    fn step(&self, p: &mut PendingOperation, undo: Option<&GitUndoEntry>) -> Result<(), AppError> {
        p.kit_undo.extend(undo.map(|u| u.id.clone()));
        Ok(())
    }
    fn finish(&self, p: PendingOperation, summary: &str) -> Result<Operation, AppError> {
        Ok(Operation {
            id: p.kit_undo.first().cloned().unwrap_or_default(),
            action: p.start.action,
            summary: summary.into(),
            time: p.time,
            source: p.start.source,
            worktree: p.worktree,
            refs: Vec::new(),
            files: Vec::new(),
            snapshot: None,
            undoable: !p.kit_undo.is_empty(),
            kit_undo: p.kit_undo,
            actor: None,
            undoes: None,
            interrupted: false,
            stale: None,
        })
    }
    fn list(&self, _: &Path, _: Option<&str>, _: u32) -> Result<Vec<Operation>, AppError> {
        Ok(Vec::new())
    }
    fn get(&self, _: &Path, _: &str) -> Result<Option<Operation>, AppError> {
        Ok(None)
    }
    fn recovery(&self, _: &Path) -> Result<Option<Recovery>, AppError> {
        Ok(None)
    }
    fn resolve_recovery(
        &self,
        _: &Path,
        _: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError> {
        Ok(None)
    }
}

/// The config folder, as `builder()` uses it.
fn config_dir<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    std::env::var_os("RPT_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| app.path().app_config_dir().ok())
}

/// Runs `f` on the app's dry-run service for the active tab, on a blocking thread.
///
/// The service is the one the `dryrun_*` commands use: its state (`Arc<DryRuns>`) is managed by
/// the app on first use, so an add-on that plans a dry run here and one that accepts it through
/// the commands (or the other way round) see the same runs. `writes` says whether `f` may write
/// (accepting a run writes, planning does not); the service writes through the app's writer
/// ([`crate::sync::write`] rules: profile, signing, credentials, activity guard). Dry runs of
/// other repositories are dropped when another tab became active. Fails with `not-found` when no
/// tab is open.
pub async fn with_service<R: Runtime, T: Send + 'static>(
    tabs: &Tabs,
    app: &AppHandle<R>,
    writes: bool,
    f: impl FnOnce(&dyn DryRunService, &Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let path = tabs.active_path()?;
    // Managed on first use (`manage` keeps the first one when two calls race).
    if app.try_state::<Arc<DryRuns>>().is_none() {
        app.manage(Arc::new(DryRuns::new()));
    }
    let runs = Arc::clone(&app.state::<Arc<DryRuns>>());
    // Dry runs of other repositories are dropped: another tab became active.
    runs.keep_only(Some(&path));
    let repos = AppRepos {
        profiles: app.try_state::<Arc<Profiles>>().map(|p| Arc::clone(&p)),
        identity: sync::app_identity(config_dir(app).as_deref()),
    };
    let log: Arc<dyn OperationLog> = app
        .try_state::<Arc<dyn OperationLog>>()
        .map(|l| Arc::clone(&l))
        .unwrap_or_else(|| Arc::new(JournalOnly));
    let busy = writes
        .then(|| {
            app.try_state::<Workspace>()
                .map(|ws| ws.activity().begin(&path.to_string_lossy()))
        })
        .flatten();
    tauri::async_runtime::spawn_blocking(move || {
        let _busy = busy;
        let service = GitDryRun {
            runs: &runs,
            repos: &repos,
            log: log.as_ref(),
        };
        f(&service, &path)
    })
    .await
    .map_err(|e| AppError::Git {
        message: format!("Git failed: {e}"),
    })?
}

#[tauri::command]
pub async fn dryrun_run<R: Runtime>(
    action: GitAction,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<DryRun, AppError> {
    with_service(&tabs, &app, false, move |s, p| s.run(p, &action)).await
}

#[tauri::command]
pub async fn dryrun_file_diff<R: Runtime>(
    id: String,
    path: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<GitDiff, AppError> {
    with_service(&tabs, &app, false, move |s, p| s.file_diff(p, &id, &path)).await
}

#[tauri::command]
pub async fn dryrun_accept<R: Runtime>(
    id: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    with_service(&tabs, &app, true, move |s, p| s.accept(p, &id)).await
}

#[tauri::command]
pub async fn dryrun_discard<R: Runtime>(
    id: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<(), AppError> {
    with_service(&tabs, &app, false, move |s, p| s.discard(p, &id)).await
}
