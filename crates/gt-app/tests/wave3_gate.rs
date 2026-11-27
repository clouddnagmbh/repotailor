// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Acceptance tests of wave 3 that live in `gt-app` (docs/wellen/welle-3.md), written before the
//! code (work rule 3). Each is ignored and named after its gate point; the strand that builds the
//! feature moves the body into the test binary the gate document names (`rebase`,
//! `rebase_compare`, `lease`, `stacks`, `flow`, `submodules`, `sparse`, `worktrees`, `lfs`,
//! `hooks`, `tools`, `plugins`, `hosts`) and deletes the line here in the same commit. The kit's
//! points (A-1, B-1, B-2, E-1, G-1, H-1) are tested in the kit, those of the plugins and of
//! `gt-hosts` in their crates. W3-4 and W3-5 stay here.

macro_rules! gate {
    ($($name:ident: $strand:literal, $what:literal;)*) => {$(
        #[test]
        #[ignore = concat!("wave 3, strand ", $strand)]
        fn $name() {
            todo!($what);
        }
    )*};
}

gate! {
    a2_rebase_equals_git_rebase_interactive_on_100_random_histories: "A", "GIT_SEQUENCE_EDITOR todo, same trees, messages, authors, stops";
    a3_unchanged_commits_keep_their_ids: "A", "no --force-rebase; backup ref holds the old tip";
    a4_stopped_rebases_interoperate_with_git_both_ways: "A", ".git/rebase-merge; git status, git rebase --continue/--abort";
    a5_every_rebase_command_is_one_operation_with_undo: "A", "start, continue, skip, abort; invariant 2 of wave 2";
    a6_rebase_preview_changes_nothing_and_is_exact: "A", ".git byte for byte; dryrun_accept gives the same ids";
    a7_pull_with_rebase_follows_pull_rebase_and_branch_rebase: "A", "git pull --rebase against a local remote";
    b3_force_push_keeps_a_backup_and_undo_resets_with_lease: "B", "refs/gittailor/backup/<unix>/remote-…; refused once someone pushed";
    b4_protected_branches_from_git_gittailor_config: "B", "default, own patterns, none; force push and rebase blocked";
    b5_no_code_path_pushes_without_a_lease: "B", "every non-fast-forward remote update carries an expected value";
    c1_stack_metadata_lives_in_git_gittailor_config: "C", "stack.<branch>.parent/base; rename and delete keep it consistent";
    c2_restack_equals_git_rebase_onto_and_is_one_operation: "C", "every branch above; undo restores all";
    c3_stack_push_stops_at_the_first_refusal: "C", "force-with-lease bottom up";
    c4_pr_chain_targets_the_parent: "C", "missing PRs against a local stub";
    c5_git_flow_equals_git_flow_avh: "C", "init keys, start/finish feature, release, hotfix";
    d1_submodule_list_equals_git_submodule_status: "D", "recursive, states, git status";
    d2_submodule_update_equals_git_submodule_update_init_recursive: "D", "HEAD, files, .git/modules; local changes block; undo";
    d3_submodule_add_and_remove_equal_git: "D", "git submodule add; git rm plus deinit";
    d4_submodule_opens_as_tab_and_the_parent_commits_the_pointer: "D", "status, graph, commit in the submodule";
    d5_sparse_checkout_equals_git_sparse_checkout_set_cone: "D", ".git/info/sparse-checkout, config, working tree; undo";
    d6_worktree_add_and_remove_equal_git_worktree: "D", ".git/worktrees/<name>; snapshot before remove";
    e2_pointer_files_follow_spec_v1: "E", "byte for byte; .git/lfs/objects/<aa>/<bb>/<oid>; sha-256 checked";
    e3_batch_api_download_and_upload_against_a_local_stub: "E", "https and ssh (git-lfs-authenticate), progress, no half objects";
    e4_checkout_commit_and_push_handle_lfs_files: "E", "smudge, clean, upload before push, offline keeps the pointer";
    e5_a_git_lfs_repository_checks_out_byte_for_byte: "E", "fixture made with git lfs; snapshots keep pointers";
    e6_track_and_untrack_equal_git_lfs_track: "E", ".gitattributes; operation with undo";
    f1_hooks_run_like_git_runs_them: "F", "same hooks, order, arguments, stdin, environment per action";
    f2_failing_pre_hooks_stop_before_anything_changes: "F", "pre-commit, commit-msg, pre-push, pre-rebase; commit-msg may edit";
    f3_hooks_path_and_skip_once: "F", "core.hooksPath (relative too); --no-verify set";
    f5_windows_shell_is_found_or_named: "F", "sh.exe of Git for Windows, then PATH; plain hint otherwise";
    f6_external_tools_from_git_config: "F", "difftool/mergetool cmd, $LOCAL $REMOTE $BASE $MERGED; merge result is an operation";
    g3_merger_plugins_reach_every_merge: "G", "merge, pull, cherry-pick, revert, rebase, radar, dry run through FileMerger";
    h3_host_list_in_config_hosts_json: "H", "version 1, atomic, damaged or newer never overwritten";
    w3_4_every_log_command_is_one_operation_with_snapshot_and_undo: "W3", "over WRITE_COMMANDS; rewriting ones have a dry run";
    w3_5_only_git_formats_and_refs_gittailor: "W3", "git fsck clean; a clone carries nothing of GitTailor's own";
}
