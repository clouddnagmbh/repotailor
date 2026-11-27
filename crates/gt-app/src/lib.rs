// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Command layer of GitTailor, shared by the desktop app, the CLI and the MCP server
//! (product principle 6). It owns what is GitTailor's own: the set of open repositories,
//! profiles (wave 1) and the operation log (wave 2). Git itself lives in `tk-git` (tailor-kit).

pub mod dryrun;
pub mod error;
pub mod git;
pub mod oplog;
pub mod parking;
pub mod profiles;
pub mod radar;
pub mod repos;
pub mod rescue;
pub mod signing;
pub mod ssh;
pub mod staging;
pub mod sync;
pub mod timemachine;
pub mod undo;
pub mod workspace;
pub mod worktree;

pub use error::AppError;
pub use repos::{RepoSet, RepoTab};
pub use worktree::find_worktree;
