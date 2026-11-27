// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! More Git hosts for pull requests (wave 3, strand H; interface): Bitbucket (Cloud and Data
//! Center), Azure DevOps (Services and Server), Gitea/Forgejo, next to the kit's GitHub and
//! GitLab.
//!
//! The kit keeps only the identifiers and the URL detection (`tk_review::ReviewKind`, tailor-kit
//! `w3/review-kinds`); the providers live in the crate `gt-hosts` (licence boundary: further
//! hosts are built here). The review commands of `crate::sync` pick the host through
//! [`detect`] and the provider through [`provider`]. Self-hosted hosts the user adds live per
//! device in `<config>/hosts.json` ([`HOSTS_FILE`], version 1; damaged or newer is never
//! overwritten); tokens in the keychain (`tk_review::token_slot`), never in a file.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_net::transport::Transport;
use tk_review::{ReviewProvider, ReviewRepo};

use crate::AppError;

/// `<config>/hosts.json`.
pub const HOSTS_FILE: &str = "hosts.json";

/// The kinds of Git host GitTailor talks to (`tk_review::ReviewKind` plus the three of wave 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostKind {
    Github,
    Gitlab,
    Bitbucket,
    Azure,
    Gitea,
}

/// A self-hosted Git host (GitHub Enterprise, GitLab, Bitbucket Data Center, Azure DevOps
/// Server, Gitea, Forgejo); the public ones are known without an entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostConfig {
    /// As in remote URLs, with `:port` if it has one.
    pub host: String,
    pub kind: HostKind,
    /// API base (`https://git.example.com/api/v1`, `https://tfs.example.com/tfs/DefaultCollection`).
    pub api: String,
}

/// What `hosts_detect` answers for the active repository's `origin`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedHost {
    pub kind: HostKind,
    pub host: String,
    pub api: String,
    /// `owner/name`, the project path, or `<org>/<project>/<repo>` (Azure).
    pub project: String,
    /// A token for the host is in the keychain.
    pub has_token: bool,
}

/// What the app, the CLI and the MCP server call (strand H).
pub trait HostService: Send + Sync {
    fn list(&self) -> Result<Vec<HostConfig>, AppError>;
    fn save(&self, host: &HostConfig) -> Result<Vec<HostConfig>, AppError>;
    fn remove(&self, host: &str) -> Result<Vec<HostConfig>, AppError>;
    fn detect(&self, worktree: &Path) -> Result<Option<DetectedHost>, AppError>;
}

/// Seam of `crate::sync::review_repo`: the review repository of a remote URL. Body: the kit's
/// detection (GitHub, GitLab), until strand H lands.
pub fn detect(remote_url: &str) -> Option<ReviewRepo> {
    tk_review::detect(remote_url, &[])
}

/// Seam of `crate::sync::create_pull_request`: the provider for `repo`. Body: the kit's
/// (GitHub, GitLab), until strand H adds the hosts of `gt-hosts`.
pub fn provider<'t, T: Transport>(
    transport: &'t T,
    repo: &ReviewRepo,
    token: &str,
) -> Box<dyn ReviewProvider<()> + 't> {
    tk_review::provider::<_, ()>(transport, repo, token, crate::git::PRODUCT.name)
}
