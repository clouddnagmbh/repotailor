// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! "Open in GitTailor" and `gittailor://` links (wave 7, strand D; interface).
//!
//! The rules (docs/wellen/welle-7.md, decision 4):
//! - `gittailor://open?path=<path>` opens a folder as a tab; `gittailor://clone?url=<url>` opens
//!   the clone dialog **prefilled and never starts a clone**: the user confirms, and chooses the
//!   target folder. Only `https://`, `ssh://` and `git@host:path` URLs are accepted.
//! - A running app receives calls through a single instance; a call before the window listens is
//!   queued ([`OpenService::take_pending`]) and delivered once.
//! - The CLI `gittailor open <path>` starts the app or notifies the running one.
//! - A link only ever asks the app to show something; nothing is changed by a link alone.

use serde::{Deserialize, Serialize};

use crate::AppError;

/// The URL scheme.
pub const SCHEME: &str = "gittailor";
/// The longest link text taken in, in bytes.
pub const MAX_LINK: usize = 4096;
/// Name of the Tauri event that carries a [`DeepLink`] to a running window.
pub const EVENT: &str = "open://link";

/// What a link or a shell integration asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DeepLink {
    /// Open this folder (its working tree) as a tab.
    Open { path: String },
    /// Show the clone dialog with this URL filled in.
    Clone { url: String },
}

/// What the desktop and the CLI call (strand D).
pub trait OpenService: Send + Sync {
    /// Reads a `gittailor://` link; refused with `invalid` for another scheme, an unknown
    /// action, a missing or malformed parameter or a URL that is not clonable (see above).
    fn parse(&self, link: &str) -> Result<DeepLink, AppError>;
    /// The calls received before the window listened, oldest first; the queue is emptied.
    fn take_pending(&self) -> Result<Vec<DeepLink>, AppError>;
}

/// Parses a link (body of strand D).
pub fn parse_link(_link: &str) -> Result<DeepLink, AppError> {
    Err(AppError::coming(7, "D", "`gittailor://` links"))
}

/// The open service (body of strand D).
#[derive(Debug, Default, Clone, Copy)]
pub struct Opener;

impl OpenService for Opener {
    fn parse(&self, link: &str) -> Result<DeepLink, AppError> {
        parse_link(link)
    }
    fn take_pending(&self) -> Result<Vec<DeepLink>, AppError> {
        Ok(Vec::new())
    }
}
