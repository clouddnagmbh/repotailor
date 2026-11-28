// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Command layer of RepoTailor, shared by the desktop app, the CLI and the MCP server
//! (product principle 6). It owns what is RepoTailor's own: the set of open repositories,
//! profiles (wave 1) and the operation log (wave 2). Git itself lives in `tk-git` (tailor-kit).

pub mod ai;
pub mod back;
pub mod branches_overview;
pub mod dryrun;
pub mod error;
pub mod features;
pub mod flow;
pub mod git;
pub mod gitcmd;
pub mod groups;
pub mod hooks;
pub mod hosts;
pub mod lease;
pub mod lfs;
pub mod lockfile;
pub mod maintenance;
pub mod mask;
pub mod open;
pub mod oplog;
pub mod parking;
pub mod plugins;
pub mod practice;
pub mod profiles;
pub mod radar;
pub mod rebase;
pub mod repos;
pub mod rescue;
pub mod signing;
pub mod ssh;
pub mod stacks;
pub mod staging;
pub mod stats;
pub mod submodules;
pub mod sync;
pub mod sync_overview;
pub mod team;
pub mod timemachine;
pub mod undo;
pub mod workspace;
pub mod worktree;

pub use error::AppError;
pub use repos::{RepoSet, RepoTab};
pub use worktree::find_worktree;
