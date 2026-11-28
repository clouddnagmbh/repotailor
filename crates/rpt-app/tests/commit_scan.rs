// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, gate point F-3: the secret scan before every commit. RepoTailor's `CommitScanner`
//! (`tk-scan` with RepoTailor's markers) refuses a commit with a credential in one of its files,
//! names the place (path, line, kind) and never the secret; nothing moves, no journal entry.

mod sync_fixture;

use rpt_app::AppError;
use rpt_app::sync::{self, SCAN_ALLOW};
use sync_fixture::*;
use tk_git_types::index::GitStagedCommit;

const SECRET: &str = "hunter2-very-secret-value";

#[test]
fn f3_secret_scan_stops_a_commit() {
    let f = fixture();
    write(
        &f.work,
        "config/app.yml",
        &format!("name: app\npassword: {SECRET}\n"),
    );
    write(&f.work, "README.md", "# App\nchanged\n");
    let before = snapshot(&f.work);
    let e = writer()
        .commit(
            &f.work,
            "Add the config",
            &["config/app.yml".into(), "README.md".into()],
        )
        .unwrap_err();
    let AppError::Git { message } = &e else {
        panic!("{e:?}")
    };
    assert!(message.contains("config/app.yml:2"), "{message}");
    assert!(message.contains("password"), "{message}");
    assert!(
        !message.contains(SECRET),
        "the refusal must not carry the secret: {message}"
    );
    assert_eq!(snapshot(&f.work), before);
    assert!(sync::last_action(&f.work).unwrap().is_none());
    assert_eq!(git(&f.work, &["for-each-ref", "refs/repotailor"]), "");

    // The same through the index.
    git(&f.work, &["add", "config/app.yml"]);
    let e = writer()
        .commit_staged(
            &f.work,
            &GitStagedCommit {
                message: "m".into(),
            },
        )
        .unwrap_err();
    assert!(e.to_string().contains("config/app.yml:2"), "{e}");
    assert_eq!(
        git(&f.work, &["rev-parse", "HEAD"]),
        git(&f.remote, &["rev-parse", "main"])
    );
}

#[test]
fn the_scan_shows_the_place_without_the_secret_and_the_marker_lets_a_line_pass() {
    let f = fixture();
    write(
        &f.work,
        "a.env",
        &format!("user: ada\npassword: {SECRET}\n"),
    );
    let found = sync::scan(&f.work, &["a.env".into(), "/missing.txt".into()]).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].path.as_str(), found[0].line), ("a.env", 2));
    assert!(!found[0].snippet.contains(SECRET), "{}", found[0].snippet);
    assert!(!found[0].hint.is_empty());

    write(
        &f.work,
        "a.env",
        &format!("password: {SECRET} # {SCAN_ALLOW}\n"),
    );
    assert!(sync::scan(&f.work, &["a.env".into()]).unwrap().is_empty());
    let c = writer()
        .commit(&f.work, "Allowed on purpose", &["a.env".into()])
        .unwrap();
    assert_eq!(c.summary, "Allowed on purpose");
    assert!(sync::scan(&f.work, &["../outside".into()]).is_err());
}

#[test]
fn binary_files_pass_the_scan() {
    let f = fixture();
    let mut bytes = format!("password: {SECRET}\n").into_bytes();
    bytes.push(0);
    std::fs::write(f.work.join("blob.bin"), bytes).unwrap();
    writer()
        .commit(&f.work, "binary", &["blob.bin".into()])
        .unwrap();
}
