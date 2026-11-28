// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 5: the feature switch (`rpt_app::features`) as a Tauri command. Reads only.

use rpt_app::AppError;

/// `false` without an installed gate and for an invalid id.
#[tauri::command]
pub async fn features_enabled(feature: String) -> Result<bool, AppError> {
    Ok(rpt_app::features::enabled(&feature))
}
