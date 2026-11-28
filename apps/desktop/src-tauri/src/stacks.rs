// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand C: stacked branches and git-flow (`rpt_app::stacks::StackService`,
//! `rpt_app::flow::FlowService`). Every command acts on the active tab and runs on a blocking
//! thread with the same writer as the commit and sync commands (profile, signing, credentials);
//! writes are operations of the operation log, so the shared undo takes them back. The pull
//! request chain is the only command that talks to the Git host, with the token of the keychain.

use std::path::Path;

use rpt_app::AppError;
use rpt_app::dryrun::DryRun;
use rpt_app::flow::{FlowConfig, FlowRequest, FlowService, GitFlow};
use rpt_app::oplog::OperationResult;
use rpt_app::stacks::{GitStacks, StackList, StackPullRequest, StackService};
use rpt_app::sync::Writer;
use tauri::{AppHandle, Runtime, State};

use crate::sync::{store, write};
use crate::tabs::Tabs;

async fn with_stacks<R: Runtime, T: Send + 'static>(
    tabs: &Tabs,
    app: &AppHandle<R>,
    f: impl FnOnce(&GitStacks<'_, '_>, &Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    write(tabs, app, move |w: &Writer<'_>, p| {
        f(
            &GitStacks {
                writer: w,
                store: store(),
                pusher: None,
            },
            p,
        )
    })
    .await
}

async fn with_flow<R: Runtime, T: Send + 'static>(
    tabs: &Tabs,
    app: &AppHandle<R>,
    f: impl FnOnce(&GitFlow<'_, '_>, &Path) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    write(tabs, app, move |w: &Writer<'_>, p| {
        f(&GitFlow { writer: w }, p)
    })
    .await
}

#[tauri::command]
pub async fn stacks_list<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<StackList, AppError> {
    with_stacks(&tabs, &app, |s, p| s.list(p)).await
}

#[tauri::command]
pub async fn stacks_track<R: Runtime>(
    branch: String,
    parent: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<StackList, AppError> {
    with_stacks(&tabs, &app, move |s, p| s.track(p, &branch, &parent)).await
}

#[tauri::command]
pub async fn stacks_untrack<R: Runtime>(
    branch: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<StackList, AppError> {
    with_stacks(&tabs, &app, move |s, p| s.untrack(p, &branch)).await
}

#[tauri::command]
pub async fn stacks_create<R: Runtime>(
    name: String,
    parent: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    with_stacks(&tabs, &app, move |s, p| s.create(p, &name, &parent)).await
}

#[tauri::command]
pub async fn stacks_restack_plan<R: Runtime>(
    from: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<DryRun, AppError> {
    with_stacks(&tabs, &app, move |s, p| s.restack_plan(p, &from)).await
}

#[tauri::command]
pub async fn stacks_restack<R: Runtime>(
    from: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    with_stacks(&tabs, &app, move |s, p| s.restack(p, &from)).await
}

#[tauri::command]
pub async fn stacks_push<R: Runtime>(
    branch: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    with_stacks(&tabs, &app, move |s, p| s.push(p, &branch)).await
}

#[tauri::command]
pub async fn stacks_pull_requests<R: Runtime>(
    branch: String,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<Vec<StackPullRequest>, AppError> {
    with_stacks(&tabs, &app, move |s, p| s.pull_requests(p, &branch)).await
}

#[tauri::command]
pub async fn flow_config<R: Runtime>(
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<FlowConfig, AppError> {
    with_flow(&tabs, &app, |s, p| s.config(p)).await
}

#[tauri::command]
pub async fn flow_init<R: Runtime>(
    config: FlowConfig,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    with_flow(&tabs, &app, move |s, p| s.init(p, &config)).await
}

#[tauri::command]
pub async fn flow_start<R: Runtime>(
    request: FlowRequest,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    with_flow(&tabs, &app, move |s, p| s.start(p, &request)).await
}

#[tauri::command]
pub async fn flow_finish<R: Runtime>(
    request: FlowRequest,
    tabs: State<'_, Tabs>,
    app: AppHandle<R>,
) -> Result<OperationResult, AppError> {
    with_flow(&tabs, &app, move |s, p| s.finish(p, &request)).await
}
