// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The SSH agent: on macOS and Unix the socket in `SSH_AUTH_SOCK`; on Windows the OpenSSH agent's
//! pipe (`\\.\pipe\openssh-ssh-agent`, or the pipe `SSH_AUTH_SOCK` names), then Pageant. The agent
//! signs; RepoTailor never sees the private key of a key the agent holds.

use std::path::PathBuf;

use rpt_app::ssh::{SshAgentSource, SshAgentStatus};
use russh::keys::PublicKey;
use russh::keys::agent::client::{AgentClient, AgentStream};

use crate::keys::fingerprint;

/// Where RepoTailor looks for the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentSource {
    /// The user's agent, found as described above.
    Auto,
    /// This socket (Unix) or pipe (Windows); tests point it at their own agent.
    Path(PathBuf),
    /// Do not use an agent.
    None,
}

pub(crate) type Agent = AgentClient<Box<dyn AgentStream + Send + Unpin + 'static>>;

#[cfg(unix)]
async fn open_path(path: &std::path::Path) -> Option<Agent> {
    AgentClient::connect_uds(path)
        .await
        .ok()
        .map(AgentClient::dynamic)
}

#[cfg(windows)]
async fn open_path(path: &std::path::Path) -> Option<Agent> {
    AgentClient::connect_named_pipe(path.as_os_str())
        .await
        .ok()
        .map(AgentClient::dynamic)
}

/// Connects to the agent and lists its keys; `None` when there is none (or it holds nothing it
/// would tell).
pub(crate) async fn connect(
    source: &AgentSource,
) -> Option<(SshAgentSource, Agent, Vec<PublicKey>)> {
    let path = match source {
        AgentSource::None => return None,
        AgentSource::Path(p) => Some(p.clone()),
        AgentSource::Auto => std::env::var_os("SSH_AUTH_SOCK")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from),
    };
    #[cfg(windows)]
    let path = path.or_else(|| {
        (*source == AgentSource::Auto).then(|| PathBuf::from(r"\\.\pipe\openssh-ssh-agent"))
    });
    if let Some(path) = path
        && let Some(mut agent) = open_path(&path).await
        && let Ok(keys) = agent.request_identities().await
    {
        return Some((SshAgentSource::Openssh, agent, plain(keys)));
    }
    #[cfg(windows)]
    if *source == AgentSource::Auto {
        let mut agent = AgentClient::connect_pageant().await.dynamic();
        if let Ok(keys) = agent.request_identities().await {
            return Some((SshAgentSource::Pageant, agent, plain(keys)));
        }
    }
    None
}

/// The agent's keys (a certificate counts as the key it certifies).
fn plain(identities: Vec<russh::keys::agent::AgentIdentity>) -> Vec<PublicKey> {
    identities
        .iter()
        .map(|i| i.public_key().into_owned())
        .collect()
}

/// What the settings page shows.
pub(crate) async fn status(source: &AgentSource) -> SshAgentStatus {
    match connect(source).await {
        Some((source, _, keys)) => SshAgentStatus {
            source,
            fingerprints: keys.iter().map(fingerprint).collect(),
        },
        None => SshAgentStatus {
            source: SshAgentSource::None,
            fingerprints: Vec::new(),
        },
    }
}
