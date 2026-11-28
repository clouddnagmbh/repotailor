// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! D-3 with the shell's signing probe: `commits.signed` is met when the profile of the working
//! tree signs every commit, not only when `commit.gpgsign` says so. Own test binary: the probe
//! is process-wide.

use std::process::Command;
use std::sync::Arc;

use rpt_app::profiles::Profiles;
use rpt_app::team::{self, Team, TeamRulesService as _};

fn git(dir: &std::path::Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn the_probe_answers_from_the_resolved_profile() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let work = root.join("work").join("p");
    std::fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "-q", "-b", "feature/x"]);
    std::fs::write(
        work.join(".repotailor.yml"),
        "version: 1\ncommits:\n  level: block\n  signed: true\n",
    )
    .unwrap();
    let config = root.join("config");
    std::fs::create_dir_all(&config).unwrap();
    let profile = |sign: bool| {
        format!(
            r#"{{"version":1,"profiles":[{{"id":"w","name":"W","identity":{{"name":"A","email":"a@x.example"}},"rules":[{{"kind":"folder","path":{:?}}}],"signing":{{"format":"ssh","key":"SHA256:x","sign_commits":{sign}}}}}]}}"#,
            root.join("work").display().to_string()
        )
    };

    // Without a probe only `commit.gpgsign` counts.
    team::set_signing_probe(None);
    let v = Team.check_commit(&work, "x", None).unwrap();
    assert_eq!(v[0].rule, "commits.signed");

    std::fs::write(config.join("profiles.json"), profile(true)).unwrap();
    let profiles = Arc::new(Profiles::load(&config, None));
    team::set_signing_probe(Some(team::profile_probe(profiles)));
    assert!(Team.check_commit(&work, "x", None).unwrap().is_empty());

    // A profile that does not sign every commit does not meet the rule.
    std::fs::write(config.join("profiles.json"), profile(false)).unwrap();
    let profiles = Arc::new(Profiles::load(&config, None));
    team::set_signing_probe(Some(team::profile_probe(profiles)));
    let v = Team.check_commit(&work, "x", None).unwrap();
    assert_eq!(v[0].rule, "commits.signed");
    team::set_signing_probe(None);
}
