// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The desktop app installs an SSH connector that asks the profiles which key to offer, and the
//! profiles read the repository's remotes to pick a profile. Opening a repository must not loop
//! between the two (it overflowed the stack on every repository the app opened).

use std::path::Path;
use std::sync::Arc;

use rpt_app::profiles::{ProfileLookup, Profiles};

fn git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn opening_with_a_profile_driven_ssh_connector_does_not_recurse() {
    let dir = tempfile::tempdir().unwrap();
    let wt = dir.path().join("repo");
    std::fs::create_dir(&wt).unwrap();
    git(&wt, &["init", "-q", "-b", "main"]);
    git(
        &wt,
        &["remote", "add", "origin", "git@example.org:team/repo.git"],
    );

    let profiles: Arc<dyn ProfileLookup> = Arc::new(Profiles::load(&dir.path().join("cfg"), None));
    let lookup = profiles.clone();
    // What `rpt_desktop::ssh::setup` installs: the connector resolves the profile of the
    // repository it is made for.
    rpt_app::ssh::install_connector(move |worktree: &Path| {
        let _ = lookup.resolve(worktree);
        None
    });

    rpt_app::git::open(&wt).expect("the repository opens");
    let resolved = profiles.resolve(&wt).expect("the profile resolves");
    assert!(resolved.profile.is_none());
}
