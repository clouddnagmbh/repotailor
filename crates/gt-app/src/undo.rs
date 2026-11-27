// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! The minimal undo contract of wave 1 (product principle 3; wave 2 generalises the operation
//! log). Every command of the desktop app that is not read-only is listed here with the way it is
//! taken back. `npm test -w apps/desktop` fails when a command is neither here nor in the
//! `READ_ONLY` list of `apps/desktop/src/backend.ts`.
//!
//! The rules (details in `docs/wellen/welle-1.md`):
//! 1. What changes refs or working files runs through `GitApi.plan`/`apply`: the kit writes a backup
//!    ref `refs/gittailor/backup/<unix>/…` and a journal entry; `GitApi.undo` takes it back.
//! 2. Index changes are undone by their inverse command.
//! 3. What destroys work (discarding lines, deleting a key or a profile) first writes a restorable
//!    copy (backup ref, trash folder, `.bak` file).
//! 4. Push is fast-forward only, never force. Its undo (decided 27.11.2026) sets the remote branch
//!    back with a lease against the pushed value, only while the remote still points there, and
//!    never on a protected branch unless the repository allows it; else it is refused and a
//!    revert commit is offered. What stays `Remote` is what lives on the Git host only.

use serde::{Deserialize, Serialize};

/// How a write command is taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Undo {
    /// Kit journal and backup ref (`GitApi.undo`).
    Journal,
    /// The opposite command undoes it (stage/unstage, set/forget).
    Inverse,
    /// A restorable copy is kept first (backup ref of the working files, trash folder, `.bak`).
    Trash,
    /// Lives on the Git host and is taken back there (a pull request is closed on the host);
    /// loses nothing locally.
    Remote,
}

/// Every write command of wave 1 and its [`Undo`] class, by Tauri command name.
pub const WRITE_COMMANDS: &[(&str, Undo)] = &[
    // Wave 0: the list of open tabs (`repositories.json`), closing undoes opening.
    ("tabs_pick", Undo::Inverse),
    ("tabs_open", Undo::Inverse),
    ("tabs_activate", Undo::Inverse),
    ("tabs_close", Undo::Inverse),
    ("tabs_reorder", Undo::Inverse),
    // Strand A: SSH.
    ("ssh_generate_key", Undo::Inverse),
    ("ssh_import_key", Undo::Inverse),
    ("ssh_delete_key", Undo::Trash),
    ("ssh_restore_key", Undo::Inverse),
    ("ssh_set_passphrase", Undo::Inverse),
    ("ssh_forget_passphrase", Undo::Inverse),
    ("ssh_remove_known_host", Undo::Trash),
    ("ssh_answer_host_key", Undo::Inverse),
    // Strand B: staging.
    ("git_stage", Undo::Inverse),
    ("git_unstage", Undo::Inverse),
    ("git_stage_patch", Undo::Inverse),
    ("git_unstage_patch", Undo::Inverse),
    ("git_discard_patch", Undo::Trash),
    // Takes the lines of the last discard back; keeps a backup ref of the file as it is first.
    ("git_restore_discard", Undo::Journal),
    // Strand C: repositories.
    ("repos_set_sync_settings", Undo::Inverse),
    ("repos_clone", Undo::Inverse),
    ("repos_init", Undo::Inverse),
    // Strand D: signing.
    ("signing_allow_signer", Undo::Trash),
    ("signing_remove_signer", Undo::Trash),
    // Strand E: profiles.
    ("profiles_save", Undo::Trash),
    ("profiles_delete", Undo::Trash),
    ("profiles_set_default", Undo::Trash),
    ("profiles_assign", Undo::Inverse),
    // Strand F: commit and sync. `git_apply` runs every `GitAction` (commit, amend, pull, branch
    // actions, push and publish, ...) with a backup ref and a journal entry. The direct commands
    // below are thin forms of the same actions.
    ("git_apply", Undo::Journal),
    ("git_undo", Undo::Journal),
    ("git_commit", Undo::Journal),
    ("git_commit_staged", Undo::Journal),
    ("git_checkout", Undo::Journal),
    ("git_create_branch", Undo::Journal),
    ("git_pull", Undo::Journal),
    ("git_resolve", Undo::Journal),
    ("git_resolve_text", Undo::Journal),
    ("git_push", Undo::Journal),
    ("git_set_identity", Undo::Trash),
    ("git_set_credentials", Undo::Inverse),
    ("git_delete_credentials", Undo::Inverse),
    ("review_set_token", Undo::Inverse),
    ("review_delete_token", Undo::Inverse),
    ("review_create", Undo::Remote),
];
