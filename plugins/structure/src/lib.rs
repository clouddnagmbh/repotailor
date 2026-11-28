// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The `structure` plugin: JSON, YAML, XML, CSV and TOML as a tree of changed keys, elements
//! and rows (differ ids `json`, `yaml`, `xml`, `csv`, `toml`). Reformatting is no change:
//! when only the layout differs, the diff is one `reformatted` node.

mod diff;
mod formats;
mod json;
mod notebook;
mod tree;

use rpt_plugin_sdk::{Answer, Call, DiffReply, StructureChange, StructureNode};
use tree::Tree;

rpt_plugin_sdk::export!(manifest = "manifest.json", handler = handle);

fn handle(call: Call) -> Result<Answer, String> {
    match call {
        Call::Diff {
            differ, old, new, ..
        } => diff_files(&differ, old.as_deref(), new.as_deref())
            .map(|nodes| Answer::Diff(DiffReply { nodes })),
        Call::Merge { merger, .. } => Err(format!("this plugin has no merger {merger}")),
    }
}

fn parse(differ: &str, text: &str) -> Result<Tree, String> {
    match differ {
        "json" => json::parse(text),
        "yaml" => formats::yaml(text),
        "xml" => formats::xml(text),
        "csv" => formats::csv(text, b','),
        "tsv" => formats::csv(text, b'\t'),
        "toml" => formats::toml(text),
        other => Err(format!("this plugin has no differ {other}")),
    }
}

/// The structure diff of two versions of a file (`None`: the file is not there).
pub fn diff_files(
    differ: &str,
    old: Option<&str>,
    new: Option<&str>,
) -> Result<Vec<StructureNode>, String> {
    if differ == "notebook" {
        let nodes = notebook::diff(old, new)?;
        return Ok(if nodes.is_empty() && old != new {
            vec![formatting_only()]
        } else {
            nodes
        });
    }
    let (a, b) = (
        old.map(|t| parse(differ, t))
            .transpose()
            .map_err(|e| format!("before: {e}"))?,
        new.map(|t| parse(differ, t))
            .transpose()
            .map_err(|e| format!("after: {e}"))?,
    );
    let nodes = diff::diff(a.as_ref(), b.as_ref());
    if nodes.is_empty() && old != new {
        return Ok(vec![formatting_only()]);
    }
    Ok(nodes)
}

fn formatting_only() -> StructureNode {
    StructureNode {
        change: StructureChange::Reformatted,
        label: "(formatting only)".into(),
        address: String::new(),
        old: None,
        new: None,
        before: None,
        after: None,
        children: Vec::new(),
        hidden: false,
    }
}
