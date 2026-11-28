// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 5: the feature switch (`gt_app::features`) as a Tauri command. Reads only.

use gt_app::AppError;

/// `false` without an installed gate and for an invalid id.
#[tauri::command]
pub async fn features_enabled(feature: String) -> Result<bool, AppError> {
    Ok(gt_app::features::enabled(&feature))
}
