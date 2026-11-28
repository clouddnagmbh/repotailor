// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The RepoTailor desktop app: a Tauri 2 shell over `rpt-app`.
//!
//! [`builder`] is the whole app without `run`, so a distribution (repotailor-pro) can build its
//! own binary from it: it adds its Tauri plugins with `.plugin(…)` and its state with
//! `.manage(…)`, and reads the command list and capabilities from `DEP_RPT_DESKTOP_*`.

pub mod ai;
pub mod back;
pub mod dryrun;
pub mod features;
pub mod git;
pub mod gitcmd;
pub mod groups;
pub mod hooks;
pub mod hosts;
pub mod lease;
pub mod lfs;
pub mod lockfile;
pub mod maintenance;
pub mod open;
pub mod overview;
pub mod parking;
pub mod perf;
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
pub mod tabs;
pub mod team;
pub mod terminal;
pub mod timemachine;
pub mod undo;

use std::path::PathBuf;

use rpt_app::{AppError, RepoSet};
use tauri::{Manager as _, State};
use tauri_plugin_dialog::DialogExt as _;

use crate::tabs::Tabs;

/// The config folder: `$RPT_CONFIG_DIR` (tests, measurements), else the app's own.
fn config_dir(app: &tauri::App) -> PathBuf {
    std::env::var_os("RPT_CONFIG_DIR")
        .map(PathBuf::from)
        .or_else(|| app.path().app_config_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn builder() -> tauri::Builder<tauri::Wry> {
    tauri::Builder::default()
        // First, as the plugin asks: a second start hands its command line to the running app
        // (links, "Open with" folders; wave 7, strand D) and ends. It brings no window API.
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            let cwd = std::path::PathBuf::from(cwd);
            open::handle_args(app, args.get(1..).unwrap_or_default(), Some(&cwd));
        }))
        .plugin(open::plugin())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let home = app.path().home_dir().ok();
            if let Some(home) = &home {
                ssh::setup(app.handle(), home.clone(), config_dir(app));
            }
            let (tabs, error) = Tabs::load(&config_dir(app), home.clone());
            if let Some(e) = error {
                eprintln!("RepoTailor: {e}");
            }
            app.manage(tabs);
            let profiles = rpt_app::profiles::Profiles::load(&config_dir(app), home);
            if let Some(e) = profiles.problem() {
                eprintln!("RepoTailor: {e}");
            }
            let profiles = std::sync::Arc::new(profiles);
            ssh::use_profiles(profiles.clone());
            // Team rule `commits.signed`: does the profile of a working tree sign?
            rpt_app::team::set_signing_probe(Some(rpt_app::team::profile_probe(profiles.clone())));
            app.manage(profiles);
            app.manage(repos::Workspace::new(config_dir(app)));
            repos::start_background_fetch(app.handle().clone());
            // Wave 2: the snapshot timer (strand A) and the background radar (strand D).
            timemachine::setup(app.handle());
            radar::setup(app.handle());
            // Wave 3: hook output events (strand F) and the merger plugins (strand G).
            hooks::setup(app.handle());
            plugins::setup(app.handle());
            // Wave 3: the user's own Git hosts (strand H).
            hosts::setup(&config_dir(app));
            // Wave 3, strand E: LFS transfers use the keychain's HTTPS credentials.
            lfs::setup(app.handle());
            // Wave 4: the running AI calls (strand E).
            ai::setup(app.handle());
            // Wave 7: the terminal's sessions (strand A).
            terminal::setup(app.handle());
            // Wave 7: the links and folders this start was given (strand D).
            open::setup(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            tabs_list,
            tabs_pick,
            tabs_open,
            tabs_activate,
            tabs_close,
            tabs_reorder,
            git::git_status,
            git::git_diff,
            git::git_log,
            git::git_branches,
            git::git_rev_parse,
            git::git_show,
            git::git_file_log,
            git::git_graph,
            git::git_refs,
            git::git_changes,
            git::git_file_diff,
            git::git_remotes,
            git::git_stashes,
            git::git_last_action,
            git::git_working_copy,
            git::git_file_tree,
            git::git_blob,
            git::git_blame,
            git::git_search_history,
            git::git_reflog,
            git::git_commit_info,
            ssh::ssh_keys,
            ssh::ssh_agent,
            ssh::ssh_generate_key,
            ssh::ssh_import_key,
            ssh::ssh_delete_key,
            ssh::ssh_restore_key,
            ssh::ssh_set_passphrase,
            ssh::ssh_forget_passphrase,
            ssh::ssh_known_hosts,
            ssh::ssh_remove_known_host,
            ssh::ssh_pending_host_keys,
            ssh::ssh_answer_host_key,
            staging::git_index_diff,
            staging::git_stage,
            staging::git_unstage,
            staging::git_stage_patch,
            staging::git_unstage_patch,
            staging::git_discard_patch,
            staging::git_restore_discard,
            repos::repos_summary,
            repos::repos_worktrees,
            repos::repos_recent,
            repos::repos_fetch_issues,
            repos::repos_sync_settings,
            repos::repos_set_sync_settings,
            repos::repos_clone,
            repos::repos_init,
            signing::signing_capabilities,
            signing::signing_gpg_keys,
            signing::signing_allowed_signers,
            signing::signing_allow_signer,
            signing::signing_remove_signer,
            signing::git_verify,
            profiles::profiles_list,
            profiles::profiles_save,
            profiles::profiles_delete,
            profiles::profiles_set_default,
            profiles::profiles_assign,
            profiles::profiles_resolve,
            sync::git_plan,
            sync::git_apply,
            sync::git_undo,
            sync::git_commit,
            sync::git_commit_staged,
            sync::git_checkout,
            sync::git_create_branch,
            sync::git_push,
            sync::git_pull,
            sync::git_conflict,
            sync::git_resolve,
            sync::git_resolve_text,
            sync::git_identity,
            sync::git_set_identity,
            sync::git_has_credentials,
            sync::git_set_credentials,
            sync::git_delete_credentials,
            sync::git_scan,
            sync::git_config,
            sync::review_repo,
            sync::review_has_token,
            sync::review_set_token,
            sync::review_delete_token,
            sync::review_create,
            sync::review_list,
            sync::review_open,
            sync::review_comments,
            sync::review_ci,
            sync::review_comment,
            timemachine::tm_timeline,
            timemachine::tm_snapshot,
            timemachine::tm_restore_plan,
            timemachine::tm_restore,
            timemachine::tm_settings,
            timemachine::tm_set_settings,
            timemachine::tm_recovery,
            timemachine::tm_resolve_recovery,
            timemachine::tm_file_diff,
            undo::undo_state,
            undo::undo_undo,
            undo::undo_redo,
            dryrun::dryrun_run,
            dryrun::dryrun_file_diff,
            dryrun::dryrun_accept,
            dryrun::dryrun_discard,
            radar::radar_get,
            radar::radar_refresh,
            parking::parking_list,
            parking::parking_switch,
            parking::parking_unpark,
            parking::parking_drop,
            parking::parking_settings,
            parking::parking_set_settings,
            rescue::secrets_scan_outgoing,
            rescue::secrets_scan_history,
            rescue::secrets_rescue_plan,
            rescue::secrets_rescue,
            rebase::rebase_todo,
            rebase::rebase_preview,
            rebase::rebase_progress,
            rebase::rebase_start,
            rebase::rebase_continue,
            rebase::rebase_skip,
            rebase::rebase_abort,
            rebase::rebase_pull,
            lease::lease_protected,
            lease::lease_set_protected,
            lease::lease_plan,
            lease::lease_push,
            stacks::stacks_list,
            stacks::stacks_track,
            stacks::stacks_untrack,
            stacks::stacks_create,
            stacks::stacks_restack_plan,
            stacks::stacks_restack,
            stacks::stacks_push,
            stacks::stacks_pull_requests,
            stacks::flow_config,
            stacks::flow_init,
            stacks::flow_start,
            stacks::flow_finish,
            submodules::submodules_list,
            submodules::submodules_update,
            submodules::submodules_add,
            submodules::submodules_remove,
            submodules::submodules_commit,
            submodules::sparse_get,
            submodules::sparse_set,
            submodules::worktrees_add,
            submodules::worktrees_remove,
            lfs::lfs_status,
            lfs::lfs_pull,
            lfs::lfs_track,
            lfs::lfs_untrack,
            lfs::lfs_progress,
            hooks::hooks_environment,
            hooks::hooks_list,
            hooks::hooks_runs,
            hooks::hooks_cancel,
            hooks::hooks_skip_next,
            hooks::tools_list,
            hooks::tools_diff,
            hooks::tools_merge,
            hooks::tools_open,
            plugins::plugins_list,
            plugins::plugins_set_enabled,
            plugins::plugins_install,
            plugins::plugins_remove,
            plugins::structure_differs,
            plugins::structure_diff,
            hosts::hosts_list,
            hosts::hosts_save,
            hosts::hosts_remove,
            hosts::hosts_detect,
            features::features_enabled,
            terminal::terminal_settings,
            terminal::terminal_set_settings,
            terminal::terminal_spawn,
            terminal::terminal_list,
            terminal::terminal_write,
            terminal::terminal_resize,
            terminal::terminal_close,
            groups::tabs_groups_list,
            groups::tabs_groups_create,
            groups::tabs_groups_rename,
            groups::tabs_groups_assign,
            groups::tabs_groups_collapse,
            groups::tabs_groups_remove,
            groups::tabs_groups_open,
            groups::tabs_groups_close,
            open::open_parse_link,
            open::open_take_pending,
            lockfile::lockfile_conflicted,
            lockfile::lockfile_plan,
            lockfile::lockfile_regenerate,
            back::git_previous_branch,
            back::git_switch_back,
            // Wave 8 (interface commit).
            overview::branches_list,
            overview::sync_overview,
            stats::stats_activity,
            stats::stats_authors,
            stats::stats_churn,
            stats::stats_tab_activity,
            stats::stats_cancel,
            gitcmd::gitcmd_parse,
            gitcmd::gitcmd_plan,
            gitcmd::gitcmd_run,
            gitcmd::gitcmd_command_for,
            maintenance::maintenance_branches,
            maintenance::maintenance_large_files,
            maintenance::maintenance_health,
            maintenance::maintenance_cleanup_plan,
            maintenance::maintenance_cleanup,
            practice::practice_lessons,
            practice::practice_start,
            practice::practice_progress,
            practice::practice_reset,
            practice::practice_remove,
            team::team_rules,
            team::team_check_commit,
            team::team_trust_hooks,
            team::team_init,
            ai::ai_settings,
            ai::ai_set_settings,
            ai::ai_has_key,
            ai::ai_delete_key,
            ai::ai_has_profile_key,
            ai::ai_set_profile_key,
            ai::ai_delete_profile_key,
            ai::ai_policy,
            ai::ai_set_device_opt_out,
            ai::ai_preview,
            ai::ai_confirm_preview,
            ai::ai_run,
            ai::ai_cancel,
        ])
}

/// The UI asks for the tabs in the first task after its first animation frame
/// (`afterFirstFrame` in apps/ui): the shell is painted and accepts input. That is `cold_start`.
#[tauri::command]
fn tabs_list(tabs: State<'_, Tabs>) -> RepoSet {
    perf::mark_once("first-frame");
    tabs.list()
}

/// The folder picker runs here, not in the webview (the capability allows no dialog API).
#[tauri::command]
async fn tabs_pick(app: tauri::AppHandle, tabs: State<'_, Tabs>) -> Result<RepoSet, AppError> {
    let picked = app
        .dialog()
        .file()
        .set_title("Open repository")
        .blocking_pick_folder();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(tabs.list());
    };
    tabs.open(&path)
}

#[tauri::command]
fn tabs_open(path: PathBuf, tabs: State<'_, Tabs>) -> Result<RepoSet, AppError> {
    tabs.open(&path)
}

#[tauri::command]
fn tabs_activate(id: String, tabs: State<'_, Tabs>) -> Result<RepoSet, AppError> {
    tabs.activate(&id)
}

#[tauri::command]
fn tabs_close(id: String, tabs: State<'_, Tabs>) -> Result<RepoSet, AppError> {
    tabs.close(&id)
}

#[tauri::command]
fn tabs_reorder(id: String, to: usize, tabs: State<'_, Tabs>) -> Result<RepoSet, AppError> {
    tabs.reorder(&id, to)
}
