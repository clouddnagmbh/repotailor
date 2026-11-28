// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Generates one `allow-<command>` permission per app command, so the capability in
//! `capabilities/default.json` lists exactly what the webview may call. Keep this list in sync
//! with `generate_handler!` in `src/lib.rs` and `COMMANDS` in `../src/backend.ts`
//! (`npm test -w apps/desktop` checks all four).

const COMMANDS: &[&str] = &[
    // Wave 0, strand G2: repository tabs.
    "tabs_list",
    "tabs_pick",
    "tabs_open",
    "tabs_activate",
    "tabs_close",
    "tabs_reorder",
    // Wave 0, gate point G-11: the read operations of the Git core, on the active tab.
    "git_status",
    "git_diff",
    "git_log",
    "git_branches",
    "git_rev_parse",
    "git_show",
    "git_file_log",
    "git_graph",
    "git_refs",
    "git_changes",
    "git_file_diff",
    "git_remotes",
    "git_stashes",
    "git_last_action",
    "git_working_copy",
    "git_file_tree",
    "git_blob",
    "git_blame",
    "git_search_history",
    "git_reflog",
    "git_commit_info",
    // Wave 1 (interface commit): stubs that answer `unsupported` until their strand lands.
    // Strand A.
    "ssh_keys",
    "ssh_agent",
    "ssh_generate_key",
    "ssh_import_key",
    "ssh_delete_key",
    "ssh_restore_key",
    "ssh_set_passphrase",
    "ssh_forget_passphrase",
    "ssh_known_hosts",
    "ssh_remove_known_host",
    "ssh_pending_host_keys",
    "ssh_answer_host_key",
    // Strand B.
    "git_index_diff",
    "git_stage",
    "git_unstage",
    "git_stage_patch",
    "git_unstage_patch",
    "git_discard_patch",
    "git_restore_discard",
    // Strand C.
    "repos_summary",
    "repos_worktrees",
    "repos_recent",
    "repos_fetch_issues",
    "repos_sync_settings",
    "repos_set_sync_settings",
    "repos_clone",
    "repos_init",
    // Strand D.
    "signing_capabilities",
    "signing_gpg_keys",
    "signing_allowed_signers",
    "signing_allow_signer",
    "signing_remove_signer",
    "git_verify",
    // Strand E.
    "profiles_list",
    "profiles_save",
    "profiles_delete",
    "profiles_set_default",
    "profiles_assign",
    "profiles_resolve",
    // Strand F.
    "git_plan",
    "git_apply",
    "git_undo",
    "git_commit",
    "git_commit_staged",
    "git_checkout",
    "git_create_branch",
    "git_push",
    "git_pull",
    "git_conflict",
    "git_resolve",
    "git_resolve_text",
    "git_identity",
    "git_set_identity",
    "git_has_credentials",
    "git_set_credentials",
    "git_delete_credentials",
    "git_scan",
    "git_config",
    "review_repo",
    "review_has_token",
    "review_set_token",
    "review_delete_token",
    "review_create",
    "review_list",
    "review_open",
    "review_comments",
    "review_ci",
    "review_comment",
    // Wave 2 (interface commit): stubs that answer `unsupported` until their strand lands.
    // Strand A.
    "tm_timeline",
    "tm_snapshot",
    "tm_restore_plan",
    "tm_restore",
    "tm_settings",
    "tm_set_settings",
    "tm_recovery",
    "tm_resolve_recovery",
    "tm_file_diff",
    // Strand B.
    "undo_state",
    "undo_undo",
    "undo_redo",
    // Strand C.
    "dryrun_run",
    "dryrun_file_diff",
    "dryrun_accept",
    "dryrun_discard",
    // Strand D.
    "radar_get",
    "radar_refresh",
    // Strand E.
    "parking_list",
    "parking_switch",
    "parking_unpark",
    "parking_drop",
    "parking_settings",
    "parking_set_settings",
    // Strand F.
    "secrets_scan_outgoing",
    "secrets_scan_history",
    "secrets_rescue_plan",
    "secrets_rescue",
    // Wave 3 (interface commit): stubs that answer `unsupported` until their strand lands.
    // Strand A.
    "rebase_todo",
    "rebase_preview",
    "rebase_progress",
    "rebase_start",
    "rebase_continue",
    "rebase_skip",
    "rebase_abort",
    "rebase_pull",
    // Strand B.
    "lease_protected",
    "lease_set_protected",
    "lease_plan",
    "lease_push",
    // Strand C.
    "stacks_list",
    "stacks_track",
    "stacks_untrack",
    "stacks_create",
    "stacks_restack_plan",
    "stacks_restack",
    "stacks_push",
    "stacks_pull_requests",
    "flow_config",
    "flow_init",
    "flow_start",
    "flow_finish",
    // Strand D.
    "submodules_list",
    "submodules_update",
    "submodules_add",
    "submodules_remove",
    "submodules_commit",
    "sparse_get",
    "sparse_set",
    "worktrees_add",
    "worktrees_remove",
    // Strand E.
    "lfs_status",
    "lfs_pull",
    "lfs_track",
    "lfs_untrack",
    "lfs_progress",
    // Strand F.
    "hooks_environment",
    "hooks_list",
    "hooks_runs",
    "hooks_cancel",
    "hooks_skip_next",
    "tools_list",
    "tools_diff",
    "tools_merge",
    "tools_open",
    // Strand G.
    "plugins_list",
    "plugins_set_enabled",
    "plugins_install",
    "plugins_remove",
    "structure_differs",
    "structure_diff",
    // Strand H.
    "hosts_list",
    "hosts_save",
    "hosts_remove",
    "hosts_detect",
    // Wave 5: the feature switch.
    "features_enabled",
    // Wave 7 (interface commit): stubs that answer `unsupported` until their strand lands.
    // Strand A: the built-in terminal.
    "terminal_settings",
    "terminal_set_settings",
    "terminal_spawn",
    "terminal_list",
    "terminal_write",
    "terminal_resize",
    "terminal_close",
    // Strand B: repository groups.
    "tabs_groups_list",
    "tabs_groups_create",
    "tabs_groups_rename",
    "tabs_groups_assign",
    "tabs_groups_collapse",
    "tabs_groups_remove",
    "tabs_groups_open",
    "tabs_groups_close",
    // Strand D: "Open in RepoTailor" and links.
    "open_parse_link",
    "open_take_pending",
    // Strand E: regenerate lockfiles.
    "lockfile_conflicted",
    "lockfile_plan",
    "lockfile_regenerate",
    // Wave 8: Back.
    "git_previous_branch",
    "git_switch_back",
    // Wave 8 (interface commit): stubs that answer `unsupported` until their strand lands.
    // Strand B: the branch switcher.
    "branches_list",
    // Strand D: remote versus local.
    "sync_overview",
    // Strand E: local statistics.
    "stats_activity",
    "stats_authors",
    "stats_churn",
    "stats_tab_activity",
    "stats_cancel",
    // Wave 4 (interface commit): stubs that answer `unsupported` until their strand lands.
    // Strand A.
    "gitcmd_parse",
    "gitcmd_plan",
    "gitcmd_run",
    "gitcmd_command_for",
    // Strand B.
    "maintenance_branches",
    "maintenance_large_files",
    "maintenance_health",
    "maintenance_cleanup_plan",
    "maintenance_cleanup",
    // Strand C.
    "practice_lessons",
    "practice_start",
    "practice_progress",
    "practice_reset",
    "practice_remove",
    // Strand D.
    "team_rules",
    "team_check_commit",
    "team_trust_hooks",
    "team_init",
    // Strand E.
    "ai_settings",
    "ai_set_settings",
    "ai_has_key",
    "ai_delete_key",
    "ai_has_profile_key",
    "ai_set_profile_key",
    "ai_delete_profile_key",
    "ai_policy",
    "ai_set_device_opt_out",
    "ai_preview",
    "ai_confirm_preview",
    "ai_run",
    "ai_cancel",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("tauri-build");
    // For a distribution that builds its own binary from this crate: its build script gets the
    // command list and the capabilities folder as `DEP_RPT_DESKTOP_*` (see `links`).
    println!("cargo::metadata=commands={}", COMMANDS.join(","));
    // Read at run time, not with `env!`: a build-script binary reused from another checkout
    // (shared target dir) would otherwise hand out that checkout's path.
    let capabilities =
        std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"))
            .join("capabilities");
    println!("cargo::metadata=capabilities={}", capabilities.display());
}
