// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! F-2 (docs/wellen/welle-4.md): `--json` of each subcommand in `gt_cli::PARITY` equals the serde
//! JSON of the desktop command it names. Until strand F lands this checks the table itself:
//! every desktop command it names is registered in the desktop shell.

#[test]
fn every_parity_command_is_a_registered_desktop_command() {
    let build = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apps/desktop/src-tauri/build.rs"
    ))
    .unwrap();
    for (cli, tauri) in gt_cli::PARITY {
        assert!(
            build.contains(&format!("\"{tauri}\"")),
            "{cli} → {tauri} is not a desktop command"
        );
    }
}
