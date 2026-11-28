// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! `gittailor`, the command line of GitTailor, and `gittailor mcp`, its read-only MCP server
//! (wave 4, strand F; interface). Both call only `gt-app` (product principle 6) and answer with
//! `--json` (or the MCP `structuredContent`) in the same serde types as the desktop commands.
//!
//! The rules (docs/wellen/welle-4.md, decisions 7 and 8):
//! - Writes are the operations of Free with [`gt_app::oplog::OperationSource::Cli`]: the plan
//!   is printed, then confirmed on the terminal or by `--yes`; without either nothing changes.
//! - The MCP server only reads (every tool `readOnlyHint: true`); writing tools are Pro.
//! - No network except the Git host (`run` with `fetch`, `pull`, `push`) and the user's AI
//!   provider (`ai`).
//!
//! Until a subcommand's strand lands it answers with [`EXIT_USAGE`] and "not available yet
//! (wave 4, strand X)".

use std::ffi::OsString;
use std::io::Write;

pub mod cmd;
pub mod mask;
pub mod mcp;
pub mod reads;

/// Success.
pub const EXIT_OK: i32 = 0;
/// Refused, or a rule is broken (`rules check` with a `block` violation).
pub const EXIT_REFUSED: i32 = 1;
/// Wrong usage, or not available (yet).
pub const EXIT_USAGE: i32 = 2;

/// One subcommand: its name, the strand that builds it, whether it writes, one line of help.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subcommand {
    pub name: &'static str,
    pub strand: &'static str,
    pub writes: bool,
    /// May reach the Git host (`run` with fetch, pull, push) or the user's AI provider (`ai`);
    /// no other command opens a connection (F-6).
    pub network: bool,
    pub summary: &'static str,
}

const fn sub(
    name: &'static str,
    strand: &'static str,
    writes: bool,
    summary: &'static str,
) -> Subcommand {
    Subcommand {
        name,
        strand,
        writes,
        network: matches!(name.as_bytes(), b"run" | b"ai"),
        summary,
    }
}

/// The subcommands of wave 4 (docs/wellen/welle-4.md, table "gittailor (CLI)").
pub const COMMANDS: &[Subcommand] = &[
    sub(
        "status",
        "F",
        false,
        "Show the working copy (like git status)",
    ),
    sub(
        "log",
        "F",
        false,
        "Show the commit graph of the current branch",
    ),
    sub("show", "F", false, "Show one commit"),
    sub("branches", "F", false, "List local and remote branches"),
    sub(
        "timeline",
        "F",
        false,
        "List operations and snapshots of the time machine",
    ),
    sub("snapshot", "F", true, "Take a time machine snapshot now"),
    sub(
        "restore",
        "F",
        true,
        "Bring the repository back to a point of the timeline",
    ),
    sub("undo", "F", true, "Take the last operation back"),
    sub("redo", "F", true, "Take the last undo back"),
    sub("radar", "F", false, "Show the conflict forecast"),
    sub(
        "explain-command",
        "A",
        false,
        "Explain a Git command line without running it",
    ),
    sub(
        "run",
        "A",
        true,
        "Run a Git command line as a GitTailor operation with undo",
    ),
    sub(
        "maintenance",
        "B",
        true,
        "Branches to tidy up, large files, health; cleanup",
    ),
    sub("practice", "C", true, "List and start practice lessons"),
    sub(
        "rules",
        "D",
        false,
        "Show or check the team rules of .gittailor.yml",
    ),
    sub(
        "ai",
        "E",
        false,
        "Suggest a commit message or explain a commit (your own provider)",
    ),
    sub(
        "mcp",
        "F",
        false,
        "Serve the read-only MCP server over stdio",
    ),
    // Wave 7, strand D: starts the app or notifies the running one; opens, never writes.
    sub(
        "open",
        "D",
        false,
        "Open a folder in GitTailor (starts it or tells the running one)",
    ),
    sub("version", "F", false, "Print the version"),
    sub("help", "F", false, "Print this help"),
];

/// Subcommand (with its first argument where it selects a part) → the desktop command whose
/// `gt-app` function and serde type `--json` shares (F-2, `tests/parity.rs`).
pub const PARITY: &[(&str, &str)] = &[
    ("status", "git_status"),
    ("log", "git_log"),
    ("show", "git_commit_info"),
    ("branches", "git_branches"),
    ("timeline", "tm_timeline"),
    ("radar", "radar_get"),
    ("explain-command", "gitcmd_parse"),
    ("maintenance branches", "maintenance_branches"),
    ("maintenance large-files", "maintenance_large_files"),
    ("maintenance health", "maintenance_health"),
    ("practice list", "practice_lessons"),
    ("practice progress", "practice_progress"),
    ("rules show", "team_rules"),
    ("rules check", "team_check_commit"),
];

/// The options every subcommand understands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Global {
    pub help: bool,
    pub version: bool,
    /// Answer in the serde JSON of the `gt-app` type.
    pub json: bool,
    /// Confirm writes without asking.
    pub yes: bool,
    /// `-C <path>` is not offered: the repository is the current folder or `--repo <path>`.
    pub repo: Option<std::path::PathBuf>,
}

/// A parsed command line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Invocation {
    pub global: Global,
    pub command: Option<String>,
    pub args: Vec<String>,
    /// `--name value` options of the command (`--limit 5`), in order, checked per command.
    pub options: Vec<(String, String)>,
}

/// Parses `args` (without the program name).
pub fn parse(args: Vec<OsString>) -> Result<Invocation, String> {
    use lexopt::prelude::*;
    let mut parser = lexopt::Parser::from_args(args);
    let mut inv = Invocation::default();
    while let Some(arg) = parser.next().map_err(|e| e.to_string())? {
        match arg {
            Short('h') | Long("help") => inv.global.help = true,
            Short('V') | Long("version") => inv.global.version = true,
            Long("json") => inv.global.json = true,
            Short('y') | Long("yes") => inv.global.yes = true,
            Long("repo") => {
                inv.global.repo = Some(parser.value().map_err(|e| e.to_string())?.into())
            }
            Value(v) => {
                let v = v.string().map_err(|e| e.to_string())?;
                if inv.command.is_none() {
                    inv.command = Some(v);
                } else {
                    inv.args.push(v);
                }
            }
            Long(name) => {
                let name = name.to_owned();
                let value = parser
                    .value()
                    .map_err(|_| format!("option --{name} needs a value"))?
                    .string()
                    .map_err(|e| e.to_string())?;
                inv.options.push((name, value));
            }
            other => return Err(other.unexpected().to_string()),
        }
    }
    Ok(inv)
}

pub fn version() -> String {
    format!("gittailor {}", env!("CARGO_PKG_VERSION"))
}

pub fn help() -> String {
    let mut out = format!(
        "{}\nThe command line of GitTailor. Every write is an operation with undo.\n\nUsage: gittailor [--repo <path>] [--json] [--yes] <command> [<args>]\n\nCommands:\n",
        version()
    );
    for c in COMMANDS {
        out.push_str(&format!("  {:<16} {}\n", c.name, c.summary));
    }
    out
}

/// Runs one command line with the real standard input; returns the exit code.
pub fn run(args: Vec<OsString>, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    run_io(args, &mut std::io::stdin().lock(), stdout, stderr)
}

/// [`run`] with the answers to confirmations (and the MCP messages) read from `input`.
pub fn run_io(
    args: Vec<OsString>,
    input: &mut dyn std::io::BufRead,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    gt_app::oplog::set_source(gt_app::oplog::OperationSource::Cli);
    let inv = match parse(args) {
        Ok(inv) => inv,
        Err(e) => {
            let _ = writeln!(stderr, "gittailor: {e}\n\n{}", help());
            return EXIT_USAGE;
        }
    };
    if inv.global.version || (inv.command.as_deref() == Some("version") && !inv.global.help) {
        let _ = writeln!(stdout, "{}", version());
        return EXIT_OK;
    }
    let Some(name) = inv.command.as_deref().filter(|n| *n != "help") else {
        let _ = write!(stdout, "{}", help());
        return EXIT_OK;
    };
    let Some(command) = COMMANDS.iter().find(|c| c.name == name) else {
        let _ = writeln!(stderr, "gittailor: unknown command {name}\n\n{}", help());
        return EXIT_USAGE;
    };
    if inv.global.help {
        let _ = writeln!(
            stdout,
            "gittailor {}: {}\n\nUsage: {}",
            command.name,
            command.summary,
            cmd::usage(command.name)
        );
        return EXIT_OK;
    }
    if command.name == "mcp" {
        let repo = inv
            .args
            .first()
            .map(std::path::PathBuf::from)
            .or(inv.global.repo)
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        gt_app::oplog::set_source(gt_app::oplog::OperationSource::Mcp);
        return mcp::serve(&repo, input, stdout, stderr);
    }
    if command.name == "open" {
        let _ = writeln!(
            stderr,
            "gittailor: {}",
            gt_app::AppError::coming(7, command.strand, "`gittailor open`")
        );
        return EXIT_USAGE;
    }
    cmd::execute(
        &inv,
        command.name,
        &mut cmd::Io {
            input,
            out: stdout,
            err: stderr,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_str(args: &[&str]) -> (i32, String, String) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(
            args.iter().map(OsString::from).collect(),
            &mut out,
            &mut err,
        );
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn help_version_and_unknown() {
        let (code, out, _) = run_str(&["--help"]);
        assert_eq!(code, EXIT_OK);
        for c in COMMANDS {
            assert!(out.contains(c.name), "{}", c.name);
        }
        assert_eq!(run_str(&["--version"]).1.trim(), version());
        assert_eq!(run_str(&["nope"]).0, EXIT_USAGE);
        assert_eq!(run_str(&["status", "--bogus"]).0, EXIT_USAGE);
    }

    #[test]
    fn stubs_name_their_strand() {
        let (code, _, err) = run_str(&["ai", "commit-message"]);
        assert_eq!(code, EXIT_USAGE);
        assert!(err.contains("wave 4, strand E"), "{err}");
    }

    #[test]
    fn open_names_its_strand_until_it_lands() {
        let (code, _, err) = run_str(&["open", "."]);
        assert_eq!(code, EXIT_USAGE);
        assert!(err.contains("wave 7, strand D"), "{err}");
    }

    #[test]
    fn subcommands_are_unique_and_parity_names_known_ones() {
        let mut seen = std::collections::HashSet::new();
        for c in COMMANDS {
            assert!(seen.insert(c.name), "{} twice", c.name);
        }
        for (cli, _) in PARITY {
            let name = cli.split(' ').next().unwrap();
            assert!(COMMANDS.iter().any(|c| c.name == name), "{cli}");
        }
    }
}
