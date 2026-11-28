// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! More Git hosts for pull requests (wave 3, strand H; interface): Bitbucket (Cloud and Data
//! Center), Azure DevOps (Services and Server), Gitea/Forgejo, next to the kit's GitHub and
//! GitLab.
//!
//! The kit keeps only the identifiers and the URL detection (`tk_review::ReviewKind`, tailor-kit
//! `w3/review-kinds`); the providers live in the crate `rpt-hosts` (licence boundary: further
//! hosts are built here). The review commands of `crate::sync` pick the host through
//! [`detect`] and the provider through [`provider`]. Self-hosted hosts the user adds live per
//! device in `<config>/hosts.json` ([`HOSTS_FILE`], version 1; damaged or newer is never
//! overwritten); tokens in the keychain (`tk_review::token_slot`), never in a file.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tk_net::transport::Transport;
use tk_review::{ReviewHost, ReviewKind, ReviewProvider, ReviewRepo};

use crate::AppError;
use crate::sync::SecretStore;

/// `<config>/hosts.json`.
pub const HOSTS_FILE: &str = "hosts.json";
/// The file format this build reads and writes.
pub const HOSTS_VERSION: u32 = 1;

/// The kinds of Git host RepoTailor talks to (`tk_review::ReviewKind` plus the three of wave 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostKind {
    Github,
    Gitlab,
    Bitbucket,
    Azure,
    Gitea,
}

impl From<HostKind> for ReviewKind {
    fn from(kind: HostKind) -> Self {
        match kind {
            HostKind::Github => ReviewKind::Github,
            HostKind::Gitlab => ReviewKind::Gitlab,
            HostKind::Bitbucket => ReviewKind::Bitbucket,
            HostKind::Azure => ReviewKind::Azure,
            HostKind::Gitea => ReviewKind::Gitea,
        }
    }
}

impl From<ReviewKind> for HostKind {
    fn from(kind: ReviewKind) -> Self {
        match kind {
            ReviewKind::Github => HostKind::Github,
            ReviewKind::Gitlab => HostKind::Gitlab,
            ReviewKind::Bitbucket => HostKind::Bitbucket,
            ReviewKind::Azure => HostKind::Azure,
            ReviewKind::Gitea => HostKind::Gitea,
        }
    }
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

#[derive(Serialize, Deserialize)]
struct HostsFile {
    version: u32,
    #[serde(default)]
    hosts: Vec<HostConfig>,
}

fn io_err(path: &Path, e: std::io::Error) -> AppError {
    AppError::Io {
        message: format!("{}: {e}", path.display()),
    }
}

fn review_hosts(list: &[HostConfig]) -> Vec<ReviewHost> {
    list.iter()
        .map(|h| ReviewHost {
            host: h.host.clone(),
            kind: h.kind.into(),
            api: h.api.clone(),
        })
        .collect()
}

/// Checks a list before it is saved (a host name, an `http(s)://` API base, no duplicates) and
/// returns it normalised.
pub fn normalize(list: &[HostConfig]) -> Result<Vec<HostConfig>, AppError> {
    let hosts = tk_review::normalize_hosts(&review_hosts(list))
        .map_err(|e| AppError::invalid(e.to_string()))?;
    Ok(hosts
        .into_iter()
        .map(|h| HostConfig {
            host: h.host,
            kind: h.kind.into(),
            api: h.api,
        })
        .collect())
}

/// Reads `hosts.json`: missing is empty; damaged or newer is an error (and the file stays).
pub fn load_file(path: &Path) -> Result<Vec<HostConfig>, AppError> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_err(path, e)),
    };
    let file: HostsFile = serde_json::from_str(&text)
        .map_err(|e| AppError::invalid(format!("{}: {e}", path.display())))?;
    if file.version > HOSTS_VERSION {
        return Err(AppError::invalid(format!(
            "{}: version {} is newer than this app ({HOSTS_VERSION})",
            path.display(),
            file.version
        )));
    }
    Ok(file.hosts)
}

/// Writes atomically (temporary file, then rename); the previous file stays as `.bak`. Never
/// holds a token.
pub fn save_file(path: &Path, hosts: &[HostConfig]) -> Result<(), AppError> {
    let file = HostsFile {
        version: HOSTS_VERSION,
        hosts: hosts.to_vec(),
    };
    let json = serde_json::to_string_pretty(&file).map_err(|e| AppError::invalid(e.to_string()))?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    }
    if path.exists() {
        let mut bak = path.as_os_str().to_owned();
        bak.push(".bak");
        fs::copy(path, PathBuf::from(bak)).map_err(|e| io_err(path, e))?;
    }
    let tmp = path.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp).map_err(|e| io_err(&tmp, e))?;
        f.write_all(json.as_bytes()).map_err(|e| io_err(&tmp, e))?;
        f.sync_all().map_err(|e| io_err(&tmp, e))?;
    }
    fs::rename(&tmp, path).map_err(|e| io_err(path, e))
}

/// The config folder `detect` reads `hosts.json` from; the desktop sets it at startup (and tests
/// per process). Without it only the public hosts are known.
static CONFIG_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_config_dir(dir: Option<PathBuf>) {
    *CONFIG_DIR.lock().unwrap_or_else(|e| e.into_inner()) = dir;
}

fn configured_hosts() -> Vec<HostConfig> {
    let dir = CONFIG_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // A damaged file hides the list (the settings page says so); it is never touched here.
    dir.and_then(|d| load_file(&d.join(HOSTS_FILE)).ok())
        .unwrap_or_default()
}

/// The review repository of `remote_url` with the given self-hosted hosts.
pub fn detect_with(remote_url: &str, hosts: &[HostConfig]) -> Option<ReviewRepo> {
    tk_review::detect(remote_url, &review_hosts(hosts))
}

/// Seam of `crate::sync::review_repo`: the review repository of a remote URL: the public hosts
/// (GitHub, GitLab, Bitbucket Cloud, Codeberg, Azure DevOps Services) and the user's own list.
pub fn detect(remote_url: &str) -> Option<ReviewRepo> {
    detect_with(remote_url, &configured_hosts())
}

/// Seam of `crate::sync::create_pull_request`: the provider for `repo` (the kit's for GitHub and
/// GitLab, `rpt-hosts` for the others).
pub fn provider<'t, T: Transport>(
    transport: &'t T,
    repo: &ReviewRepo,
    token: &str,
) -> Box<dyn ReviewProvider<()> + 't> {
    rpt_hosts::provider::<_, ()>(transport, repo, token, crate::git::PRODUCT.name)
}

/// [`HostService`] on `<config>/hosts.json` and the keychain.
pub struct FileHosts {
    path: PathBuf,
    store: Arc<dyn SecretStore + Send + Sync>,
}

impl FileHosts {
    pub fn new(config_dir: &Path, store: Arc<dyn SecretStore + Send + Sync>) -> Self {
        Self {
            path: config_dir.join(HOSTS_FILE),
            store,
        }
    }
}

impl HostService for FileHosts {
    fn list(&self) -> Result<Vec<HostConfig>, AppError> {
        load_file(&self.path)
    }

    fn save(&self, host: &HostConfig) -> Result<Vec<HostConfig>, AppError> {
        // Reading first: a damaged or newer file stops the save before anything is written.
        let mut list = load_file(&self.path)?;
        let key = host.host.trim().to_ascii_lowercase();
        match list.iter_mut().find(|h| h.host.eq_ignore_ascii_case(&key)) {
            Some(existing) => *existing = host.clone(),
            None => list.push(host.clone()),
        }
        let list = normalize(&list)?;
        save_file(&self.path, &list)?;
        Ok(list)
    }

    fn remove(&self, host: &str) -> Result<Vec<HostConfig>, AppError> {
        let mut list = load_file(&self.path)?;
        let before = list.len();
        list.retain(|h| !h.host.eq_ignore_ascii_case(host.trim()));
        if list.len() != before {
            save_file(&self.path, &list)?;
        }
        Ok(list)
    }

    fn detect(&self, worktree: &Path) -> Result<Option<DetectedHost>, AppError> {
        let list = load_file(&self.path)?;
        let remotes = crate::git::read::remotes(worktree)?;
        let Some(repo) = remotes
            .iter()
            .find(|r| r.name == "origin")
            .and_then(|r| detect_with(&r.url, &list))
        else {
            return Ok(None);
        };
        let has_token = crate::sync::has_token(self.store.as_ref(), &repo.host)?;
        Ok(Some(DetectedHost {
            kind: repo.kind.into(),
            host: repo.host,
            api: repo.api,
            project: repo.project,
            has_token,
        }))
    }
}
