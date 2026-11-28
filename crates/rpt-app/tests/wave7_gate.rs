// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Acceptance tests of wave 7 that live in `rpt-app` (docs/wellen/welle-7.md), written before the
//! code (work rule 3). Each is ignored and named after its gate point; the strand that builds the
//! feature moves the body into the test binary the gate document names (`groups`, `lockfile`,
//! `open`; `rpt-terminal`'s own `tests/` for A-1, the Kit for C-1, the packaging for D-2) and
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
    w7_every_log_command_is_one_operation_with_snapshot_and_undo: "W7", "lockfile_regenerate over WRITE_COMMANDS; groups are Inverse";
}
