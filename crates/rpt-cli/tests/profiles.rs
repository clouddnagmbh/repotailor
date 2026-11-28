// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The CLI writes like the app (wave 4, strand F follow-up): `repotailor run "git commit …"`
//! uses the profile store of the app (`$RPT_CONFIG_DIR/profiles.json`) for the identity and the
//! signing source of the app (`rpt_sign`) for the signature, so a commit from the CLI carries the
//! identity of the resolved profile and verifies with real `git verify-commit`. The binary runs
//! as a child process with its own `HOME` and `RPT_CONFIG_DIR` (the test never changes its own
//! environment).

use std::path::PathBuf;
use std::process::{Command, Output};

struct World {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    config: PathBuf,
    repo: PathBuf,
}

impl World {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let home = root.join("home");
        let config = root.join("config");
        let repo = root.join("work").join("project");
        for d in [&home.join(".ssh"), &config, &repo] {
            std::fs::create_dir_all(d).unwrap();
        }
        let w = Self {
            _tmp: tmp,
            home,
            config,
            repo,
        };
        w.git(&["init", "-q", "-b", "main"]);
        w
    }

    fn envs(&self, c: &mut Command) {
        c.env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("RPT_CONFIG_DIR", &self.config)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.home.join(".gitconfig"))
            .env_remove("SSH_AUTH_SOCK")
            .env_remove("GIT_AUTHOR_NAME")
            .env_remove("GIT_COMMITTER_NAME");
    }

    fn git(&self, args: &[&str]) -> String {
        let mut c = Command::new("git");
        c.current_dir(&self.repo).args(args);
        self.envs(&mut c);
        let out = c.output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn cli(&self, args: &[&str]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_repotailor"));
        c.arg("--repo").arg(&self.repo).args(args);
        self.envs(&mut c);
        c.output().unwrap()
    }

    /// Commits `message` through `repotailor run`, with one staged file.
    fn commit(&self, file: &str, message: &str) -> Output {
        std::fs::write(self.repo.join(file), "x\n").unwrap();
        self.git(&["add", file]);
        self.cli(&["run", &format!("git commit -m {message}"), "--yes"])
    }

    fn profiles(&self, json: &str) {
        std::fs::write(self.config.join("profiles.json"), json).unwrap();
    }

    fn folder(&self) -> String {
        self.repo.parent().unwrap().display().to_string()
    }
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn profile_json(folder: &str, signing: &str) -> String {
    format!(
        r#"{{"version":1,"profiles":[{{"id":"work","name":"Work","identity":{{"name":"Ada Work","email":"ada@work.example"}},"rules":[{{"kind":"folder","path":{folder:?}}}]{signing}}}]}}"#
    )
}

#[test]
fn a_cli_commit_carries_the_identity_of_the_folder_profile() {
    let w = World::new();
    w.profiles(&profile_json(&w.folder(), ""));
    let o = w.commit("a.txt", "profiled");
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(
        w.git(&["log", "-1", "--format=%an <%ae> | %cn <%ce>"])
            .trim(),
        "Ada Work <ada@work.example> | Ada Work <ada@work.example>"
    );
    // No signature unless the profile asks for it.
    assert_eq!(w.git(&["log", "-1", "--format=%G?"]).trim(), "N");
}

/// An SSH key without passphrase in the world's `~/.ssh` and the signing part of a profile.
fn ssh_signing(w: &World) -> (PathBuf, String) {
    let key = w.home.join(".ssh").join("id_ed25519");
    let keygen = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "ada", "-f"])
        .arg(&key)
        .output()
        .unwrap();
    assert!(keygen.status.success());
    let fp = Command::new("ssh-keygen")
        .arg("-lf")
        .arg(&key)
        .output()
        .unwrap();
    let fp = String::from_utf8_lossy(&fp.stdout)
        .split_whitespace()
        .nth(1)
        .unwrap()
        .to_owned();
    let signing = format!(r#","signing":{{"format":"ssh","key":{fp:?},"sign_commits":true}}"#);
    (key, signing)
}

#[test]
fn a_cli_commit_is_signed_when_the_profile_signs_and_git_verifies_it() {
    let w = World::new();
    let (key, signing) = ssh_signing(&w);
    w.profiles(&profile_json(&w.folder(), &signing));

    let o = w.commit("a.txt", "signed");
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(
        w.git(&["log", "-1", "--format=%an <%ae>"]).trim(),
        "Ada Work <ada@work.example>"
    );
    let raw = w.git(&["cat-file", "commit", "HEAD"]);
    assert!(
        raw.contains("gpgsig -----BEGIN SSH SIGNATURE-----"),
        "{raw}"
    );

    let allowed = w.home.join(".ssh").join("allowed_signers");
    let public = std::fs::read_to_string(format!("{}.pub", key.display())).unwrap();
    std::fs::write(
        &allowed,
        format!("ada@work.example namespaces=\"git\" {}", public.trim()),
    )
    .unwrap();
    w.git(&[
        "-c",
        &format!("gpg.ssh.allowedSignersFile={}", allowed.display()),
        "verify-commit",
        "HEAD",
    ]);
    let shown = w.git(&[
        "-c",
        &format!("gpg.ssh.allowedSignersFile={}", allowed.display()),
        "log",
        "-1",
        "--format=%G?",
    ]);
    assert_eq!(shown.trim(), "G");
}

/// The rule `commits.signed: block` asks whether the profile of the working tree signs (the
/// signing probe the CLI installs at start): a signing profile passes, no profile is refused.
#[test]
fn commits_signed_block_sees_the_signing_profile() {
    let w = World::new();
    std::fs::write(
        w.repo.join(".repotailor.yml"),
        "version: 1\ncommits:\n  level: block\n  signed: true\n",
    )
    .unwrap();
    // A profile that does not sign: refused, nothing committed.
    w.profiles(&profile_json(&w.folder(), ""));
    let o = w.commit("a.txt", "plain");
    assert!(!o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("commits.signed"), "{}", text(&o));
    assert!(
        !Command::new("git")
            .current_dir(&w.repo)
            .args(["rev-parse", "-q", "--verify", "HEAD"])
            .output()
            .unwrap()
            .status
            .success()
    );
    // A profile that signs: not refused, and signed.
    let (_key, signing) = ssh_signing(&w);
    w.profiles(&profile_json(&w.folder(), &signing));
    let o = w.commit("b.txt", "signed");
    assert!(o.status.success(), "{}", text(&o));
    assert!(w.git(&["cat-file", "commit", "HEAD"]).contains("gpgsig"));
}
