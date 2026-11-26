// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Generates one `allow-<command>` permission per app command, so the capability in
//! `capabilities/default.json` lists exactly what the webview may call. Keep this list in sync
//! with `generate_handler!` in `src/lib.rs` and `COMMANDS` in `../src/backend.ts`
//! (`npm test -w apps/desktop` checks all four).

const COMMANDS: &[&str] = &[
    // Wave 0, strand G2: repository tabs.
    "tabs_list",
    "tabs_pick",
    "tabs_open",
    "tabs_activate",
    "tabs_close",
    "tabs_reorder",
    // Wave 0, gate point G-11: the read operations of the Git core, on the active tab.
    "git_status",
    "git_diff",
    "git_log",
    "git_branches",
    "git_rev_parse",
    "git_show",
    "git_file_log",
    "git_graph",
    "git_refs",
    "git_changes",
    "git_file_diff",
    "git_remotes",
    "git_stashes",
    "git_last_action",
    "git_working_copy",
    "git_file_tree",
    "git_blob",
    "git_blame",
    "git_search_history",
    "git_reflog",
    "git_commit_info",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("tauri-build");
    // For a distribution that builds its own binary from this crate: its build script gets the
    // command list and the capabilities folder as `DEP_GT_DESKTOP_*` (see `links`).
    println!("cargo::metadata=commands={}", COMMANDS.join(","));
    // Read at run time, not with `env!`: a build-script binary reused from another checkout
    // (shared target dir) would otherwise hand out that checkout's path.
    let capabilities =
        std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"))
            .join("capabilities");
    println!("cargo::metadata=capabilities={}", capabilities.display());
}
