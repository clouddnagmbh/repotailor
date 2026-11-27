// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! The `sap` plugin (wave 4, strand G; interface): structure diff for SAP development files,
//! differ ids `cds`, `ui5-view`, `i18n`, `abapgit` (see `manifest.json`). Plugin API v1, no
//! imports. Until strand G lands every call answers an error, so the diff view falls back to the
//! line diff with a notice; the plugin is not bundled yet (strand G adds it to
//! `scripts/build-plugins.mjs` and `crates/gt-plugins/src/bundled.rs`).

use gt_plugin_sdk::{Answer, Call};

gt_plugin_sdk::export!(manifest = "manifest.json", handler = handle);

/// The differ ids of this plugin, as in `manifest.json`.
pub const DIFFERS: &[&str] = &["cds", "ui5-view", "i18n", "abapgit"];

fn handle(call: Call) -> Result<Answer, String> {
    match call {
        Call::Diff { differ, .. } if DIFFERS.contains(&differ.as_str()) => Err(format!(
            "the {differ} structure is not available yet (wave 4, strand G)"
        )),
        Call::Diff { differ, .. } => Err(format!("this plugin has no differ {differ}")),
        Call::Merge { merger, .. } => Err(format!("this plugin has no merger {merger}")),
    }
}
