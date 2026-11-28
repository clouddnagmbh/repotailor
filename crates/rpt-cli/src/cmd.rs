// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The subcommands of `repotailor` (wave 4, strand F). Reads go through [`crate::reads`] (the same
//! functions the MCP tools use); every write prints its plan, asks (or takes `--yes`) and then
//! runs as one operation with source `cli` (the app shows it in the timeline and can undo it).
//!
//! The subcommands of strands A to E call their `rpt-app` services; until a strand lands the
//! service answers `unsupported` ("not available yet (wave 4, strand X)") and the exit code is 2.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rpt_app::AppError;
use rpt_app::oplog::OperationResult;
use rpt_app::profiles::{Profile, ProfileLookup, Profiles};
use rpt_app::sync::SignerSource;
use rpt_app::timemachine::{RestorePoint, TimeMachineService as _};
use serde::Serialize;
use serde_json::{Value, json};

use crate::reads::{self, Args};
use crate::{EXIT_OK, EXIT_REFUSED, EXIT_USAGE, Invocation};

/// Streams of one run.
pub struct Io<'a> {
    pub input: &'a mut dyn BufRead,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

/// Options (`--name value`) each command accepts besides the global ones.
fn allowed_options(command: &str) -> &'static [&'static str] {
    match command {
        "log" | "timeline" => &["limit"],
        "rules" => &["message", "message-file", "branch"],
        "maintenance" => &["stale-days", "min-bytes"],
        _ => &[],
    }
}

/// One line of usage per command (`repotailor <command> --help`).
pub fn usage(command: &str) -> &'static str {
    match command {
        "status" => "repotailor status [--json]",
        "log" => "repotailor log [--limit <n>] [--json]",
        "show" => "repotailor show <rev> [--json]",
        "branches" => "repotailor branches [--json]",
        "timeline" => "repotailor timeline [--limit <n>] [--json]",
        "snapshot" => "repotailor snapshot [--yes] [--json]",
        "restore" => "repotailor restore <snapshot:ID | operation:ID | before:ID> [--yes] [--json]",
        "undo" => "repotailor undo [--yes] [--json]",
        "redo" => "repotailor redo [--yes] [--json]",
        "radar" => "repotailor radar [--json]",
        "explain-command" => "repotailor explain-command \"<git command line>\" [--json]",
        "run" => "repotailor run \"<git command line>\" [--yes] [--json]",
        "maintenance" => {
            "repotailor maintenance [branches|large-files|health] [--json]\n       repotailor maintenance cleanup <branch>... [--yes] [--json]"
        }
        "practice" => "repotailor practice [list|progress|start <lesson>] [--yes] [--json]",
        "rules" => {
            "repotailor rules [show] [--json]\n       repotailor rules check (--message <text> | --message-file <file>) [--branch <name>] [--json]"
        }
        "ai" => "repotailor ai (commit-message | explain <rev>) [--yes] [--json]",
        "open" => "repotailor open <path>",
        "mcp" => {
            "repotailor mcp [<path>]   (JSON-RPC over stdio; read-only tools; sees only that repository)\n\nMCP client configuration (Claude Code `.mcp.json`, Claude Desktop `claude_desktop_config.json`):\n  { \"mcpServers\": { \"repotailor\": { \"command\": \"repotailor\", \"args\": [\"mcp\", \"/path/to/repository\"] } } }"
        }
        _ => "repotailor <command> [--json] [--yes]",
    }
}

fn exit_of(e: &AppError) -> i32 {
    match e {
        AppError::Unsupported { .. } | AppError::Invalid { .. } => EXIT_USAGE,
        _ => EXIT_REFUSED,
    }
}

/// The folder RepoTailor keeps its files in (`$RPT_CONFIG_DIR`, else next to the app's own).
pub fn config_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("RPT_CONFIG_DIR") {
        return Some(PathBuf::from(d));
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.map(|b| b.join("com.repotailor.desktop"))
}

/// Gives the process-wide operation log to everything that records operations (what the app
/// does at start), so a write from here lands in the same log the app shows.
pub fn install_operation_log() {
    let log = rpt_app::timemachine::operation_log();
    rpt_app::undo::install_operation_log(log.clone());
    rpt_app::parking::set_operation_log(Some(log));
}

struct Run<'a, 'b> {
    inv: &'a Invocation,
    io: &'a mut Io<'b>,
    worktree: PathBuf,
}

impl Run<'_, '_> {
    fn json(&self) -> bool {
        self.inv.global.json
    }

    /// The machine answer: the compact serde JSON and a newline.
    fn emit<T: Serialize>(&mut self, v: &T) -> i32 {
        match serde_json::to_string(v) {
            Ok(s) => {
                let _ = writeln!(self.io.out, "{s}");
                EXIT_OK
            }
            Err(e) => self.fail(&AppError::Io {
                message: e.to_string(),
            }),
        }
    }

    fn fail(&mut self, e: &AppError) -> i32 {
        let _ = writeln!(self.io.err, "repotailor: {e}");
        exit_of(e)
    }

    fn usage_error(&mut self, command: &str, why: &str) -> i32 {
        let _ = writeln!(self.io.err, "repotailor: {why}\nUsage: {}", usage(command));
        EXIT_USAGE
    }

    /// Prints what a write would do and asks. `false`: nothing was confirmed, nothing changes.
    fn confirm(&mut self, plan: &str) -> bool {
        // With `--json` stdout carries only the answer.
        let sink: &mut dyn Write = if self.inv.global.json {
            &mut *self.io.err
        } else {
            &mut *self.io.out
        };
        let _ = writeln!(sink, "{plan}");
        if self.inv.global.yes {
            return true;
        }
        let _ = write!(self.io.err, "Proceed? [y/N] ");
        let _ = self.io.err.flush();
        let mut line = String::new();
        let ok = self.io.input.read_line(&mut line).is_ok()
            && matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes");
        if !ok {
            let _ = writeln!(self.io.err, "Not confirmed. Nothing was changed.");
        }
        ok
    }

    fn done(&mut self, r: &OperationResult) -> i32 {
        if self.json() {
            return self.emit(r);
        }
        let _ = writeln!(
            self.io.out,
            "{}\nOperation {} (undo with `repotailor undo`).",
            r.message, r.operation.id
        );
        EXIT_OK
    }

    fn read(&mut self, name: &str, args: &Args) -> i32 {
        match reads::read(name, &self.worktree, args) {
            Ok(v) => self.show(name, &v),
            Err(e) => self.fail(&e),
        }
    }

    /// `--json`: the serde bytes; otherwise a short text for the common ones, else indented JSON.
    fn show(&mut self, name: &str, raw: &reads::Json) -> i32 {
        if self.json() {
            return self.emit(raw);
        }
        let v: Value = serde_json::from_str(raw.get()).unwrap_or(Value::Null);
        let v = &v;
        let text = human(name, v)
            .unwrap_or_else(|| serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string()));
        let _ = writeln!(self.io.out, "{text}");
        EXIT_OK
    }
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn human(name: &str, v: &Value) -> Option<String> {
    let mut out = String::new();
    match name {
        "repo_status" => {
            let branch = v
                .get("branch")
                .and_then(Value::as_str)
                .unwrap_or("(detached)");
            out.push_str(&format!("On branch {branch}"));
            if let Some(up) = v.get("upstream").and_then(Value::as_str) {
                out.push_str(&format!(
                    " (upstream {up}, ahead {}, behind {})",
                    v["ahead"], v["behind"]
                ));
            }
            out.push('\n');
            let files = v.get("files")?.as_array()?;
            if files.is_empty() {
                out.push_str("Nothing to commit, working tree clean");
            }
            for f in files {
                out.push_str(&format!(
                    "  {:<12} {}\n",
                    str_of(f, "state"),
                    str_of(f, "path")
                ));
            }
        }
        "log" => {
            for c in v.as_array()? {
                out.push_str(&format!(
                    "{} {} ({})\n",
                    str_of(c, "oid").chars().take(8).collect::<String>(),
                    str_of(c, "summary"),
                    str_of(c, "author")
                ));
            }
        }
        "branches" => {
            for b in v.as_array()? {
                let mark = if b["current"].as_bool() == Some(true) {
                    '*'
                } else {
                    ' '
                };
                out.push_str(&format!("{mark} {}\n", str_of(b, "name")));
            }
        }
        "timeline" => {
            for e in v.get("entries")?.as_array()? {
                let what = if str_of(e, "kind") == "operation" {
                    format!("{} ({})", str_of(e, "summary"), str_of(e, "action"))
                } else {
                    format!("snapshot ({})", str_of(e, "reason"))
                };
                out.push_str(&format!("{:<18} {}\n", str_of(e, "id"), what));
            }
        }
        _ => return None,
    }
    Some(out.trim_end().to_owned())
}

fn raw<T: Serialize>(v: T) -> Result<reads::Json, AppError> {
    serde_json::value::to_raw_value(&v).map_err(|e| AppError::Io {
        message: e.to_string(),
    })
}

/// `snapshot:<id>`, `operation:<id>`, `before:<id>`.
pub fn parse_point(text: &str) -> Result<RestorePoint, AppError> {
    let bad = || {
        AppError::invalid(format!(
            "`{text}` is not a point: use snapshot:<id>, operation:<id> or before:<id> (see `repotailor timeline`)"
        ))
    };
    let (kind, id) = text.split_once(':').ok_or_else(bad)?;
    if id.is_empty() {
        return Err(bad());
    }
    Ok(match kind {
        "snapshot" => RestorePoint::Snapshot { id: id.into() },
        "operation" => RestorePoint::Operation {
            id: id.into(),
            before: false,
        },
        "before" => RestorePoint::Operation {
            id: id.into(),
            before: true,
        },
        _ => return Err(bad()),
    })
}

/// What the app has at start and the CLI loads too: the profile store of the app
/// (`<config>/profiles.json`, the same folder as the desktop's), strand D's signer and the
/// keychain credentials. A commit from the CLI so has the identity of the resolved profile and
/// is signed when the profile (or `commit.gpgsign`) says so.
struct Shell {
    profiles: Arc<Profiles>,
    sign: Sign,
}

/// Strand D's signing for the commits written here (as `rpt_desktop::sync`).
struct Sign {
    profiles: Arc<dyn ProfileLookup>,
}

impl SignerSource for Sign {
    fn signing(
        &self,
        _worktree: &Path,
        _profile: Option<&Profile>,
    ) -> Result<rpt_app::sync::Signing, AppError> {
        Ok(rpt_sign::signing(
            rpt_sign::SignEnv::from_process(),
            Some(Arc::clone(&self.profiles)),
        ))
    }
}

impl Shell {
    fn load() -> Self {
        let home = std::env::home_dir();
        let profiles = Arc::new(Profiles::load(
            &config_dir().unwrap_or_else(|| PathBuf::from(".")),
            home,
        ));
        rpt_app::team::set_signing_probe(Some(rpt_app::team::profile_probe(profiles.clone())));
        let lookup: Arc<dyn ProfileLookup> = profiles.clone();
        Self {
            profiles,
            sign: Sign { profiles: lookup },
        }
    }
}

/// The writer the CLI uses for operations that go through `Writer` (undo, redo, `run`).
fn with_writer<T>(
    f: impl FnOnce(&rpt_app::sync::Writer<'_>) -> Result<T, AppError>,
) -> Result<T, AppError> {
    let shell = Shell::load();
    let store = rpt_app::sync::keychain();
    let credentials = rpt_app::sync::StoredCredentials { store: &store };
    let config = config_dir();
    let finish = |worktree: &Path| shell.profiles.finish_commit(worktree);
    let writer = rpt_app::sync::Writer {
        profiles: Some(&*shell.profiles),
        committed: Some(&finish),
        signer: Some(&shell.sign),
        credentials: &credentials,
        identity: rpt_app::sync::app_identity(config.as_deref()),
        unsaved: false,
    };
    f(&writer)
}

/// Runs the command `name` (already known from `COMMANDS`).
pub fn execute(inv: &Invocation, name: &str, io: &mut Io<'_>) -> i32 {
    let allowed = allowed_options(name);
    let mut opts = serde_json::Map::new();
    for (k, v) in &inv.options {
        if !allowed.contains(&k.as_str()) {
            let _ = writeln!(
                io.err,
                "repotailor: option --{k} does not apply to `{name}`\nUsage: {}",
                usage(name)
            );
            return EXIT_USAGE;
        }
        opts.insert(k.clone(), Value::String(v.clone()));
    }
    let start = inv
        .global
        .repo
        .clone()
        .unwrap_or_else(|| PathBuf::from("."));
    let worktree = match rpt_app::find_worktree(&start, None) {
        Ok(tab) => PathBuf::from(tab.id),
        // `explain-command` and the practice ground need no repository.
        Err(e) if !matches!(name, "explain-command" | "practice" | "ai") => {
            let _ = writeln!(io.err, "repotailor: {e}");
            return EXIT_REFUSED;
        }
        Err(_) => start,
    };
    install_operation_log();
    let mut run = Run { inv, io, worktree };
    let args = &inv.args;
    let limit = |opts: &serde_json::Map<String, Value>| -> Result<Args, String> {
        let mut a = Args::new();
        if let Some(Value::String(n)) = opts.get("limit") {
            let n: u32 = n
                .parse()
                .map_err(|_| format!("--limit needs a number, not `{n}`"))?;
            a.insert("limit".into(), json!(n));
        }
        Ok(a)
    };
    match (name, args.as_slice()) {
        ("status", []) => run.read("repo_status", &Args::new()),
        ("branches", []) => run.read("branches", &Args::new()),
        ("radar", []) => run.read("conflict_forecast", &Args::new()),
        ("log", []) | ("timeline", []) => match limit(&opts) {
            Ok(a) => run.read(if name == "log" { "log" } else { "timeline" }, &a),
            Err(why) => run.usage_error(name, &why),
        },
        ("show", [rev]) => {
            let mut a = Args::new();
            a.insert("rev".into(), json!(rev));
            run.read("show_commit", &a)
        }
        ("explain-command", [text]) => {
            let mut a = Args::new();
            a.insert("command".into(), json!(text));
            run.read("explain_command", &a)
        }
        ("snapshot", []) => {
            let plan =
                "Take a snapshot of the working files now. Nothing in the repository changes.";
            if !run.confirm(plan) {
                return EXIT_REFUSED;
            }
            match reads::time_machine().snapshot(&run.worktree) {
                Ok(s) => {
                    if run.json() {
                        run.emit(&s)
                    } else {
                        let _ = writeln!(run.io.out, "Snapshot {} taken.", s.id);
                        EXIT_OK
                    }
                }
                Err(e) => run.fail(&e),
            }
        }
        ("restore", [point]) => restore(&mut run, point),
        ("undo", []) => undo_redo(&mut run, true),
        ("redo", []) => undo_redo(&mut run, false),
        ("run", [text]) => run_git(&mut run, text),
        ("maintenance", rest) => maintenance(&mut run, rest, &opts),
        ("practice", rest) => practice(&mut run, rest),
        ("rules", rest) => rules(&mut run, rest, &opts),
        ("ai", [sub, ..]) if matches!(sub.as_str(), "commit-message" | "explain") => {
            let e = AppError::coming(4, "E", &format!("`repotailor ai {sub}`"));
            run.fail(&e)
        }
        _ => run.usage_error(name, "wrong arguments"),
    }
}

fn restore(run: &mut Run<'_, '_>, point: &str) -> i32 {
    let point = match parse_point(point) {
        Ok(p) => p,
        Err(e) => return run.fail(&e),
    };
    let tm = reads::time_machine();
    let plan = match tm.restore_plan(&run.worktree, &point) {
        Ok(p) => p,
        Err(e) => return run.fail(&e),
    };
    let mut text = format!(
        "Restore: {}\n{} file(s) would change.",
        plan.summary,
        plan.files.len()
    );
    for w in &plan.warnings {
        text.push_str(&format!("\n  warning: {w}"));
    }
    if let Some(why) = &plan.blocked {
        let _ = writeln!(run.io.err, "repotailor: cannot restore: {}", why.message);
        return EXIT_REFUSED;
    }
    if !run.confirm(&text) {
        return EXIT_REFUSED;
    }
    match tm.restore(&run.worktree, &point) {
        Ok(r) => run.done(&r),
        Err(e) => run.fail(&e),
    }
}

fn undo_redo(run: &mut Run<'_, '_>, undo: bool) -> i32 {
    let word = if undo { "undo" } else { "redo" };
    let state = match rpt_app::undo::state(&run.worktree) {
        Ok(s) => s,
        Err(e) => return run.fail(&e),
    };
    let Some(op) = (if undo { state.undo } else { state.redo }) else {
        let _ = writeln!(run.io.err, "repotailor: nothing to {word}.");
        return EXIT_REFUSED;
    };
    if let Some(why) = &op.stale {
        let _ = writeln!(
            run.io.err,
            "repotailor: cannot {word} \"{}\": {why}. Nothing was changed.",
            op.summary
        );
        return EXIT_REFUSED;
    }
    let plan = format!(
        "{} \"{}\" ({}, {}).",
        if undo { "Undo" } else { "Redo" },
        op.summary,
        op.action,
        op.id
    );
    if !run.confirm(&plan) {
        return EXIT_REFUSED;
    }
    let wt = run.worktree.clone();
    let res = with_writer(|w| {
        if undo {
            w.undo_operation(&wt, &op.id)
        } else {
            w.redo_operation(&wt, &op.id)
        }
    });
    match res {
        Ok(r) => run.done(&r),
        Err(e) => run.fail(&e),
    }
}

fn run_git(run: &mut Run<'_, '_>, text: &str) -> i32 {
    use rpt_app::gitcmd::{CommandKind, GitCommandService as _, GitCommands, GitCommandsOn};
    let parsed = match GitCommands.parse(Some(&run.worktree), text) {
        Ok(p) => p,
        Err(e) => return run.fail(&e),
    };
    let mut last = EXIT_OK;
    for c in &parsed.commands {
        match (&c.kind, &c.step) {
            (CommandKind::Write, Some(step)) => {
                let mut plan = c.summary.to_string();
                if let Some(d) = &c.difference {
                    plan.push_str(&format!("\n  Differs from git: {d}"));
                }
                match with_writer(|w| {
                    GitCommandsOn {
                        writer: w,
                        dry: None,
                    }
                    .plan(&run.worktree, step)
                }) {
                    Ok(p) => {
                        if let Some(d) = p.dry_run {
                            plan.push_str(&format!("\n  {}", d.summary));
                        }
                    }
                    Err(e) => return run.fail(&e),
                }
                if !run.confirm(&plan) {
                    return EXIT_REFUSED;
                }
                match with_writer(|w| {
                    GitCommandsOn {
                        writer: w,
                        dry: None,
                    }
                    .run(&run.worktree, step)
                }) {
                    Ok(r) => last = run.done(&r),
                    Err(e) => return run.fail(&e),
                }
            }
            (CommandKind::Read, _) => {
                let _ = writeln!(
                    run.io.out,
                    "{} (a read: use `repotailor status|log|show`)",
                    c.summary
                );
            }
            _ => {
                let why = c
                    .reason
                    .clone()
                    .unwrap_or_else(|| "not run by RepoTailor".into());
                let _ = writeln!(run.io.err, "repotailor: not run: {why}");
                return EXIT_USAGE;
            }
        }
    }
    last
}

fn maintenance(
    run: &mut Run<'_, '_>,
    rest: &[String],
    opts: &serde_json::Map<String, Value>,
) -> i32 {
    use rpt_app::maintenance::{
        CleanupRequest, LargeFileQuery, Maintenance, MaintenanceService as _,
    };
    let wt = run.worktree.clone();
    let num = |key: &str| -> Result<Option<u64>, String> {
        match opts.get(key).and_then(Value::as_str) {
            None => Ok(None),
            Some(s) => s
                .parse()
                .map(Some)
                .map_err(|_| format!("--{key} needs a number")),
        }
    };
    let (stale, min) = match (num("stale-days"), num("min-bytes")) {
        (Ok(a), Ok(b)) => (a.map(|n| n as u32), b),
        (Err(w), _) | (_, Err(w)) => return run.usage_error("maintenance", &w),
    };
    let result = match rest.first().map(String::as_str) {
        None => return run.read("maintenance_report", &Args::new()),
        Some("branches") => Maintenance.branches(&wt, stale).and_then(raw),
        Some("large-files") => Maintenance
            .large_files(
                &wt,
                &LargeFileQuery {
                    min_bytes: min,
                    limit: None,
                },
            )
            .and_then(raw),
        Some("health") => Maintenance.health(&wt).and_then(raw),
        Some("cleanup") if rest.len() > 1 => {
            let request = CleanupRequest {
                branches: rest[1..].to_vec(),
            };
            let plan = match Maintenance.cleanup_plan(&wt, &request) {
                Ok(p) => p,
                Err(e) => return run.fail(&e),
            };
            if !run.confirm(&format!("Clean up: {}", plan.summary)) {
                return EXIT_REFUSED;
            }
            return match Maintenance.cleanup(&wt, &request) {
                Ok(r) => run.done(&r),
                Err(e) => run.fail(&e),
            };
        }
        Some(_) => return run.usage_error("maintenance", "wrong arguments"),
    };
    match result {
        Ok(v) => run.show("maintenance", &v),
        Err(e) => run.fail(&e),
    }
}

fn practice(run: &mut Run<'_, '_>, rest: &[String]) -> i32 {
    use rpt_app::practice::{Practice, PracticeService as _};
    let result = match rest.first().map(String::as_str) {
        None | Some("list") => Practice.lessons().and_then(raw),
        Some("progress") => Practice.progress(&run.worktree).and_then(raw),
        Some("start") if rest.len() == 2 => {
            let Some(dir) = config_dir() else {
                return run.fail(&AppError::not_found("no configuration folder"));
            };
            if !run.confirm(&format!(
                "Create the practice repository for lesson `{}` in {}.",
                rest[1],
                dir.display()
            )) {
                return EXIT_REFUSED;
            }
            Practice.start(&dir, &rest[1]).and_then(raw)
        }
        Some(_) => return run.usage_error("practice", "wrong arguments"),
    };
    match result {
        Ok(v) => run.show("practice", &v),
        Err(e) => run.fail(&e),
    }
}

fn rules(run: &mut Run<'_, '_>, rest: &[String], opts: &serde_json::Map<String, Value>) -> i32 {
    use rpt_app::team::{RuleLevel, Team, TeamRulesService as _};
    match rest.first().map(String::as_str) {
        None | Some("show") => run.read("team_rules", &Args::new()),
        Some("check") => {
            let message = match (opts.get("message"), opts.get("message-file")) {
                (Some(Value::String(m)), None) => m.clone(),
                (None, Some(Value::String(f))) => match std::fs::read_to_string(f) {
                    Ok(t) => t,
                    Err(e) => {
                        return run.fail(&AppError::Io {
                            message: format!("{f}: {e}"),
                        });
                    }
                },
                _ => {
                    return run
                        .usage_error("rules", "give exactly one of --message and --message-file");
                }
            };
            let branch = opts.get("branch").and_then(Value::as_str);
            match Team.check_commit(&run.worktree, &message, branch) {
                Ok(violations) => {
                    let blocked = violations.iter().any(|v| v.level == RuleLevel::Block);
                    if run.json() {
                        run.emit(&violations);
                    } else if violations.is_empty() {
                        let _ = writeln!(run.io.out, "The message follows the team rules.");
                    } else {
                        for v in &violations {
                            let _ = writeln!(run.io.out, "{:?} {}: {}", v.level, v.rule, v.message);
                        }
                    }
                    if blocked { EXIT_REFUSED } else { EXIT_OK }
                }
                Err(e) => run.fail(&e),
            }
        }
        Some(_) => run.usage_error("rules", "wrong arguments"),
    }
}

/// The folder of the repository of `path` (for tests and the MCP server).
pub fn worktree_of(path: &Path) -> Result<PathBuf, AppError> {
    Ok(PathBuf::from(rpt_app::find_worktree(path, None)?.id))
}
