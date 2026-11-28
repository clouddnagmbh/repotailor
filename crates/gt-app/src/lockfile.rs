// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Lockfile conflicts solved by regenerating (wave 7, strand E; interface). A conflict in a
//! lockfile is not resolved line by line: the file is produced again from the manifest the merge
//! already settled.
//!
//! The rules (docs/wellen/welle-7.md, decision 5):
//! - The per-entry merger plugin stays the first attempt (`crate::plugins`); this is what the app
//!   offers for the conflicts it leaves.
//! - The command is shown first ([`RegeneratePlan`]) and runs only after the user confirmed it,
//!   as an argument list and never through a shell, like an external tool (`crate::hooks`).
//!   `.gittailor.yml` can replace the default command per lockfile ([`LockfileOverrides`]).
//! - The result is the operation [`ACTION_REGENERATE`] (`undo::record`, class `Log`): the
//!   snapshot before it holds the conflicted file, undo brings it back byte for byte. When the
//!   command fails or the tool is missing nothing changes (the file keeps its conflict markers).
//! - No network use of GitTailor itself; the user's tool may fetch packages, as it does on the
//!   command line.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::oplog::OperationResult;

/// The operation-log tag of a regeneration.
pub const ACTION_REGENERATE: &str = "lockfile-regenerate";

/// The lockfiles GitTailor knows, by the tool that writes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LockfileKind {
    /// `package-lock.json`.
    Npm,
    /// `Cargo.lock`.
    Cargo,
    /// `yarn.lock`.
    Yarn,
    /// `pnpm-lock.yaml`.
    Pnpm,
    /// `poetry.lock`.
    Poetry,
    /// `composer.lock`.
    Composer,
    /// `Gemfile.lock`.
    Bundler,
}

impl LockfileKind {
    pub const ALL: [LockfileKind; 7] = [
        Self::Npm,
        Self::Cargo,
        Self::Yarn,
        Self::Pnpm,
        Self::Poetry,
        Self::Composer,
        Self::Bundler,
    ];

    /// The file name (`package-lock.json`).
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Npm => "package-lock.json",
            Self::Cargo => "Cargo.lock",
            Self::Yarn => "yarn.lock",
            Self::Pnpm => "pnpm-lock.yaml",
            Self::Poetry => "poetry.lock",
            Self::Composer => "composer.lock",
            Self::Bundler => "Gemfile.lock",
        }
    }

    /// The kind of a file by its name (any folder), `None` for every other file.
    pub fn of(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next().unwrap_or(path);
        Self::ALL.into_iter().find(|k| k.file_name() == name)
    }

    /// The command that writes the file again, as an argument list (the default of the table in
    /// the gate document: `npm install --package-lock-only`, `cargo generate-lockfile`, …).
    pub fn default_command(self) -> &'static [&'static str] {
        match self {
            Self::Npm => &["npm", "install", "--package-lock-only"],
            Self::Cargo => &["cargo", "generate-lockfile"],
            Self::Yarn => &["yarn", "install", "--mode", "update-lockfile"],
            Self::Pnpm => &["pnpm", "install", "--lockfile-only"],
            Self::Poetry => &["poetry", "lock"],
            Self::Composer => &["composer", "update", "--lock", "--no-install"],
            Self::Bundler => &["bundle", "lock"],
        }
    }
}

/// What would run, shown before anything does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegeneratePlan {
    /// Repository-relative path with a leading `/` of the conflicted lockfile.
    pub path: String,
    pub kind: LockfileKind,
    /// The program and its arguments; never passed to a shell.
    pub command: Vec<String>,
    /// The working directory: the folder of the lockfile.
    pub cwd: String,
    /// The command comes from `.gittailor.yml`, not from the table of defaults.
    #[serde(default)]
    pub overridden: bool,
}

/// Commands that replace the defaults, by lockfile kind (the `.gittailor.yml` key `lockfiles`,
/// read by strand E in `team/parse.rs`; an optional key of schema 1).
pub type LockfileOverrides = BTreeMap<LockfileKind, Vec<String>>;

/// What the app, the CLI and the MCP server (read part) call (strand E).
pub trait LockfileService: Send + Sync {
    /// The lockfiles that are in conflict now, each with its plan; empty without a merge or a
    /// rebase that stopped on one.
    fn conflicted(&self, worktree: &Path) -> Result<Vec<RegeneratePlan>, AppError>;
    /// The plan for `path` (refused when it is not a conflicted lockfile).
    fn plan(&self, worktree: &Path, path: &str) -> Result<RegeneratePlan, AppError>;
    /// Runs `plan` (the one `plan` answered, confirmed by the user) as the operation
    /// [`ACTION_REGENERATE`]; marks the file resolved only when the command succeeded.
    fn regenerate(
        &self,
        worktree: &Path,
        plan: &RegeneratePlan,
    ) -> Result<OperationResult, AppError>;
}

/// The lockfile service (body of strand E).
#[derive(Debug, Default, Clone, Copy)]
pub struct Lockfiles;

impl LockfileService for Lockfiles {
    fn conflicted(&self, _: &Path) -> Result<Vec<RegeneratePlan>, AppError> {
        Ok(Vec::new())
    }
    fn plan(&self, _: &Path, _: &str) -> Result<RegeneratePlan, AppError> {
        Err(AppError::coming(7, "E", "regenerating a lockfile"))
    }
    fn regenerate(&self, _: &Path, _: &RegeneratePlan) -> Result<OperationResult, AppError> {
        Err(AppError::coming(7, "E", "regenerating a lockfile"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_are_found_by_file_name_in_any_folder() {
        assert_eq!(
            LockfileKind::of("/web/package-lock.json"),
            Some(LockfileKind::Npm)
        );
        assert_eq!(LockfileKind::of("Cargo.lock"), Some(LockfileKind::Cargo));
        assert_eq!(LockfileKind::of("/a/Cargo.toml"), None);
        for kind in LockfileKind::ALL {
            assert_eq!(LockfileKind::of(kind.file_name()), Some(kind));
            assert!(!kind.default_command().is_empty());
        }
    }
}
