// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Acceptance tests of wave 1 that live in `gt-app` (docs/wellen/welle-1.md), written before the
//! code (work rule 3). Each is ignored and named after its gate point; the strand that builds the
//! feature removes `#[ignore]` and fills the body in the same commit. The tests of the other
//! crates (`gt-ssh`, `gt-sign`) and of the kit are listed in the gate document.

macro_rules! gate {
    ($($name:ident: $strand:literal, $what:literal;)*) => {$(
        #[test]
        #[ignore = concat!("wave 1, strand ", $strand)]
        fn $name() {
            todo!($what);
        }
    )*};
}

gate! {
    b1_index_matches_git_apply_cached: "B", "stage and unstage files, hunks and lines; the index equals real `git apply --cached`";
    b3_commit_without_staging_leaves_the_index_alone: "B", "`git diff --cached` is the same before and after a commit without staging";
    b4_discarded_lines_come_back: "B", "discardPatch writes a backup point; restoring returns the bytes";
    b5_binary_and_stale_patches_are_refused: "B", "refused in plain words, nothing changes";
    c1_summaries_match_git_status: "C", "branch, ahead/behind and changes per tab equal `git status`";
    c2_worktrees_match_git_worktree_list: "C", "equal to `git worktree list --porcelain`";
    c4_background_fetch_updates_behind: "C", "a fetch in the background changes `behind`, rests during an action, can be turned off";
    e1_profile_resolution_order: "E", "chosen, remote, folder, default; at least twelve cases";
    e2_commit_carries_the_profile_identity: "E", "author and committer from the profile; global and local Git configuration byte-equal";
    e4_profiles_file_is_safe: "E", "atomic, versioned, no secrets, damaged or newer file never overwritten, .bak kept";
    f3_secret_scan_stops_a_commit: "F", "CommitScanner on tk-scan finds a secret and the commit does not happen";
    f4_push_is_fast_forward_only: "F", "plan shows the commits; rejected push says to pull first; never force";
    f5_pull_fast_forward_merge_conflict: "F", "all three outcomes against a local remote; the commit ends the merge";
    f6_pull_request_against_a_local_stub: "F", "ReviewApi.create against a local HTTP stub, token from the keychain";
    f7_every_action_of_the_strand_has_an_undo: "F", "commit, amend, pull-merge, create-branch, switch undone through the journal";
}
