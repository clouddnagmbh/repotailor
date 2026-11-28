// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Acceptance tests of wave 1 that live in `rpt-app` (docs/wellen/welle-1.md), written before the
//! code (work rule 3). Each is ignored and named after its gate point; the strand that builds the
//! feature removes `#[ignore]` and fills the body in the same commit. The tests of the other
//! crates (`rpt-ssh`, `rpt-sign`) and of the kit are listed in the gate document.

macro_rules! gate {
    ($($name:ident: $strand:literal, $what:literal;)*) => {$(
        #[test]
        #[ignore = concat!("wave 1, strand ", $strand)]
        fn $name() {
            todo!($what);
        }
    )*};
}

// Strand F's points run as their own test binaries (the names the gate document gives):
// `commit_scan` (F-3), `sync` (F-4, F-5), `pull_request` (F-6), `undo_sync` (F-7).

gate! {}
