// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Errors the command layer hands to the UI, the CLI and the MCP server.
//!
//! Serialized as `{ "kind": "...", "message": "..." }`. Git errors arrive as `GitError` from
//! `tk-git-types` (seam N7) and get their own variant once tailor-kit is in (strand K4).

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
}

impl AppError {
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound {
            message: message.into(),
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid {
            message: message.into(),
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
