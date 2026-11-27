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
    w4_3_every_log_command_is_one_operation_with_snapshot_and_undo: "W4", "over WRITE_COMMANDS of wave 4, also from the CLI";
}
