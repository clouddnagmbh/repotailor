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
    w3_4_every_log_command_is_one_operation_with_snapshot_and_undo: "W3", "over WRITE_COMMANDS; rewriting ones have a dry run";
    w3_5_only_git_formats_and_refs_gittailor: "W3", "git fsck clean; a clone carries nothing of GitTailor's own";
}
