// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Git-Flow (wave 3, strand C; interface): the branch model of git-flow AVH with the same
//! configuration in `.git/config`, so `git flow` on the command line sees what the app sees
//! (principle 1). `init` writes the keys, `start` and `finish` are one operation each (finish:
//! `merge --no-ff` into develop, for release and hotfix also into master with a tag, then the
//! branch is deleted); undo through the operation log.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::oplog::OperationResult;

/// The keys git-flow AVH writes.
pub const KEY_MASTER: &str = "gitflow.branch.master";
pub const KEY_DEVELOP: &str = "gitflow.branch.develop";
pub const KEY_FEATURE: &str = "gitflow.prefix.feature";
pub const KEY_RELEASE: &str = "gitflow.prefix.release";
pub const KEY_HOTFIX: &str = "gitflow.prefix.hotfix";
pub const KEY_VERSIONTAG: &str = "gitflow.prefix.versiontag";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FlowKind {
    Feature,
    Release,
    Hotfix,
}

/// The git-flow configuration of a repository (`None` fields: not initialized).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowConfig {
    pub initialized: bool,
    pub master: String,
    pub develop: String,
    pub feature: String,
    pub release: String,
    pub hotfix: String,
    /// Prefix of release and hotfix tags (often empty or `v`).
    pub version_tag: String,
}

impl Default for FlowConfig {
    /// What `git flow init -d` proposes.
    fn default() -> Self {
        Self {
            initialized: false,
            master: "main".into(),
            develop: "develop".into(),
            feature: "feature/".into(),
            release: "release/".into(),
            hotfix: "hotfix/".into(),
            version_tag: String::new(),
        }
    }
}

/// `start` or `finish` of one flow branch (`name` without the prefix).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowRequest {
    pub kind: FlowKind,
    pub name: String,
    /// `finish` of a release or hotfix: the tag message (`None`: the name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// What the app, the CLI and the MCP server call (strand C).
pub trait FlowService: Send + Sync {
    fn config(&self, worktree: &Path) -> Result<FlowConfig, AppError>;
    fn init(&self, worktree: &Path, config: &FlowConfig) -> Result<OperationResult, AppError>;
    fn start(&self, worktree: &Path, request: &FlowRequest) -> Result<OperationResult, AppError>;
    fn finish(&self, worktree: &Path, request: &FlowRequest) -> Result<OperationResult, AppError>;
}
