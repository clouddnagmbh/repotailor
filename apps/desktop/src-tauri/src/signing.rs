// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, strand D: signing settings and signature checks (`rpt-sign`).
//!
//! The settings commands read the user's global Git configuration and the files it names (the
//! allowed signers, `gpg`'s keys); `git_verify` checks commits of the active tab as `git
//! verify-commit` does. Each runs on a blocking thread (`gpg` is a program, files are read).
//! Signing itself happens inside the commit writers (`rpt_sign::open`), not here.

use rpt_app::AppError;
use rpt_app::git::types::signing::GitSignatureCheck;
use rpt_app::signing::{AllowedSigner, GpgKey, SigningCapabilities, SigningService as _};
use rpt_sign::{Service, SignEnv};
use tauri::State;

use crate::tabs::Tabs;

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::Io {
            message: format!("signing failed: {e}"),
        })?
}

fn service() -> Service {
    Service::new(SignEnv::from_process())
}

#[tauri::command]
pub async fn signing_capabilities() -> Result<SigningCapabilities, AppError> {
    blocking(|| service().capabilities()).await
}

#[tauri::command]
pub async fn signing_gpg_keys() -> Result<Vec<GpgKey>, AppError> {
    blocking(|| service().gpg_keys()).await
}

#[tauri::command]
pub async fn signing_allowed_signers() -> Result<Vec<AllowedSigner>, AppError> {
    blocking(|| service().allowed_signers()).await
}

#[tauri::command]
pub async fn signing_allow_signer(signer: AllowedSigner) -> Result<Vec<AllowedSigner>, AppError> {
    blocking(move || service().allow_signer(&signer)).await
}

#[tauri::command]
pub async fn signing_remove_signer(
    principal: String,
    public_key: String,
) -> Result<Vec<AllowedSigner>, AppError> {
    blocking(move || service().remove_signer(&principal, &public_key)).await
}

/// The signature state of each commit of the active tab (`GitApi.verify`).
#[tauri::command]
pub async fn git_verify(
    oids: Vec<String>,
    tabs: State<'_, Tabs>,
) -> Result<Vec<GitSignatureCheck>, AppError> {
    let path = tabs.active_path()?;
    blocking(move || rpt_sign::verify(&path, SignEnv::from_process(), &oids)).await
}
