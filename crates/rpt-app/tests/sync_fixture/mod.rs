// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Fixtures of the strand-F tests (commit and sync): a working copy cloned from a bare remote on
//! this machine, a second clone for "someone else", a secret store in memory and fakes of the
//! profile lookup and the signer. Real `git` builds the fixtures and is the witness; the code
//! under test never runs it.

#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use rpt_app::AppError;
use rpt_app::profiles::{Profile, ProfileLookup, ProfileReason, ResolvedProfile};
use rpt_app::sync::{SignerSource, Writer};
use tk_git::NoCredentials;
use tk_git_types::GitIdentity;
use tk_secrets::{SecretError, SecretSlot, SecretStore};

/// `git` with no global or system configuration.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .output()
        .expect("git is installed");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

pub fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub fn read(dir: &Path, rel: &str) -> String {
    std::fs::read_to_string(dir.join(rel)).unwrap()
}

/// A bare remote with one commit on `main` and two clones of it (`work`: ours, `other`: someone
/// else's), each with its own identity in its local configuration.
pub struct Fixture {
    _tmp: tempfile::TempDir,
    pub remote: PathBuf,
    pub work: PathBuf,
    pub other: PathBuf,
}

pub fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let base = tk_git::canonical(tmp.path()).unwrap();
    let remote = base.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    let seed = base.join("seed");
    std::fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    write(
        &seed,
        "README.md",
        "# App\n\nline one\nline two\nline three\n",
    );
    write(&seed, "src/app.txt", "app\n");
    git(&seed, &["add", "-A"]);
    git(&seed, &["commit", "-q", "-m", "init"]);
    git(
        &seed,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&seed, &["push", "-q", "origin", "main"]);
    let clone = |name: &str, user: &str| {
        git(&base, &["clone", "-q", remote.to_str().unwrap(), name]);
        let dir = base.join(name);
        git(&dir, &["config", "user.name", user]);
        git(
            &dir,
            &[
                "config",
                "user.email",
                &format!("{}@example.org", user.to_lowercase()),
            ],
        );
        dir
    };
    let work = clone("work", "Ada");
    let other = clone("other", "Bob");
    Fixture {
        _tmp: tmp,
        remote,
        work,
        other,
    }
}

impl Fixture {
    /// Someone else commits `file` and pushes (with real `git`).
    pub fn they_push(&self, file: &str, text: &str, message: &str) -> String {
        git(&self.other, &["pull", "-q", "--no-rebase"]);
        write(&self.other, file, text);
        git(&self.other, &["add", "-A"]);
        git(&self.other, &["commit", "-q", "-m", message]);
        git(&self.other, &["push", "-q", "origin", "HEAD"]);
        git(&self.other, &["rev-parse", "HEAD"])
    }

    pub fn remote_ref(&self, name: &str) -> Option<String> {
        let out = Command::new("git")
            .args(["rev-parse", "--verify", "-q", name])
            .current_dir(&self.remote)
            .output()
            .unwrap();
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    pub fn head(&self) -> String {
        git(&self.work, &["rev-parse", "HEAD"])
    }
}

/// What a user sees of a working copy, through real `git`: refs (without RepoTailor's own
/// backups), `HEAD`, status, the merge state, and every working file byte by byte.
pub fn snapshot(dir: &Path) -> String {
    let refs: Vec<String> = git(dir, &["for-each-ref", "--format=%(refname) %(objectname)"])
        .lines()
        .filter(|l| !l.starts_with("refs/repotailor/"))
        .map(str::to_owned)
        .collect();
    let mut files = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            if e.file_name() == ".git" {
                continue;
            }
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                files.insert(
                    p.strip_prefix(dir)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                    std::fs::read(&p).unwrap(),
                );
            }
        }
    }
    format!(
        "refs: {refs:#?}\nHEAD: {}\nstatus: {}\nmerge: {}\nfiles: {files:?}",
        std::fs::read_to_string(dir.join(".git/HEAD")).unwrap(),
        git(dir, &["status", "--porcelain=v1", "--branch"]),
        dir.join(".git/MERGE_HEAD").exists(),
    )
}

/// A secret store in memory.
#[derive(Default)]
pub struct MemoryStore(pub Mutex<HashMap<SecretSlot, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, slot: &SecretSlot) -> Result<Option<String>, SecretError> {
        Ok(self.0.lock().unwrap().get(slot).cloned())
    }
    fn set(&self, slot: &SecretSlot, value: &str) -> Result<(), SecretError> {
        self.0
            .lock()
            .unwrap()
            .insert(slot.clone(), value.to_owned());
        Ok(())
    }
    fn delete(&self, slot: &SecretSlot) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(slot);
        Ok(())
    }
}

/// Strand E's `ProfileLookup`, faked: one profile for every working tree.
pub struct FakeProfiles(pub Option<Profile>);

impl ProfileLookup for FakeProfiles {
    fn resolve(&self, _worktree: &Path) -> Result<ResolvedProfile, AppError> {
        Ok(ResolvedProfile {
            reason: if self.0.is_some() {
                ProfileReason::Chosen
            } else {
                ProfileReason::None
            },
            profile: self.0.clone(),
        })
    }
}

pub fn profile(name: &str, email: &str) -> Profile {
    Profile {
        id: "work".into(),
        name: "Work".into(),
        identity: GitIdentity {
            name: name.into(),
            email: email.into(),
        },
        ssh_key: None,
        signing: None,
        rules: Vec::new(),
        extensions: Default::default(),
    }
}

/// Strand D's signer, faked: a fixed armored text, and who asked.
pub struct FakeSigner {
    pub asked: Mutex<Vec<Option<String>>>,
}

pub const FAKE_SIGNATURE: &str =
    "-----BEGIN SSH SIGNATURE-----\nZmFrZQ==\n-----END SSH SIGNATURE-----";

struct Fixed;

impl tk_git::sign::CommitSigner for Fixed {
    fn sign(
        &self,
        _workdir: &Path,
        _payload: &[u8],
    ) -> Result<Option<String>, tk_git_types::GitError> {
        Ok(Some(FAKE_SIGNATURE.into()))
    }
}

impl SignerSource for FakeSigner {
    fn signing(
        &self,
        _worktree: &Path,
        profile: Option<&Profile>,
    ) -> Result<tk_git::sign::Signing, AppError> {
        self.asked
            .lock()
            .unwrap()
            .push(profile.map(|p| p.identity.email.clone()));
        Ok(tk_git::sign::Signing {
            signer: Some(std::sync::Arc::new(Fixed)),
            verifier: None,
        })
    }
}

/// A writer without profiles, signer or credentials (local remotes need none).
pub fn writer() -> Writer<'static> {
    Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    }
}
