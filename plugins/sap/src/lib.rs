// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The `sap` plugin (wave 4, strand G): structure diff for SAP development files, differ ids
//! `cds`, `ui5-view`, `i18n`, `abapgit` (see `manifest.json`). Plugin API v1, no imports. Every
//! format is read into the neutral [`model::Item`] list and diffed by [`model::diff_files`]; a
//! file that cannot be read answers an error and the app falls back to the line diff.

use rpt_plugin_sdk::{Answer, Call, DiffReply, StructureNode};

pub mod abap;
pub mod cds;
pub mod model;
pub mod props;
pub mod ui5;
mod xml;

use model::Item;

rpt_plugin_sdk::export!(manifest = "manifest.json", handler = handle);

/// The differ ids of this plugin, as in `manifest.json`.
pub const DIFFERS: &[&str] = &["cds", "ui5-view", "i18n", "abapgit"];

fn handle(call: Call) -> Result<Answer, String> {
    match call {
        Call::Diff {
            differ,
            path,
            old,
            new,
        } => Ok(Answer::Diff(DiffReply {
            nodes: diff_files(&differ, &path, old.as_deref(), new.as_deref())?,
        })),
        Call::Merge { merger, .. } => Err(format!("this plugin has no merger {merger}")),
    }
}

fn read(differ: &str, path: &str, text: Option<&str>) -> Result<Vec<Item>, String> {
    let Some(text) = text else {
        return Ok(Vec::new());
    };
    match differ {
        "cds" => Ok(cds::parse(text)),
        "ui5-view" => ui5::parse(text),
        "i18n" => Ok(props::parse(text)),
        "abapgit" if path.to_lowercase().ends_with(".abap") => Ok(abap::parse_source(text)),
        "abapgit" => abap::parse_xml(text),
        other => Err(format!("this plugin has no differ {other}")),
    }
}

/// The structure diff of a file; `None` is a side where the file does not exist.
pub fn diff_files(
    differ: &str,
    path: &str,
    old: Option<&str>,
    new: Option<&str>,
) -> Result<Vec<StructureNode>, String> {
    let (old, new) = (read(differ, path, old)?, read(differ, path, new)?);
    Ok(model::diff_files(&old, &new))
}
