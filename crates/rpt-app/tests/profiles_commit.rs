// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1 gate point E-2: a commit carries the identity of the chosen profile, byte-equal to
//! what real `git` writes with the same identity, and the Git configuration stays untouched.

use std::fs;
use std::path::Path;
use std::process::Command;

use rpt_app::git;
use rpt_app::git::types::plumbing::GitCommitWrite;
use rpt_app::profiles::{
    IdentitySource, Profile, ProfileLookup, ProfileReason, ProfileRule, Profiles, ProfilesService,
    ResolvedProfile, commit_identity, signature,
};
use tk_git_types::GitIdentity;

fn run(dir: &Path, home: &Path, envs: &[(&str, &str)], args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .envs(envs.iter().copied())
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn e2_commit_is_byte_equal_to_git_and_the_configuration_is_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let repo = dir.path().join("repo");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&repo).unwrap();
    // The global configuration names somebody else; the profile must win without touching it.
    fs::write(
        home.join(".gitconfig"),
        "[user]\n\tname = Global Gina\n\temail = gina@global.example\n",
    )
    .unwrap();
    run(&repo, &home, &[], &["init", "-q"]);
    fs::write(repo.join("a.txt"), "hello\n").unwrap();
    run(&repo, &home, &[], &["add", "a.txt"]);
    let tree = run(&repo, &home, &[], &["write-tree"]);

    let svc = Profiles::load(&dir.path().join("cfg"), Some(home.clone()));
    svc.save(&Profile {
        id: "work".into(),
        name: "Work".into(),
        identity: GitIdentity {
            name: "Ada Lovelace".into(),
            email: "ada@work.example".into(),
        },
        ssh_key: None,
        signing: None,
        rules: vec![ProfileRule::Folder {
            path: repo.to_str().unwrap().into(),
        }],
        extensions: Default::default(),
    })
    .unwrap();

    let before_global = fs::read(home.join(".gitconfig")).unwrap();
    let before_local = fs::read(repo.join(".git/config")).unwrap();

    let resolved = svc.resolve(&repo).unwrap();
    assert_eq!(resolved.reason, ProfileReason::Folder);
    let who = commit_identity(
        &resolved,
        Some(GitIdentity {
            name: "Global Gina".into(),
            email: "gina@global.example".into(),
        }),
    );
    assert_eq!(who.source, IdentitySource::Profile);
    let sig = signature(&who.identity.unwrap(), 1_700_000_000, 60);

    let ours = git::open(&repo)
        .unwrap()
        .write_commit(
            &GitCommitWrite {
                tree: tree.clone(),
                parents: vec![],
                message: "first\n".into(),
                author: Some(sig.clone()),
                committer: Some(sig),
            },
            None,
        )
        .unwrap();

    let date = "1700000000 +0100";
    let theirs = run(
        &repo,
        &home,
        &[
            ("GIT_AUTHOR_NAME", "Ada Lovelace"),
            ("GIT_AUTHOR_EMAIL", "ada@work.example"),
            ("GIT_AUTHOR_DATE", date),
            ("GIT_COMMITTER_NAME", "Ada Lovelace"),
            ("GIT_COMMITTER_EMAIL", "ada@work.example"),
            ("GIT_COMMITTER_DATE", date),
        ],
        &["commit-tree", &tree, "-m", "first"],
    );
    assert_eq!(ours, theirs, "the commit object is the same bytes");
    let body = run(&repo, &home, &[], &["cat-file", "-p", &ours]);
    assert!(body.contains("author Ada Lovelace <ada@work.example> 1700000000 +0100"));
    assert!(body.contains("committer Ada Lovelace <ada@work.example> 1700000000 +0100"));

    assert_eq!(fs::read(home.join(".gitconfig")).unwrap(), before_global);
    assert_eq!(fs::read(repo.join(".git/config")).unwrap(), before_local);
}

#[test]
fn e2_without_a_profile_the_git_configuration_speaks_and_nothing_is_guessed() {
    let none = ResolvedProfile {
        profile: None,
        reason: ProfileReason::None,
    };
    let cfg = GitIdentity {
        name: "G".into(),
        email: "g@x".into(),
    };
    let who = commit_identity(&none, Some(cfg.clone()));
    assert_eq!(
        (who.source, who.identity),
        (IdentitySource::GitConfig, Some(cfg))
    );
    let who = commit_identity(&none, None);
    assert_eq!((who.source, who.identity), (IdentitySource::Missing, None));
}
