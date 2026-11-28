// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! A-2: the same behaviour as real `git` over SSH (OpenSSH's `ssh`) against the same server:
//! the same refs after clone and fetch, the same objects after a push, the same refusal of a push
//! that is not a fast-forward. Real `git` and `ssh` are only the comparison; skipped where either
//! is missing.

mod common;

use std::path::{Path, PathBuf};

use common::*;
use rpt_app::ssh::HostKeyDecision;
use tk_git::{ActionOptions, NoCredentials};
use tk_git_types::actions::GitAction;

struct Setup {
    server: Server,
    user: User,
    author: Tmp,
    /// `GIT_SSH_COMMAND` for real git: this user's key and known_hosts only.
    ssh_command: String,
}

fn setup() -> Option<Setup> {
    if !have_git() || !have_ssh() {
        eprintln!("skipped: git or ssh is not installed");
        return None;
    }
    let server = Server::start();
    let author = tmp("cmp-author");
    work(author.path(), &[("a.txt", "one\n"), ("b.txt", "two\n")]);
    git(author.path(), &["tag", "-a", "v1", "-m", "first release"]);
    git(author.path(), &["switch", "-q", "-c", "dev"]);
    std::fs::write(author.path().join("d.txt"), "dev\n").unwrap();
    git(author.path(), &["add", "d.txt"]);
    git(author.path(), &["commit", "-qm", "dev work"]);
    git(author.path(), &["switch", "-q", "main"]);
    let user = user(Answer::new(HostKeyDecision::Reject));
    let key = ed25519("tester");
    let key_path = write_key(user.ssh_dir(), "id_ed25519", &key, None);
    server.authorize(key.public_key());
    let known = user.ssh_dir().join("known_hosts");
    std::fs::write(&known, server.known_hosts_line()).unwrap();
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let ssh_command = format!(
        "ssh -F {null} -i '{}' -o IdentitiesOnly=yes -o UserKnownHostsFile='{}' \
         -o StrictHostKeyChecking=yes -o BatchMode=yes",
        key_path.display(),
        known.display()
    );
    Some(Setup {
        server,
        user,
        author,
        ssh_command,
    })
}

impl Setup {
    /// A bare repository `name` on the server with everything of the author.
    fn origin(&self, name: &str) -> PathBuf {
        let path = self.server.bare(name);
        git(
            self.author.path(),
            &[
                "push",
                "-q",
                "--tags",
                path.to_str().unwrap(),
                "main",
                "dev",
            ],
        );
        path
    }

    fn real_git(&self, dir: &Path, args: &[&str]) -> std::process::Output {
        git_raw(dir, args, &[("GIT_SSH_COMMAND", &self.ssh_command)])
    }

    fn author_commit(&self, branch: &str, file: &str, text: &str) {
        git(self.author.path(), &["switch", "-q", branch]);
        std::fs::write(self.author.path().join(file), text).unwrap();
        git(self.author.path(), &["add", file]);
        git(
            self.author.path(),
            &["commit", "-qm", &format!("{branch}: {file}")],
        );
    }
}

/// The refs a clone has, without `refs/remotes/origin/HEAD` (real git keeps the remote's HEAD as
/// a symbolic ref; RepoTailor does not write it).
fn clone_refs(dir: &Path) -> String {
    refs(dir)
        .lines()
        .filter(|l| !l.starts_with("refs/remotes/origin/HEAD "))
        .map(|l| format!("{l}\n"))
        .collect()
}

fn fetch(dir: &Path, setup: &Setup) {
    let repo = common::repo(dir, &setup.user.client());
    repo.apply(
        &GitAction::Fetch {
            remote: Some("origin".into()),
        },
        &ActionOptions {
            unsaved: false,
            credentials: &NoCredentials,
            identity: None,
        },
    )
    .unwrap();
}

#[test]
fn the_same_refs_after_clone_and_fetch() {
    let Some(s) = setup() else { return };
    s.origin("origin.git");
    let url = s.server.url("origin.git");
    let theirs = tmp("cmp-theirs");
    let out = s.real_git(theirs.path(), &["clone", "-q", &url, "repo"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let theirs = theirs.path().join("repo");
    let ours_parent = tmp("cmp-ours");
    let ours = clone(&url, ours_parent.path(), &s.user.client()).unwrap();
    assert_eq!(clone_refs(&ours), clone_refs(&theirs));
    assert!(clone_refs(&ours).contains("refs/tags/v1 "));
    assert_eq!(
        git(&ours, &["rev-parse", "HEAD"]),
        git(&theirs, &["rev-parse", "HEAD"])
    );

    // New commits on two branches, a new branch and a new tag: fetch both ways.
    s.author_commit("main", "a.txt", "one, again\n");
    s.author_commit("dev", "d.txt", "more dev\n");
    git(s.author.path(), &["switch", "-q", "-c", "feature"]);
    s.author_commit("feature", "f.txt", "feature\n");
    git(
        s.author.path(),
        &["tag", "-a", "v2", "-m", "second", "main"],
    );
    let origin = s.server.root.path().join("origin.git");
    git(
        s.author.path(),
        &[
            "push",
            "-q",
            "--tags",
            origin.to_str().unwrap(),
            "main",
            "dev",
            "feature",
        ],
    );
    let out = s.real_git(&theirs, &["fetch", "-q", "origin"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    fetch(&ours, &s);
    assert_eq!(clone_refs(&ours), clone_refs(&theirs));
    assert!(clone_refs(&ours).contains("refs/remotes/origin/feature "));
    assert_eq!(objects(&ours), objects(&theirs));
}

#[test]
fn the_same_objects_after_a_push() {
    let Some(s) = setup() else { return };
    let for_git = s.origin("for-git.git");
    let for_us = s.origin("for-us.git");
    assert_eq!(refs(&for_git), refs(&for_us));
    // One work tree with the same new commits for both pushes.
    let work_parent = tmp("cmp-work");
    let work = clone(
        &s.server.url("for-us.git"),
        work_parent.path(),
        &s.user.client(),
    )
    .unwrap();
    git(&work, &["config", "user.name", "Tess"]);
    git(&work, &["config", "user.email", "tess@example.com"]);
    for (file, text) in [("n1.txt", "new\n"), ("sub/n2.txt", "deeper\n")] {
        let path = work.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        git(&work, &["add", file]);
        git_raw(&work, &["commit", "-qm", file], &[]);
    }
    // Real git to one, RepoTailor to the other.
    let out = s.real_git(&work, &["push", "-q", &s.server.url("for-git.git"), "main"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    repo(&work, &s.user.client()).push(&NoCredentials).unwrap();
    assert_eq!(refs(&for_git), refs(&for_us));
    assert_eq!(objects(&for_git), objects(&for_us));
    assert_eq!(git(&for_us, &["fsck", "--no-progress", "--strict"]), "");
}

#[test]
fn the_same_refusal_of_a_push_that_is_not_a_fast_forward() {
    let Some(s) = setup() else { return };
    let for_git = s.origin("nf-git.git");
    let for_us = s.origin("nf-us.git");
    let work_parent = tmp("cmp-nf");
    let work = clone(
        &s.server.url("nf-us.git"),
        work_parent.path(),
        &s.user.client(),
    )
    .unwrap();
    git(&work, &["config", "user.name", "Tess"]);
    git(&work, &["config", "user.email", "tess@example.com"]);
    // The remotes move on; the work tree commits something else.
    s.author_commit("main", "a.txt", "someone else\n");
    for origin in [&for_git, &for_us] {
        git(
            s.author.path(),
            &["push", "-q", origin.to_str().unwrap(), "main"],
        );
    }
    std::fs::write(work.join("mine.txt"), "mine\n").unwrap();
    git(&work, &["add", "mine.txt"]);
    git(&work, &["commit", "-qm", "mine"]);
    let before_git = refs(&for_git);
    let before_us = refs(&for_us);

    let out = s.real_git(&work, &["push", &s.server.url("nf-git.git"), "main"]);
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("rejected"), "{said}");
    let err = repo(&work, &s.user.client())
        .push(&NoCredentials)
        .unwrap_err();
    assert!(err.to_string().contains("pull first"), "{err}");
    assert_eq!(refs(&for_git), before_git);
    assert_eq!(refs(&for_us), before_us);
    assert_eq!(objects(&for_git), objects(&for_us));
}
