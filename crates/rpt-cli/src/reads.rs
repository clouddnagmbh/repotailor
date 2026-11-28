// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The reads that CLI `--json` and the MCP tools share (product principle 6, F-2): each one calls
//! the same `rpt-app` function as the desktop command and answers with its serde value. Arguments
//! arrive as one JSON object (the CLI builds it from its flags, MCP gets it from the client), so
//! both surfaces cannot drift apart.

use std::path::Path;
use std::sync::Arc;

use rpt_app::AppError;
use rpt_app::git::read;
use rpt_app::git::types::history::GitHistoryQuery;
use rpt_app::timemachine::{GitTimeMachine, TimeMachineService as _, TimelineQuery};
use serde::Serialize;
use serde_json::value::{RawValue, to_raw_value};
use serde_json::{Map, Value};

pub type Args = Map<String, Value>;

/// Default number of commits of `log`.
pub const DEFAULT_LOG_LIMIT: u32 = 30;
/// Default number of points of `timeline`.
pub const DEFAULT_TIMELINE_LIMIT: u32 = 50;
/// Most commits or points one call returns (keeps MCP answers small).
pub const MAX_LIMIT: u32 = 1000;

/// A serialized value: the bytes the desktop command's serde type produces, in its field order.
pub type Json = Box<RawValue>;

fn value<T: Serialize>(v: T) -> Result<Json, AppError> {
    to_raw_value(&v).map_err(|e| AppError::Io {
        message: e.to_string(),
    })
}

fn text(args: &Args, key: &str) -> Result<String, AppError> {
    match args.get(key) {
        Some(Value::String(s)) if !s.is_empty() => Ok(s.clone()),
        _ => Err(AppError::invalid(format!("`{key}` is required (text)"))),
    }
}

fn opt_text(args: &Args, key: &str) -> Result<Option<String>, AppError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        _ => Err(AppError::invalid(format!("`{key}` must be text"))),
    }
}

fn number(args: &Args, key: &str, default: u32) -> Result<u32, AppError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(|n| n.min(MAX_LIMIT))
            .ok_or_else(|| AppError::invalid(format!("`{key}` must be a whole number"))),
    }
}

/// A repository-relative path with a leading `/`, as `rpt_app::git::read` wants it. Refuses what
/// leaves the repository: `..`, absolute paths that are not repository-relative on their own,
/// drive letters, NUL.
pub fn repo_path(path: &str) -> Result<String, AppError> {
    let bad = |why: &str| AppError::invalid(format!("path `{path}` {why}"));
    if path.contains('\0') {
        return Err(bad("is not valid"));
    }
    let norm = path.replace('\\', "/");
    if norm.len() >= 2 && norm.as_bytes()[1] == b':' {
        return Err(bad("is outside the repository"));
    }
    let mut parts = Vec::new();
    for part in norm.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(bad("is outside the repository")),
            p => parts.push(p),
        }
    }
    Ok(format!("/{}", parts.join("/")))
}

/// `repo_path` without the leading `/` (older `status` and `diff` API).
pub fn repo_path_plain(path: &str) -> Result<String, AppError> {
    Ok(repo_path(path)?.trim_start_matches('/').to_owned())
}

/// A revision: no option-like names, no NUL.
fn rev(s: String) -> Result<String, AppError> {
    if s.starts_with('-') || s.contains('\0') {
        return Err(AppError::invalid(format!("`{s}` is not a revision")));
    }
    Ok(s)
}

/// One read: `name` is the MCP tool name; the CLI maps its subcommands to the same names.
pub const READS: &[&str] = &[
    "repo_status",
    "log",
    "show_commit",
    "diff",
    "blame",
    "branches",
    "search_history",
    "timeline",
    "conflict_forecast",
    "explain_command",
    "team_rules",
    "maintenance_report",
];

/// Runs the read `name` in `worktree`.
pub fn read(name: &str, worktree: &Path, args: &Args) -> Result<Json, AppError> {
    match name {
        "repo_status" => value(read::status(worktree)?),
        "log" => value(read::log(
            worktree,
            number(args, "limit", DEFAULT_LOG_LIMIT)?,
        )?),
        "show_commit" => value(read::commit_info(worktree, &rev(text(args, "rev")?)?)?),
        "diff" => {
            let path = text(args, "path")?;
            let (from, to) = (opt_text(args, "from")?, opt_text(args, "to")?);
            if from.is_none() && to.is_none() {
                value(read::diff(worktree, &repo_path_plain(&path)?)?)
            } else {
                let from = from.map(rev).transpose()?;
                let to = to.map(rev).transpose()?;
                value(read::file_diff(
                    worktree,
                    from.as_deref(),
                    to.as_deref(),
                    &repo_path(&path)?,
                )?)
            }
        }
        "blame" => {
            let r = opt_text(args, "rev")?.unwrap_or_else(|| "HEAD".to_owned());
            value(read::blame(
                worktree,
                &rev(r)?,
                &repo_path(&text(args, "path")?)?,
            )?)
        }
        "branches" => value(read::branches(worktree)?),
        "search_history" => {
            let mut query = GitHistoryQuery {
                message: opt_text(args, "message")?,
                author: opt_text(args, "author")?,
                path: opt_text(args, "path")?.map(|p| repo_path(&p)).transpose()?,
                content: opt_text(args, "content")?,
                limit: number(args, "limit", DEFAULT_LOG_LIMIT)?,
                ..GitHistoryQuery::default()
            };
            query.skip = number(args, "skip", 0)?;
            if query.message.is_none()
                && query.author.is_none()
                && query.path.is_none()
                && query.content.is_none()
            {
                return Err(AppError::invalid(
                    "give at least one of `message`, `author`, `path`, `content`",
                ));
            }
            value(read::search_history(worktree, &query)?)
        }
        "timeline" => {
            let before = match args.get("before") {
                None | Some(Value::Null) => None,
                Some(v) => Some(
                    v.as_i64()
                        .ok_or_else(|| AppError::invalid("`before` must be Unix seconds"))?,
                ),
            };
            let query = TimelineQuery {
                before,
                limit: number(args, "limit", DEFAULT_TIMELINE_LIMIT)?,
            };
            value(time_machine().timeline(worktree, &query)?)
        }
        "conflict_forecast" => {
            use rpt_app::radar::{ConflictRadarService as _, Radar};
            let radar = Radar::new(Arc::default());
            value(radar.radar(worktree)?)
        }
        "explain_command" => {
            use rpt_app::gitcmd::{GitCommandService as _, GitCommands};
            value(GitCommands.parse(Some(worktree), &text(args, "command")?)?)
        }
        "team_rules" => {
            use rpt_app::team::{Team, TeamRulesService as _};
            value(Team.rules(worktree)?)
        }
        "maintenance_report" => {
            use rpt_app::maintenance::{LargeFileQuery, Maintenance, MaintenanceService as _};
            let m = Maintenance;
            #[derive(Serialize)]
            #[serde(rename_all = "camelCase")]
            struct Report {
                branches: Json,
                large_files: Json,
                health: Json,
            }
            value(Report {
                branches: value(m.branches(worktree, None)?)?,
                large_files: value(m.large_files(worktree, &LargeFileQuery::default())?)?,
                health: value(m.health(worktree)?)?,
            })
        }
        other => Err(AppError::invalid(format!("unknown read `{other}`"))),
    }
}

/// The time machine of this process (one operation log, shared with undo).
pub fn time_machine() -> GitTimeMachine {
    GitTimeMachine::new(rpt_app::timemachine::operation_log())
}
