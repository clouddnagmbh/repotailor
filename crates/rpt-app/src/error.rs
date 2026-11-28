// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Errors the command layer hands to the UI, the CLI and the MCP server.
//!
//! Serialized as `{ "kind": "...", "message": "..." }`. Git errors arrive as `GitError` from
//! `tk-git-types` (seam N7) and are converted by `From<GitError>`: the kinds `git`, `git-auth`
//! and `unsupported` are the ones the kit's Git views check for.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum AppError {
    /// The thing asked for (a repository tab, a file) does not exist.
    #[error("not found: {message}")]
    NotFound { message: String },
    /// The input or a stored file is malformed.
    #[error("invalid: {message}")]
    Invalid { message: String },
    /// Reading or writing a file failed.
    #[error("i/o: {message}")]
    Io { message: String },
    /// A Git operation failed or was refused (`GitError::Failed`, `SecretsFound`, `Host`).
    #[error("{message}")]
    Git { message: String },
    /// A remote asks for credentials; `message` is the host (`GitError::Auth`).
    #[error("authentication required for {message}")]
    GitAuth { message: String },
    /// Something the core does not do (yet) (`GitError::Unsupported`).
    #[error("{message}")]
    Unsupported { message: String },
}

impl AppError {
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound {
            message: message.into(),
        }
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::Unsupported {
            message: message.into(),
        }
    }

    /// The answer of a wave-1 interface stub until its strand lands.
    pub fn not_yet(strand: &str, what: &str) -> Self {
        Self::coming(1, strand, what)
    }

    /// The answer of an interface stub until its strand lands: "… (wave N, strand X)".
    pub fn coming(wave: u8, strand: &str, what: &str) -> Self {
        Self::unsupported(format!(
            "{what} is not available yet (wave {wave}, strand {strand})"
        ))
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid {
            message: message.into(),
        }
    }
}

impl From<tk_git_types::GitError> for AppError {
    fn from(e: tk_git_types::GitError) -> Self {
        use tk_git_types::GitError as E;
        match e {
            E::Auth(host) => Self::GitAuth { message: host },
            E::Unsupported(message) => Self::Unsupported { message },
            E::Io(message) => Self::Io { message },
            other => Self::Git {
                message: other.to_string(),
            },
        }
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::Io {
            message: e.to_string(),
        }
    }
}
