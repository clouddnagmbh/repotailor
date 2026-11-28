// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Helpers of the signing tests: a temporary home with its own Git configuration, a repository
//! whose commits the kit writes, real `git` and `ssh-keygen` to compare with (tests only), a fake
//! keychain, a fake profile lookup (strand E's `ProfileLookup`) and an SSH agent in the process.

#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use rpt_app::AppError;
use rpt_app::profiles::{Profile, ProfileLookup, ProfileReason, ProfileSigning, ResolvedProfile};
use rpt_app::signing::SigningFormat;
use rpt_sign::SignEnv;
use tk_git::{Options, Repo};
use tk_git_types::GitIdentity;
use tk_secrets::{SecretError, SecretSlot, SecretStore};

/// A short temporary folder (gpg-agent's socket path must stay short on macOS).
pub fn short_tmp() -> tempfile::TempDir {
    let base = if cfg!(unix) {
        Some(PathBuf::from("/tmp"))
    } else {
        None
    };
    match base {
        Some(b) if b.is_dir() => tempfile::Builder::new()
            .prefix("gts")
            .tempdir_in(b)
            .unwrap(),
        _ => tempfile::Builder::new().prefix("gts").tempdir().unwrap(),
    }
}

/// A fake keychain.
#[derive(Default)]
pub struct Secrets(pub Mutex<HashMap<SecretSlot, String>>);

impl SecretStore for Secrets {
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

/// Strand E's lookup, faked: one profile (or none) for every working tree.
pub struct Profiles(pub Option<Profile>);

impl ProfileLookup for Profiles {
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

pub fn profile(format: SigningFormat, key: &str, sign_commits: bool) -> Arc<dyn ProfileLookup> {
    Arc::new(Profiles(Some(Profile {
        id: "work".into(),
        name: "Work".into(),
        identity: GitIdentity {
            name: "Ada Lovelace".into(),
            email: "ada@example.com".into(),
        },
        ssh_key: None,
        signing: Some(ProfileSigning {
            format,
            key: key.into(),
            sign_commits,
        }),
        rules: Vec::new(),
        extensions: Default::default(),
    })))
}

/// A home with an empty global configuration, `~/.ssh`, and a repository `work` with one commit.
pub struct World {
    pub tmp: tempfile::TempDir,
    pub home: PathBuf,
    pub work: PathBuf,
    pub secrets: Arc<Secrets>,
    pub global: Arc<Mutex<HashMap<String, String>>>,
    pub gnupg_home: Option<PathBuf>,
    pub agent: Option<PathBuf>,
}

impl World {
    pub fn new() -> Self {
        let tmp = short_tmp();
        let home = tmp.path().join("h");
        let work = tmp.path().join("w");
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(home.join(".gitconfig"), "").unwrap();
        let w = Self {
            tmp,
            home,
            work,
            secrets: Arc::new(Secrets::default()),
            global: Arc::new(Mutex::new(HashMap::new())),
            gnupg_home: None,
            agent: None,
        };
        w.git(&["init", "-q", "-b", "main"]);
        w.config("user.name", "Ada Lovelace");
        w.config("user.email", "ada@example.com");
        w.write("README.md", "hello\n");
        w.git(&["add", "README.md"]);
        w.git(&["commit", "-q", "--no-gpg-sign", "-m", "init"]);
        w
    }

    pub fn dir(&self) -> &Path {
        &self.work
    }

    /// Real `git` in the working tree, with this home and no system configuration.
    pub fn git_cmd(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new("git");
        cmd.current_dir(&self.work)
            .args(args)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.home.join(".gitconfig"))
            .env_remove("SSH_AUTH_SOCK")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE");
        if let Some(g) = &self.gnupg_home {
            cmd.env("GNUPGHOME", g);
        }
        cmd
    }

    /// Runs `git`; panics on failure.
    pub fn git(&self, args: &[&str]) -> String {
        let out = self.git_cmd(args).output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    /// Runs `git`: success, stdout + stderr.
    pub fn git_try(&self, args: &[&str]) -> (bool, String) {
        let out = self.git_cmd(args).output().unwrap();
        (
            out.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        )
    }

    /// Sets a value in the repository's own configuration (what the app and `git` both read).
    pub fn config(&self, key: &str, value: &str) {
        self.git(&["config", key, value]);
    }

    pub fn write(&self, rel: &str, text: &str) {
        let p = self.work.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    pub fn env(&self) -> SignEnv {
        let global = self.global.clone();
        SignEnv {
            home: self.home.clone(),
            options: Options {
                isolated: true,
                profile: rpt_app::git::profile(),
            },
            global: Arc::new(move |k: &str| global.lock().unwrap().get(k).cloned()),
            secrets: self.secrets.clone(),
            agent: self.agent.clone(),
            gpg_search: rpt_sign::gpg::default_search(std::env::var_os("PATH")),
            gnupg_home: self.gnupg_home.clone(),
        }
    }

    /// The repository as the kit opens it, signing and verifying with RepoTailor's signers.
    pub fn repo(&self, profiles: Option<Arc<dyn ProfileLookup>>) -> Repo {
        let env = self.env();
        Repo::open_repository(&self.work, &env.options)
            .unwrap()
            .unwrap()
            .with_signing(rpt_sign::signing(env, profiles))
    }

    /// Writes `rel` and commits it through the kit.
    pub fn commit(
        &self,
        repo: &Repo,
        rel: &str,
        text: &str,
        message: &str,
    ) -> Result<String, tk_git_types::GitError> {
        self.write(rel, text);
        repo.commit(message, &[rel.to_owned()], None).map(|c| c.oid)
    }

    pub fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).trim().to_owned()
    }

    /// `ssh-keygen -t ed25519` into `~/.ssh/<name>`; answers the private key path.
    pub fn ssh_key(&self, name: &str, passphrase: &str, comment: &str) -> PathBuf {
        let path = self.home.join(".ssh").join(name);
        let out = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", passphrase, "-C", comment, "-f"])
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        path
    }

    pub fn public_key(&self, private: &Path) -> String {
        let mut p = private.as_os_str().to_owned();
        p.push(".pub");
        std::fs::read_to_string(p).unwrap().trim().to_owned()
    }

    /// `ada@example.com namespaces="git" <key>` lines for `keys`, in a file the repository names.
    pub fn allow(&self, keys: &[(&str, &str)]) -> PathBuf {
        let file = self.home.join(".ssh").join("allowed_signers");
        let text: String = keys
            .iter()
            .map(|(who, key)| format!("{who} namespaces=\"git\" {key}\n"))
            .collect();
        std::fs::write(&file, text).unwrap();
        self.config("gpg.ssh.allowedSignersFile", file.to_str().unwrap());
        file
    }

    /// `%G?` of a commit as real `git` sees it.
    pub fn git_state(&self, rev: &str) -> String {
        self.git(&["log", "-1", "--format=%G?", rev])
            .trim()
            .to_owned()
    }
}

/// The commit object without its `gpgsig` header: what was signed.
pub fn payload(raw: &str) -> String {
    let (head, msg) = raw.split_once("\n\n").unwrap();
    let mut out = String::new();
    let mut skipping = false;
    for line in head.lines() {
        if line.starts_with("gpgsig ") {
            skipping = true;
        } else if skipping && line.starts_with(' ') {
        } else {
            skipping = false;
            out.push_str(line);
            out.push('\n');
        }
    }
    format!("{out}\n{msg}")
}

/// The armor of the `gpgsig` header of a raw commit.
pub fn armor(raw: &str) -> Option<String> {
    let head = raw.split_once("\n\n")?.0;
    let mut out: Option<String> = None;
    for line in head.lines() {
        if let Some(first) = line.strip_prefix("gpgsig ") {
            out = Some(format!("{first}\n"));
        } else if let (Some(o), Some(rest)) = (out.as_mut(), line.strip_prefix(' ')) {
            o.push_str(rest);
            o.push('\n');
        } else if out.is_some() {
            break;
        }
    }
    out
}

/// Stores `text` as a commit object as it is (a forger's commit), answers its id.
pub fn hash_commit(w: &World, text: &str) -> String {
    use std::io::Write as _;
    let mut child = w
        .git_cmd(&[
            "hash-object",
            "-t",
            "commit",
            "-w",
            "--stdin",
            "--literally",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    String::from_utf8(child.wait_with_output().unwrap().stdout)
        .unwrap()
        .trim()
        .to_owned()
}

/// Runs `cmd` with `input` on stdin; answers stdout, panics on failure.
pub fn pipe(mut cmd: Command, input: &[u8]) -> String {
    use std::io::Write as _;
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// Every file under `dir` (recursively) with its bytes.
pub fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files(&p));
        } else if let Ok(b) = std::fs::read(&p) {
            out.push((p, b));
        }
    }
    out
}

pub fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// An SSH agent in this process (Unix socket) holding `keys`, answering the list and sign
/// requests; the agent's keys never reach the code under test.
#[cfg(unix)]
pub fn agent(dir: &Path, keys: Vec<ssh_key::PrivateKey>) -> PathBuf {
    use signature::Signer as _;
    use ssh_encoding::{Decode, Encode};
    use std::io::{Read, Write};

    fn put(out: &mut Vec<u8>, b: &[u8]) {
        out.extend_from_slice(&(b.len() as u32).to_be_bytes());
        out.extend_from_slice(b);
    }
    fn take<'a>(i: &mut &'a [u8]) -> &'a [u8] {
        let n = u32::from_be_bytes(i[..4].try_into().unwrap()) as usize;
        let (s, rest) = i[4..].split_at(n);
        *i = rest;
        s
    }
    let path = dir.join("agent.sock");
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            loop {
                let mut len = [0u8; 4];
                if s.read_exact(&mut len).is_err() {
                    break;
                }
                let mut body = vec![0u8; u32::from_be_bytes(len) as usize];
                if s.read_exact(&mut body).is_err() {
                    break;
                }
                let mut answer = Vec::new();
                match body[0] {
                    11 => {
                        answer.push(12);
                        answer.extend_from_slice(&(keys.len() as u32).to_be_bytes());
                        for k in &keys {
                            let mut blob = Vec::new();
                            k.public_key().key_data().encode(&mut blob).unwrap();
                            put(&mut answer, &blob);
                            put(&mut answer, k.comment().as_bytes());
                        }
                    }
                    13 => {
                        let mut i = &body[1..];
                        let blob = take(&mut i);
                        let data = take(&mut i);
                        let want = ssh_key::public::KeyData::decode(&mut &blob[..]).unwrap();
                        match keys.iter().find(|k| k.public_key().key_data() == &want) {
                            Some(k) => {
                                let sig: ssh_key::Signature = k.try_sign(data).unwrap();
                                let mut enc = Vec::new();
                                sig.encode(&mut enc).unwrap();
                                answer.push(14);
                                put(&mut answer, &enc);
                            }
                            None => answer.push(5),
                        }
                    }
                    _ => answer.push(5),
                }
                let mut frame = Vec::new();
                put(&mut frame, &answer);
                if s.write_all(&frame).is_err() {
                    break;
                }
            }
        }
    });
    path
}

/// GnuPG for the tests: a fresh `GNUPGHOME` with one key without passphrase; the agent is
/// stopped when the guard is dropped. `None` when no `gpg` is installed.
pub struct Gpg {
    pub home: PathBuf,
    pub program: PathBuf,
    pub fingerprint: String,
    _tmp: tempfile::TempDir,
}

impl Gpg {
    pub fn new(uid: &str) -> Option<Self> {
        let program = gpg_program()?;
        let tmp = short_tmp();
        let home = tmp.path().to_path_buf();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let mut g = Self {
            home,
            program,
            fingerprint: String::new(),
            _tmp: tmp,
        };
        g.run(&[
            "--batch",
            "--pinentry-mode",
            "loopback",
            "--passphrase",
            "",
            "--quick-gen-key",
            uid,
            "ed25519",
            "sign",
            "never",
        ]);
        let colons = g.run(&["--list-secret-keys", "--with-colons"]);
        let fingerprint = colons
            .lines()
            .find(|l| l.starts_with("fpr:"))
            .and_then(|l| l.split(':').nth(9))
            .unwrap()
            .to_owned();
        g.fingerprint = fingerprint;
        Some(g)
    }

    pub fn run(&self, args: &[&str]) -> String {
        let out = Command::new(&self.program)
            .env("GNUPGHOME", &self.home)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "gpg {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// The public key, armored.
    pub fn export(&self) -> String {
        self.run(&["--armor", "--export", &self.fingerprint])
    }

    pub fn import(&self, armored: &str) {
        let mut cmd = Command::new(&self.program);
        cmd.env("GNUPGHOME", &self.home)
            .args(["--batch", "--import"]);
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        use std::io::Write as _;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(armored.as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success());
    }
}

impl Drop for Gpg {
    fn drop(&mut self) {
        let _ = Command::new("gpgconf")
            .env("GNUPGHOME", &self.home)
            .args(["--kill", "all"])
            .output();
    }
}

/// The installed `gpg`, if any (searched like the app searches it).
pub fn gpg_program() -> Option<PathBuf> {
    let name = if cfg!(windows) { "gpg.exe" } else { "gpg" };
    rpt_sign::gpg::default_search(std::env::var_os("PATH"))
        .into_iter()
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}
