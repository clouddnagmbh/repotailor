// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Acceptance tests of wave 7 that live in `gt-app` (docs/wellen/welle-7.md), written before the
//! code (work rule 3). Each is ignored and named after its gate point; the strand that builds the
//! feature moves the body into the test binary the gate document names (`groups`, `lockfile`,
//! `open`; `gt-terminal`'s own `tests/` for A-1, the Kit for C-1, the packaging for D-2) and
//! deletes the line here in the same commit. The Playwright points (A-3, B-2 in the browser) live
//! in `apps/dev/e2e`. W7 stays here.

macro_rules! gate {
    ($($name:ident: $strand:literal, $what:literal;)*) => {$(
        #[test]
        #[ignore = concat!("wave 7, strand ", $strand)]
        fn $name() {
            todo!($what);
        }
    )*};
}

gate! {
    a1_pty_shell_starts_in_the_worktree_io_resize_exit_several_sessions: "A", "crates/gt-terminal/tests; GITTAILOR=1 in the environment, no network";
    a2_a_git_commit_in_the_terminal_shows_up_without_action: "A", "Changed event after .git moved; graph and changes reload";
    b1_repositories_json_v1_to_v2_v3_is_an_error_atomic: "B", "version 1 reads, written as 2; version 3 refused and never overwritten";
    b2_group_create_rename_assign_open_close_and_quick_switcher_filter: "B", "a repository in at most one group; open/close act on the members";
    d1_links_open_clone_single_instance_and_cli_open: "D", "gittailor://open and gittailor://clone (URL check, confirmation), queue before the window listens";
    e1_notebook_structure_diff_equals_the_expected_nodes: "E", "cells as nodes; outputs and execution counts summarized and hidden by default";
    e2_lockfile_conflicts_are_solved_by_regenerating_with_exact_undo: "E", "package-lock.json and Cargo.lock; failure changes nothing; undo byte for byte";
    w7_every_log_command_is_one_operation_with_snapshot_and_undo: "W7", "lockfile_regenerate over WRITE_COMMANDS; groups are Inverse";
}
