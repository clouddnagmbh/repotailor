// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 7, strand D: "Open in GitTailor" and `gittailor://` links (`gt_app::open::OpenService`).
//! Interface stubs: parsing answers `unsupported` ("wave 7, strand D") until the strand fills the
//! bodies; names, argument names and types stay. Both commands are in `READ_ONLY`: a link only
//! asks the window to show something (`open://link`), and a pending call is a queue of the app,
//! not state of a repository.

use gt_app::AppError;
use gt_app::open::{DeepLink, OpenService as _, Opener};

/// Reads a `gittailor://` link without acting on it.
#[tauri::command]
pub fn open_parse_link(link: String) -> Result<DeepLink, AppError> {
    Opener.parse(&link)
}

/// The calls that arrived before the window listened; the queue is emptied.
#[tauri::command]
pub fn open_take_pending() -> Result<Vec<DeepLink>, AppError> {
    Opener.take_pending()
}
