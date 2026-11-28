// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 6 follow-up C1 (docs/wellen/welle-6.md, W6-7): the summary of a failed operation is
//! masked before it is written to the operation log, with the scanner and the stored secrets.

mod tm_support;

use std::path::Path;
use std::sync::Arc;

use rpt_app::mask::{self, SecretSource};
use rpt_app::oplog::OperationLog;
use rpt_app::{AppError, timemachine, undo};
use tm_support::fixture;

struct Stored;
impl SecretSource for Stored {
    fn secrets(&self, _worktree: &Path) -> Vec<String> {
        vec!["stored-secret-9917".to_owned()]
    }
}

#[test]
fn a_failed_operation_never_logs_a_secret() {
    let t = fixture();
    let dir = &t.dir;
    let log: Arc<dyn OperationLog> = timemachine::operation_log();
    undo::install_operation_log(log);
    assert!(mask::install_secret_source(Arc::new(Stored)));
    assert!(!mask::install_secret_source(Arc::new(Stored)));

    // The scanner finds a token in a path argument; the stored secret is known by value.
    let found = format!("ghp_{}", "a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8");
    let err = undo::record(
        dir,
        "w6-note",
        "Stage a file",
        None,
        |_| -> Result<(), AppError> {
            Err(AppError::invalid(format!(
                "no such file in https://u:stored-secret-9917@h/r and stored-secret-9917, {found}/x"
            )))
        },
        |_| "done".into(),
    )
    .unwrap_err();
    // The error the caller sees is the operation's own.
    assert!(err.to_string().contains("no such file"), "{err}");

    let ops = timemachine::operation_log().list(dir, None, 5).unwrap();
    let failed = ops
        .iter()
        .find(|o| o.summary.starts_with("failed"))
        .unwrap();
    assert!(
        failed.summary.contains("no such file"),
        "{}",
        failed.summary
    );
    assert!(failed.summary.contains("***"), "{}", failed.summary);
    assert!(!failed.summary.contains("a1B2c3D4e5"), "{}", failed.summary);
    assert!(
        !failed.summary.contains("stored-secret-9917"),
        "{}",
        failed.summary
    );

    // A success is written as it is.
    let (_, ok) = undo::record(
        dir,
        "w6-note",
        "Plain",
        None,
        |_| Ok(()),
        |_| "Added a note".into(),
    )
    .unwrap();
    assert_eq!(ok.unwrap().summary, "Added a note");
}
