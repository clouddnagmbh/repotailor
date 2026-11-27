// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Acceptance tests of wave 4 that live in `gt-app` (docs/wellen/welle-4.md), written before the
//! code (work rule 3). Each is ignored and named after its gate point; the strand that builds the
//! feature moves the body into the test binary the gate document names (`gitcmd`,
//! `gitcmd_compare`, `maintenance`, `practice`, `team`, `ai`) and deletes the line here in the
//! same commit. The points of `gt-cli` (F), of the plugin `sap` (G), of the kit (A-6) and of the
//! release (H) are tested there. W4-3 stays here.

macro_rules! gate {
    ($($name:ident: $strand:literal, $what:literal;)*) => {$(
        #[test]
        #[ignore = concat!("wave 4, strand ", $strand)]
        fn $name() {
            todo!($what);
        }
    )*};
}

gate! {
    a1_pasted_text_splits_like_sh_and_never_runs: "A", "quotes, backslash, comments, &&, ;; pipes, redirections, $(…), -C, -c, aliases refused";
    a2_every_supported_form_has_a_step_and_explained_options: "A", "SUPPORTED table; an unknown option is named";
    a3_supported_forms_equal_real_git: "A", "same refs, index, files on two copies; exact: false says how";
    a4_every_run_is_one_operation_rewriting_ones_have_a_dry_run: "A", "reset --hard, rebase, amend, branch -D, push --force-with-lease; push --force refused";
    a5_command_for_round_trips_every_action: "A", "exhaustive match; parse(command_for(a)) == a; GitPlan.command filled";
    b1_branch_candidates_equal_git: "B", "git branch --merged, : gone], age; kept: protected, current, checked out";
    b2_cleanup_is_one_operation_with_undo: "B", "dry run lists unique commits; undo restores every tip";
    b3_large_files_equal_rev_list_objects: "B", "git rev-list --objects --all | git cat-file --batch-check";
    b4_every_health_check_has_a_triggering_fixture_and_reads_only: "B", "HEALTH_CHECKS; .git byte for byte";
    c1_lessons_build_without_git_and_network: "C", "git fsck clean; described start state";
    c2_tasks_count_as_done_by_repository_state: "C", "solved with git or with GitTailor";
    c3_progress_reset_and_remove: "C", ".git/gittailor/practice.json; reset with undo; remove to trash";
    d1_team_file_parser_problems_with_lines: "D", "schema 1, unknown keys warn, broken YAML, newer version ignored";
    d2_protected_branches_from_the_file_are_a_floor: "D", "added to .git/gittailor/config; none does not lift them";
    d3_commit_rules_warn_and_block_alike_in_app_and_cli: "D", "conventional commits, subject, issue, sign-off, signature";
    d4_templates_from_the_file_win: "D", "commit template over commit.template; PR template";
    d5_hooks_from_the_file_run_only_when_trusted: "D", "hash of the section; changed needs trust again; never on clone";
    d6_branch_names_follow_the_pattern: "D", "warn or block on create";
    e1_prompt_text_changes_need_a_new_version: "E", "checksum per version in the recordings";
    e2_recorded_cases_replay_byte_for_byte: "E", "five cases per prompt version; no unrecorded call";
    e3_no_secret_leaves_and_first_use_preview_is_required: "E", "planted secrets; tk-scan findings masked";
    e4_ai_never_changes_the_repository: "E", "message into the form; explanation is text";
    e5_providers_keys_and_opt_outs: "E", "all kit providers; keychain only; device, repository, .gittailor.yml";
    w4_3_every_log_command_is_one_operation_with_snapshot_and_undo: "W4", "over WRITE_COMMANDS of wave 4, also from the CLI";
}
