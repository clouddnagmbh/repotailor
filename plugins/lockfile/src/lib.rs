// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The `lockfile` plugin: merges `package-lock.json`, `yarn.lock`, `pnpm-lock.yaml` and
//! `Cargo.lock` entry by entry (merger ids `npm`, `yarn`, `pnpm`, `cargo`). Both sides may add,
//! remove and change different packages freely; a conflict is left only where both sides
//! changed the same package differently, and then the answer says how to regenerate the file.

pub mod blocks;
pub mod npm;
pub mod text;

use rpt_plugin_sdk::{Answer, Call, MergeReply};

rpt_plugin_sdk::export!(manifest = "manifest.json", handler = handle);

fn handle(call: Call) -> Result<Answer, String> {
    match call {
        Call::Merge {
            merger,
            base,
            ours,
            theirs,
            ..
        } => merge(&merger, base.as_deref().unwrap_or(""), &ours, &theirs).map(Answer::Merge),
        Call::Diff { differ, .. } => Err(format!("this plugin has no differ {differ}")),
    }
}

/// Merges one lock file of the kind `merger` names.
pub fn merge(merger: &str, base: &str, ours: &str, theirs: &str) -> Result<MergeReply, String> {
    let (merged, conflicts, regenerate) = match merger {
        "npm" => {
            let o = npm::merge(base, ours, theirs)?;
            (o.text, o.conflicts, "npm install")
        }
        "yarn" => {
            let o = text::yarn(base, ours, theirs);
            (o.text, o.conflicts, "yarn install")
        }
        "pnpm" => {
            let o = text::pnpm(base, ours, theirs);
            (o.text, o.conflicts, "pnpm install")
        }
        "cargo" => {
            let o = text::cargo(base, ours, theirs);
            // The result has to be a lock file Cargo reads.
            toml::from_str::<toml::Table>(&o.text)
                .map_err(|e| format!("the merge is not valid TOML: {e}"))?;
            (o.text, o.conflicts, "cargo update -w")
        }
        other => return Err(format!("this plugin has no merger {other}")),
    };
    let hint = (!conflicts.is_empty()).then(|| {
        format!(
            "Both sides changed {} differently. Keep one side and regenerate the lock file with `{regenerate}`.",
            conflicts.join(", ")
        )
    });
    Ok(MergeReply {
        merged: Some(merged),
        conflicts,
        hint,
    })
}
