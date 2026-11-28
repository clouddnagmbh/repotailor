// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! F-2 (docs/wellen/welle-4.md): `--json` of each subcommand in `rpt_cli::PARITY` equals the serde
//! JSON of the `rpt-app` function the desktop command of the same row calls, byte for byte.
//!
//! To add the row of a strand that lands: put its direct call into [`direct`]. Until then the
//! row only has to answer `unsupported` with exit code 2 (the test says which rows are still
//! stubs).

mod common;

use rpt_app::AppError;
use rpt_app::git::read;
use serde::Serialize;

fn json<T: Serialize>(r: Result<T, AppError>) -> Result<String, AppError> {
    r.map(|v| serde_json::to_string(&v).unwrap())
}

/// The `rpt-app` call behind a `PARITY` row, with the CLI arguments that select it.
fn direct(row: &str, wt: &std::path::Path) -> (Vec<&'static str>, Result<String, AppError>) {
    use rpt_app::maintenance::{LargeFileQuery, Maintenance, MaintenanceService as _};
    use rpt_app::practice::{Practice, PracticeService as _};
    use rpt_app::team::{Team, TeamRulesService as _};
    match row {
        "status" => (vec!["status"], json(read::status(wt))),
        "log" => (vec!["log"], json(read::log(wt, 30))),
        "show" => (vec!["show", "HEAD"], json(read::commit_info(wt, "HEAD"))),
        "branches" => (vec!["branches"], json(read::branches(wt))),
        "timeline" => (
            vec!["timeline"],
            json({
                use rpt_app::timemachine::{TimeMachineService as _, TimelineQuery};
                rpt_cli::reads::time_machine().timeline(
                    wt,
                    &TimelineQuery {
                        before: None,
                        limit: 50,
                    },
                )
            }),
        ),
        "radar" => (
            vec!["radar"],
            json({
                use rpt_app::radar::{ConflictRadarService as _, Radar};
                Radar::new(Default::default()).radar(wt)
            }),
        ),
        "explain-command" => (
            vec!["explain-command", "git status"],
            json({
                use rpt_app::gitcmd::{GitCommandService as _, GitCommands};
                GitCommands.parse(Some(wt), "git status")
            }),
        ),
        "maintenance branches" => (
            vec!["maintenance", "branches"],
            json(Maintenance.branches(wt, None)),
        ),
        "maintenance large-files" => (
            vec!["maintenance", "large-files"],
            json(Maintenance.large_files(wt, &LargeFileQuery::default())),
        ),
        "maintenance health" => (vec!["maintenance", "health"], json(Maintenance.health(wt))),
        "practice list" => (vec!["practice", "list"], json(Practice.lessons())),
        "practice progress" => (vec!["practice", "progress"], json(Practice.progress(wt))),
        "rules show" => (vec!["rules", "show"], json(Team.rules(wt))),
        "rules check" => (
            vec!["rules", "check", "--message", "feat: x"],
            json(Team.check_commit(wt, "feat: x", None)),
        ),
        other => panic!("PARITY row `{other}` has no direct call in tests/parity.rs"),
    }
}

#[test]
fn every_parity_command_is_a_registered_desktop_command() {
    let build = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apps/desktop/src-tauri/build.rs"
    ))
    .unwrap();
    for (cli, tauri) in rpt_cli::PARITY {
        assert!(
            build.contains(&format!("\"{tauri}\"")),
            "{cli} → {tauri} is not a desktop command"
        );
    }
}

#[test]
fn json_is_byte_equal_with_the_rpt_app_function() {
    let (_dir, wt) = common::repo();
    let mut stubs = Vec::new();
    for (row, tauri) in rpt_cli::PARITY {
        let (mut args, want) = direct(row, &wt);
        args.push("--json");
        let got = common::cli(&wt, &args, "");
        match want {
            Ok(json) => {
                assert_eq!(got.code, 0, "{row} → {tauri}: {}", got.err);
                assert_eq!(got.out, format!("{json}\n"), "{row} → {tauri}");
            }
            Err(AppError::Unsupported { message }) => {
                // The strand has not landed: same words, exit code 2, nothing on stdout.
                assert_eq!(got.code, 2, "{row}: {}", got.err);
                assert!(got.out.is_empty(), "{row}: {}", got.out);
                assert!(got.err.contains(&message), "{row}: {}", got.err);
                stubs.push(*row);
            }
            Err(e) => {
                assert_eq!(got.code, 1, "{row}: {e}");
                assert!(got.err.contains(&e.to_string()), "{row}: {}", got.err);
            }
        }
    }
    eprintln!("rows still waiting for their strand: {stubs:?}");
}
