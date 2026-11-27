// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Acceptance tests of wave 2 that live in `gt-app` (docs/wellen/welle-2.md), written before the
//! code (work rule 3). Each is ignored and named after its gate point; the strand that builds the
//! feature moves the body into the test binary the gate document names (`timemachine`, `crash`,
//! `undo_all`, `dryrun`, `radar`, `parking`, `rescue`) and deletes the line here in the same
//! commit. The kit's points (B-2 and the kit parts of A, C, D) are tested in the kit.

macro_rules! gate {
    ($($name:ident: $strand:literal, $what:literal;)*) => {$(
        #[test]
        #[ignore = concat!("wave 2, strand ", $strand)]
        fn $name() {
            todo!($what);
        }
    )*};
}

gate! {
    a1_every_operation_is_one_commit_on_the_oplog: "A", "oplog chain, operation.json, refs as git for-each-ref";
    a2_snapshot_keeps_every_changed_and_untracked_file_byte_for_byte: "A", "files/, index/, skipped, no snapshot without change";
    a3_snapshot_changes_nothing_but_refs_gittailor: "A", ".git/index, working files, git status unchanged";
    a4_restore_any_point_gives_that_state: "A", "refs, HEAD, index, files equal the point; restore is undoable";
    a5_a_killed_process_leaves_a_recoverable_state: "A", "crash points and SIGKILL during a large switch; recovery back/keep; git fsck clean";
    a6_retention_removes_old_points_and_keeps_the_rest_restorable: "A", "keep_days, git gc --prune=now, every kept point restorable";
    a7_settings_live_in_git_gittailor_config: "A", "git config -f .git/gittailor/config; off stops the timer only";
    a9_linked_worktrees_have_their_own_snapshots: "A", "main and wt-<name> never mix";
    b1_every_wave1_action_plus_undo_is_the_identity: "B", "property test against real git, at least 64 cases per action";
    b3_undo_of_a_stale_operation_is_refused_and_changes_nothing: "B", "ref moved by git, file edited, HEAD switched";
    b4_redo_restores_the_state_after_the_operation: "B", "undo of the undo";
    b5_every_write_command_logs_exactly_one_operation: "B", "WRITE_COMMANDS classes Journal and Log";
    c1_a_dry_run_leaves_git_and_the_working_tree_byte_for_byte: "C", "merge, pull, cherry-pick, revert, reset, amend, rewrite, delete-branch, commit";
    c2_accepting_reproduces_the_preview_exactly: "C", "same commit ids, refs, files; refused when stale";
    c3_dry_run_trees_equal_real_git: "C", "git merge, cherry-pick, revert without conflicts";
    c4_dry_runs_live_in_memory_only: "C", "at most 8 per repository, 10 minutes, dropped on tab switch";
    d1_forecast_conflicts_equal_git_merge_tree: "D", "git merge-tree --write-tree --name-only";
    d2_targets_upstream_default_branch_and_pull_requests_without_network: "D", "missing targets are no error";
    d3_a_forecast_changes_nothing: "D", ".git and working tree byte for byte";
    d4_the_radar_runs_in_the_background_and_rests_during_actions: "D", "debounced, Activity, uncommitted overlap";
    e1_switching_parks_and_brings_back_byte_for_byte: "E", "refs/gittailor/parked, git stash show -p";
    e2_a_conflicting_return_keeps_the_parked_changes: "E", "three-way like git stash apply";
    e3_the_parked_switch_is_one_undoable_operation: "E", "undo invariant 2";
    e4_parking_off_behaves_like_wave1: "E", "blocked by local changes";
    e5_parked_changes_are_listed_brought_back_and_dropped_safely: "E", "orphaned branches, drop after a snapshot";
    f1_a_secret_in_an_outgoing_commit_stops_the_push: "F", "older commits too, markers, masked value";
    f2_the_rescue_removes_the_secret_from_the_local_history_with_undo: "F", "git log -p clean, untouched ids kept, backups";
    f3_the_rescue_refuses_published_commits_with_advice: "F", "revoke the secret; force-with-lease is wave 3";
    f4_the_secret_reaches_no_log_and_no_message: "F", ".git/gittailor, operation.json, pending.json, journal";
    w2_3_own_data_stays_under_refs_gittailor_and_git_gittailor: "B", "git fsck clean, a clone carries none of it";
}
