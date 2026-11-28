// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! `gittailor mcp [<path>]`: the MCP server of Free over stdio (wave 4, strand F; interface).
//!
//! JSON-RPC 2.0, one message per line (pattern of `rt mcp` in RequestTailor, written anew here):
//! `initialize` negotiates one of [`PROTOCOL_VERSIONS`], `tools/list` answers [`TOOLS`] (every
//! one `readOnlyHint: true`), `tools/call` runs one and answers with text and
//! `structuredContent` in the serde type of the `gt-app` function. The server sees only the
//! repository given at start (and its worktrees); every outgoing line is masked (findings of
//! `tk-scan` and stored secrets become `***`).
//!
//! Wave 6: further tools come from [`ToolProvider`]s given to [`serve_with`]. Free registers
//! none, so [`serve`] answers exactly the tools above. A tool that is not read-only runs
//! through the operations of the core ([`ToolCtx`] carries the source and the actor).

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use gt_app::AppError;
use gt_app::oplog::OperationSource;
use serde_json::{Map, Value, json};

use crate::mask::Masker;
use crate::reads;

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

// ---- tools of an add-on (wave 6) ---------------------------------------------------------------

/// One tool a [`ToolProvider`] adds to the server.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// `[a-z0-9_]`, must not be the name of a built-in tool or of another provider's.
    pub name: String,
    pub description: String,
    /// JSON Schema of the arguments (an object).
    pub input_schema: Value,
    /// `false`: the tool may change the repository; the client sees `readOnlyHint: false`. It
    /// must do so only through the operations of the core (`gt_app::undo::record_as`).
    pub read_only: bool,
}

/// Why a tool call failed; shown to the client as a tool error (masked).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolError {
    pub message: String,
}

impl ToolError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<AppError> for ToolError {
    fn from(e: AppError) -> Self {
        Self::new(e.to_string())
    }
}

/// What a tool call is told about its caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCtx {
    /// The main working tree of the repository the server serves.
    pub root: PathBuf,
    /// Always [`OperationSource::Mcp`]: pass it on to every operation.
    pub source: OperationSource,
    /// Who exactly is calling (`GITTAILOR_ACTOR`, else `mcp:<client name>`), at most
    /// [`gt_app::oplog::ACTOR_MAX`] characters: pass it to `gt_app::undo::record_as`.
    pub actor: Option<String>,
}

/// Further tools for `gittailor mcp`. Free has none.
pub trait ToolProvider {
    /// The tools, read once when the server starts.
    fn tools(&self) -> Vec<ToolSpec>;
    /// Runs the tool `name` (one of [`ToolProvider::tools`]) with the client's `args` (a JSON
    /// object, unchecked). The answer is masked like every output.
    fn call(&self, name: &str, args: &Value, ctx: &ToolCtx) -> Result<Value, ToolError>;
}

/// The tools of the providers, with the provider each belongs to.
pub struct Registry<'a> {
    providers: &'a [Box<dyn ToolProvider>],
    tools: Vec<(usize, ToolSpec)>,
}

impl<'a> Registry<'a> {
    /// No providers: the tools of Free.
    pub fn empty() -> Registry<'static> {
        Registry {
            providers: &[],
            tools: Vec::new(),
        }
    }

    /// Reads the tools of `providers`; a name that is badly formed, built in or used twice is
    /// an error.
    pub fn new(providers: &'a [Box<dyn ToolProvider>]) -> Result<Self, String> {
        let mut tools: Vec<(usize, ToolSpec)> = Vec::new();
        for (i, p) in providers.iter().enumerate() {
            for spec in p.tools() {
                let ok = !spec.name.is_empty()
                    && spec
                        .name
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
                if !ok {
                    return Err(format!(
                        "tool name `{}` must be lowercase letters, digits and `_`",
                        spec.name
                    ));
                }
                if TOOLS.iter().any(|t| t.name == spec.name) {
                    return Err(format!(
                        "tool `{}` would hide a built-in tool of the same name",
                        spec.name
                    ));
                }
                if tools.iter().any(|(_, t)| t.name == spec.name) {
                    return Err(format!("tool `{}` is offered twice", spec.name));
                }
                if spec.input_schema.get("type").and_then(Value::as_str) != Some("object") {
                    return Err(format!(
                        "the input schema of `{}` must describe an object",
                        spec.name
                    ));
                }
                tools.push((i, spec));
            }
        }
        Ok(Self { providers, tools })
    }

    fn find(&self, name: &str) -> Option<(&dyn ToolProvider, &ToolSpec)> {
        self.tools
            .iter()
            .find(|(_, t)| t.name == name)
            .map(|(i, t)| (self.providers[*i].as_ref(), t))
    }
}

/// The environment variables whose values are treated as known secrets (masked in every output).
const SECRET_ENV: &[&str] = &[
    "GITHUB_TOKEN",
    "GH_TOKEN",
    "GITLAB_TOKEN",
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "GOOGLE_API_KEY",
    "MISTRAL_API_KEY",
];

fn prop(kind: &str, description: &str) -> Value {
    json!({ "type": kind, "description": description })
}

/// The input schema (JSON Schema) of a tool.
pub fn input_schema(name: &str) -> Value {
    let mut props = Map::new();
    let mut required: Vec<String> = Vec::new();
    let mut add = |k: &str, kind: &str, d: &str, req: bool| {
        props.insert(k.into(), prop(kind, d));
        if req {
            required.push(k.to_owned());
        }
    };
    match name {
        "log" => add(
            "limit",
            "integer",
            "Most commits to return (default 30, at most 1000)",
            false,
        ),
        "show_commit" => add(
            "rev",
            "string",
            "Commit, branch, tag or other revision",
            true,
        ),
        "diff" => {
            add("path", "string", "File, relative to the repository", true);
            add(
                "from",
                "string",
                "Older revision; without from and to: the working tree against HEAD",
                false,
            );
            add("to", "string", "Newer revision", false);
        }
        "blame" => {
            add("path", "string", "File, relative to the repository", true);
            add("rev", "string", "Revision (default HEAD)", false);
        }
        "search_history" => {
            add("message", "string", "In the commit message", false);
            add("author", "string", "In the author's name or email", false);
            add(
                "path",
                "string",
                "Commits that touched this path (or folder)",
                false,
            );
            add(
                "content",
                "string",
                "Commits that added or removed a line containing this",
                false,
            );
            add(
                "limit",
                "integer",
                "Most hits (default 30, at most 1000)",
                false,
            );
            add("skip", "integer", "Hits to skip (paging)", false);
        }
        "timeline" => {
            add(
                "limit",
                "integer",
                "Most points (default 50, at most 1000)",
                false,
            );
            add(
                "before",
                "integer",
                "Only points older than these Unix seconds",
                false,
            );
        }
        "explain_command" => add(
            "command",
            "string",
            "A Git command line, for instance `git rebase -i main`",
            true,
        ),
        _ => {}
    }
    props.insert(
        "worktree".into(),
        prop(
            "string",
            "A linked working tree of the repository (default: the main one)",
        ),
    );
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

/// The `tools/list` answer of Free.
pub fn tools_list() -> Value {
    tools_list_with(&Registry::empty())
}

/// The `tools/list` answer with the tools of `registry` after the built-in ones.
pub fn tools_list_with(registry: &Registry<'_>) -> Value {
    let mut tools: Vec<Value> = TOOLS
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "description": t.description,
                "inputSchema": input_schema(t.name),
                "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false },
            })
        })
        .collect();
    for (_, t) in &registry.tools {
        let annotations = if t.read_only {
            json!({ "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false })
        } else {
            json!({ "readOnlyHint": false, "openWorldHint": false })
        };
        tools.push(json!({
            "name": t.name,
            "description": t.description,
            "inputSchema": t.input_schema,
            "annotations": annotations,
        }));
    }
    json!({ "tools": tools })
}

/// Maps `path`-like arguments to repository-relative ones: an absolute path inside `root`
/// becomes relative to it; `..` and other drives are refused by [`crate::reads::repo_path`].
fn normalise_paths(args: &mut Map<String, Value>, root: &Path) {
    if let Some(Value::String(p)) = args.get_mut("path")
        && let Ok(rel) = Path::new(p.as_str()).strip_prefix(root)
    {
        *p = rel.to_string_lossy().into_owned();
    }
}

/// The worktree a call is about: the main one, or a listed linked one.
fn pick_worktree(root: &Path, args: &mut Map<String, Value>) -> Result<PathBuf, AppError> {
    let Some(v) = args.remove("worktree") else {
        return Ok(root.to_path_buf());
    };
    let Value::String(want) = v else {
        return Err(AppError::invalid("`worktree` must be text"));
    };
    let want = std::fs::canonicalize(&want)
        .map_err(|_| AppError::invalid("`worktree` is not a working tree of this repository"))?;
    for w in gt_app::workspace::worktrees(root)? {
        if std::fs::canonicalize(&w.path).is_ok_and(|p| p == want) && !w.missing {
            return Ok(want);
        }
    }
    Err(AppError::invalid(
        "`worktree` is not a working tree of this repository",
    ))
}

/// The answer of a tool call: text and structured content, or a tool error.
fn tool_answer(masker: &Masker, result: Result<Value, String>) -> Value {
    match result {
        Ok(v) => {
            let v = masker.json(&v);
            let text = serde_json::to_string(&v).unwrap_or_default();
            json!({ "content": [{ "type": "text", "text": text }], "structuredContent": v, "isError": false })
        }
        Err(e) => json!({
            "content": [{ "type": "text", "text": masker.text(&e) }],
            "isError": true,
        }),
    }
}

fn tool_call(
    root: &Path,
    masker: &Masker,
    registry: &Registry<'_>,
    actor: &Option<String>,
    params: &Value,
) -> Result<Value, (i64, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((INVALID_PARAMS, "`name` is required".to_owned()))?;
    if let Some((provider, _)) = registry.find(name) {
        let args = match params.get("arguments") {
            None | Some(Value::Null) => json!({}),
            Some(v @ Value::Object(_)) => v.clone(),
            Some(_) => return Err((INVALID_PARAMS, "`arguments` must be an object".into())),
        };
        let ctx = ToolCtx {
            root: root.to_path_buf(),
            source: OperationSource::Mcp,
            actor: actor.clone(),
        };
        let result = provider.call(name, &args, &ctx).map_err(|e| e.to_string());
        return Ok(tool_answer(masker, result));
    }
    if !TOOLS.iter().any(|t| t.name == name) {
        return Err((INVALID_PARAMS, format!("unknown tool `{name}`")));
    }
    let mut args = match params.get("arguments") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(o)) => o.clone(),
        Some(_) => return Err((INVALID_PARAMS, "`arguments` must be an object".into())),
    };
    let allowed = input_schema(name);
    let known = allowed["properties"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    if let Some(k) = args.keys().find(|k| !known.contains_key(*k)) {
        return Err((
            INVALID_PARAMS,
            format!("unknown argument `{k}` for `{name}`"),
        ));
    }
    normalise_paths(&mut args, root);
    let result = pick_worktree(root, &mut args)
        .and_then(|wt| reads::read(name, &wt, &args))
        .and_then(|raw| {
            serde_json::from_str::<Value>(raw.get()).map_err(|e| AppError::Io {
                message: e.to_string(),
            })
        });
    Ok(tool_answer(masker, result.map_err(|e| e.to_string())))
}

fn reply(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Answers one parsed message; `None` for notifications.
pub fn handle(root: &Path, masker: &Masker, msg: &Value) -> Option<Value> {
    handle_with(root, masker, &Registry::empty(), &mut None, msg)
}

/// The actor of a client: `GITTAILOR_ACTOR` if set, else `mcp:<name from clientInfo>`.
fn actor_of(params: &Value) -> Option<String> {
    if let Some(a) = std::env::var("GITTAILOR_ACTOR")
        .ok()
        .and_then(|a| gt_app::oplog::clean_actor(&a))
    {
        return Some(a);
    }
    let name = params.pointer("/clientInfo/name").and_then(Value::as_str)?;
    gt_app::oplog::clean_actor(&format!("mcp:{name}"))
}

/// [`handle`] with the tools of `registry`; `actor` is who the client turned out to be
/// (set by `initialize`).
pub fn handle_with(
    root: &Path,
    masker: &Masker,
    registry: &Registry<'_>,
    actor: &mut Option<String>,
    msg: &Value,
) -> Option<Value> {
    let id = msg.get("id");
    let Some(method) = msg.get("method").and_then(Value::as_str) else {
        return id.map(|id| failure(id, INVALID_REQUEST, "not a request"));
    };
    let id = id?; // a notification: no answer
    let params = msg.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => {
            *actor = actor_of(&params);
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            let version = PROTOCOL_VERSIONS
                .iter()
                .find(|v| Some(**v) == asked)
                .unwrap_or(&PROTOCOL_VERSIONS[0]);
            reply(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "gittailor", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": "Read-only access to one Git repository: status, history, blame, branches, GitTailor's timeline and the conflict forecast. Nothing here changes the repository.",
                }),
            )
        }
        "ping" => reply(id, json!({})),
        "tools/list" => reply(id, tools_list_with(registry)),
        "tools/call" => match tool_call(root, masker, registry, actor, &params) {
            Ok(r) => reply(id, r),
            Err((code, m)) => failure(id, code, &m),
        },
        other => failure(id, METHOD_NOT_FOUND, &format!("method `{other}` not found")),
    })
}

/// Serves `input` → `output` for the repository at `repo` until `input` ends; returns the exit
/// code. One JSON message per line; nothing but JSON-RPC goes to `output`.
pub fn serve(
    repo: &Path,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    serve_with(repo, &[], input, output, stderr)
}

/// [`serve`] with the tools of `providers` after the built-in ones. A tool name that clashes
/// with a built-in one, or with another provider's, stops the server before it answers.
/// With providers the process starts its operations as [`OperationSource::Mcp`], carrying the
/// actor of the client.
pub fn serve_with(
    repo: &Path,
    providers: &[Box<dyn ToolProvider>],
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let registry = match Registry::new(providers) {
        Ok(r) => r,
        Err(e) => {
            let _ = writeln!(stderr, "gittailor: {e}");
            return crate::EXIT_REFUSED;
        }
    };
    if !providers.is_empty() {
        gt_app::oplog::set_source(OperationSource::Mcp);
    }
    let mut actor = actor_of(&Value::Null);
    let root = match crate::cmd::worktree_of(repo) {
        Ok(r) => r,
        Err(e) => {
            let _ = writeln!(stderr, "gittailor: {e}");
            return crate::EXIT_REFUSED;
        }
    };
    let masker = Masker::new(SECRET_ENV.iter().filter_map(|n| std::env::var(n).ok()));
    let mut line = String::new();
    loop {
        line.clear();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => return crate::EXIT_OK,
            Ok(_) => {}
        }
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => {
                // The operations a tool starts carry the actor known from `initialize`.
                if !providers.is_empty() {
                    gt_app::oplog::set_actor(actor.as_deref());
                }
                let answer = handle_with(&root, &masker, &registry, &mut actor, &msg);
                if !providers.is_empty() {
                    gt_app::oplog::set_actor(actor.as_deref());
                }
                answer
            }
            Err(_) => Some(failure(&Value::Null, PARSE_ERROR, "parse error")),
        };
        if let Some(a) = answer {
            let text = serde_json::to_string(&masker.json(&a)).unwrap_or_default();
            if writeln!(output, "{text}")
                .and_then(|()| output.flush())
                .is_err()
            {
                return crate::EXIT_OK;
            }
        }
    }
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
