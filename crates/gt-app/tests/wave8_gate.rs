// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Acceptance tests of wave 8 that live in `gt-app` (docs/wellen/welle-8.md), written before the
//! code (work rule 3). Each is ignored and named after its gate point; the strand that builds the
//! feature moves the body into the test binary the gate document names
//! (`branches_overview.rs`, `sync_overview.rs`, `stats.rs`) and deletes the line here in the same
//! commit. The browser points (W8-1 to W8-3, W8-5, W8-8 to W8-11) live in `apps/dev/e2e`
//! (`w8-gate.spec.ts`, then each strand's own spec). W8-12 stays here: no wave 8 command writes.

macro_rules! gate {
    ($($name:ident: $strand:literal, $what:literal;)*) => {$(
        #[test]
        #[ignore = concat!("wave 8, strand ", $strand)]
        fn $name() {
            todo!($what);
        }
    )*};
}

gate! {
    w8_4_branch_list_equals_git: "B", "rows, ahead/behind, order and remote branches equal git for-each-ref and rev-list --left-right --count; 5 000 refs under budget branch_switcher";
    w8_4_branch_list_never_writes: "B", ".git is byte-identical after branches_list (no reflog, no gittailor ref)";
    w8_6_sync_overview_equals_git: "D", "ahead, behind, base and both lists equal git rev-list --left-right --count, merge-base and git log a..b; touched_both equals the intersection of git diff --name-only";
    w8_6_sync_overview_is_capped: "D", "1 000 commits per side list 200, ahead keeps the total";
    w8_6_sync_overview_never_writes: "D", ".git is byte-identical after sync_overview";
    w8_9_stats_equal_git: "E", "per-day, per-author and per-file numbers equal git log --format=%at, git shortlog -sne and git log --numstat, with and without a path and a range";
    w8_9_stats_cancel: "E", "a cancelled run answers 'cancelled' and leaves nothing behind";
    w8_9_stats_never_write: "E", ".git is byte-identical after the three stats commands";
}

/// W8-12 (all strands): the safety net stays as it was. Wave 8 adds no command that changes a
/// repository, so `WRITE_COMMANDS` gains no row for it; `tests/undo_all.rs` and the wave gates of
/// the waves before keep running unchanged. This test fails when a wave 8 command that is not
/// read-only appears without a class.
#[test]
fn w8_12_no_wave_8_command_writes_without_a_class() {
    let desktop = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apps/desktop/src/backend.ts"
    ))
    .unwrap();
    let start = desktop
        .find("export const WAVE8_COMMANDS = [")
        .expect("WAVE8_COMMANDS");
    let list = &desktop[start..start + desktop[start..].find("] as const").unwrap()];
    for name in list.split('"').skip(1).step_by(2) {
        let read_only = desktop
            .split("export const READ_ONLY")
            .nth(1)
            .is_some_and(|rest| rest.contains(&format!("\"{name}\"")));
        let class = gt_app::undo::WRITE_COMMANDS.iter().any(|(c, _)| *c == name);
        assert!(
            read_only || class,
            "{name} is neither READ_ONLY nor in WRITE_COMMANDS"
        );
    }
}
