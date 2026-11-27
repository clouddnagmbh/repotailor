// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! `gittailor mcp [<path>]`: the MCP server of Free over stdio (wave 4, strand F; interface).
//!
//! JSON-RPC 2.0, one message per line (pattern of `rt mcp` in RequestTailor, written anew here):
//! `initialize` negotiates one of [`PROTOCOL_VERSIONS`], `tools/list` answers [`TOOLS`] (every
//! one `readOnlyHint: true`), `tools/call` runs one and answers with text and
//! `structuredContent` in the serde type of the `gt-app` function. The server sees only the
//! repository given at start (and its worktrees); every outgoing line is masked (findings of
//! `tk-scan` and stored secrets become `***`). Writing tools are Pro (wave 6, B).

use std::io::{BufRead, Write};
use std::path::Path;

/// Newest first; the client's version is taken when listed, else the newest.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;

/// One read-only tool: its name, the strand whose `gt-app` function it calls, one line for the
/// client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tool {
    pub name: &'static str,
    pub strand: &'static str,
    pub description: &'static str,
}

const fn tool(name: &'static str, strand: &'static str, description: &'static str) -> Tool {
    Tool {
        name,
        strand,
        description,
    }
}

/// The tools of Free (docs/wellen/welle-4.md). All read.
pub const TOOLS: &[Tool] = &[
    tool(
        "repo_status",
        "F",
        "Working copy of the repository: branch, changed files, operation in progress",
    ),
    tool("log", "F", "Commits of a revision, newest first"),
    tool("show_commit", "F", "One commit with its changed files"),
    tool(
        "diff",
        "F",
        "Diff of a file between two revisions or against the working tree",
    ),
    tool("blame", "F", "Who changed each line of a file last"),
    tool(
        "branches",
        "F",
        "Local and remote branches with upstream and ahead/behind",
    ),
    tool(
        "search_history",
        "F",
        "Commits whose message, author or changes match",
    ),
    tool(
        "timeline",
        "F",
        "GitTailor's operations and snapshots (the time machine)",
    ),
    tool(
        "conflict_forecast",
        "F",
        "Files that would conflict with the upstream or the default branch",
    ),
    tool(
        "explain_command",
        "A",
        "Explain a Git command line without running it",
    ),
    tool("team_rules", "D", "The team rules of .gittailor.yml"),
    tool(
        "maintenance_report",
        "B",
        "Branches to tidy up, large files, health findings",
    ),
];

/// Serves `input` → `output` for the repository at `repo` until `input` ends; returns the exit
/// code. Interface stub: refuses to start until strand F lands.
pub fn serve(
    repo: &Path,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let _ = (repo, input, output);
    let _ = writeln!(
        stderr,
        "gittailor: {}",
        gt_app::AppError::coming(4, "F", "The MCP server")
    );
    crate::EXIT_USAGE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_are_unique_snake_case_and_read_only_by_construction() {
        let mut seen = std::collections::HashSet::new();
        for t in TOOLS {
            assert!(seen.insert(t.name), "{} twice", t.name);
            assert!(
                t.name.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{}",
                t.name
            );
        }
        assert_eq!(PROTOCOL_VERSIONS[0], "2025-06-18");
    }
}
