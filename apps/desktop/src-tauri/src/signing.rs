// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 1, strand D: the commands of this strand. Interface commit: every command is
//! registered and answers `unsupported`; the strand replaces the bodies (and keeps the names,
//! argument names and types: the TypeScript side calls them).

use gt_app::AppError;
use gt_app::git::types::signing::GitSignatureCheck;
use gt_app::signing::{AllowedSigner, GpgKey, SigningCapabilities};

#[tauri::command]
pub async fn signing_capabilities() -> Result<SigningCapabilities, AppError> {
    Err(AppError::not_yet("D", "signing_capabilities"))
}

#[tauri::command]
pub async fn signing_gpg_keys() -> Result<Vec<GpgKey>, AppError> {
    Err(AppError::not_yet("D", "signing_gpg_keys"))
}

#[tauri::command]
pub async fn signing_allowed_signers() -> Result<Vec<AllowedSigner>, AppError> {
    Err(AppError::not_yet("D", "signing_allowed_signers"))
}

#[tauri::command]
pub async fn signing_allow_signer(signer: AllowedSigner) -> Result<Vec<AllowedSigner>, AppError> {
    let _ = &signer;
    Err(AppError::not_yet("D", "signing_allow_signer"))
}

#[tauri::command]
pub async fn signing_remove_signer(
    principal: String,
    public_key: String,
) -> Result<Vec<AllowedSigner>, AppError> {
    let _ = &principal;
    let _ = &public_key;
    Err(AppError::not_yet("D", "signing_remove_signer"))
}

#[tauri::command]
pub async fn git_verify(oids: Vec<String>) -> Result<Vec<GitSignatureCheck>, AppError> {
    let _ = &oids;
    Err(AppError::not_yet("D", "git_verify"))
}
