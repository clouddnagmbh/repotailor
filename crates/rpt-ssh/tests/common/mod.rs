// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Shared parts of the rpt-ssh tests: an SSH server in the test process (russh, Ed25519 host key)
//! that runs the installed `git upload-pack`/`git receive-pack` for the repositories below its
//! root, like a Git host does after authentication; a keychain in memory; prompters that record
//! what they were asked; an agent (Unix socket) holding keys only in memory; and temporary
//! `HOME`, `~/.ssh` and config folders. Real `git` is used only here, as the server side and as
//! the comparison; the code under test never runs it.

#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use rpt_app::ssh::{HostKeyDecision, HostKeyPrompt, HostKeyPrompter, SshKey};
use rpt_ssh::{AgentSource, PassphrasePrompter, SshClient, SshEnv};
use russh::keys::ssh_key::LineEnding;
use russh::keys::{Algorithm, PrivateKey, PublicKey};
use russh::server::{Auth, Msg, Session};
use russh::{Channel, ChannelId};
use tk_secrets::{SecretError, SecretSlot, SecretStore};

pub fn have_git() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

pub fn have_ssh() -> bool {
    Command::new("ssh").arg("-V").output().is_ok()
}

/// Skips the test (with a message) when `git` is missing.
#[macro_export]
macro_rules! need_git {
    () => {
        if !common::have_git() {
            eprintln!("skipped: git is not installed");
            return;
        }
    };
}

pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    })
}

// --- folders -----------------------------------------------------------------------------

pub struct Tmp(pub PathBuf);

impl Tmp {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn tmp(name: &str) -> Tmp {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "rpt-ssh-{name}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Tmp(std::fs::canonicalize(&dir).unwrap())
}

// --- keys --------------------------------------------------------------------------------

pub fn ed25519(comment: &str) -> PrivateKey {
    let mut key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
    key.set_comment(comment);
    key
}

/// Writes `key` (encrypted with `passphrase`) as `<dir>/<name>` and `<name>.pub`.
pub fn write_key(dir: &Path, name: &str, key: &PrivateKey, passphrase: Option<&str>) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let stored = match passphrase {
        Some(p) => key.encrypt(&mut rand::rng(), p).unwrap(),
        None => key.clone(),
    };
    let path = dir.join(name);
    std::fs::write(&path, stored.to_openssh(LineEnding::LF).unwrap().as_bytes()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    std::fs::write(
        dir.join(format!("{name}.pub")),
        format!("{}\n", key.public_key().to_openssh().unwrap()),
    )
    .unwrap();
    path
}

// --- keychain and prompters --------------------------------------------------------------

#[derive(Default)]
pub struct MemorySecrets(pub Mutex<HashMap<SecretSlot, String>>);

impl SecretStore for MemorySecrets {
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

/// Answers every host-key question with `decision` and records the questions.
pub struct Answer {
    pub decision: Mutex<HostKeyDecision>,
    pub asked: Mutex<Vec<HostKeyPrompt>>,
}

impl Answer {
    pub fn new(decision: HostKeyDecision) -> Arc<Self> {
        Arc::new(Self {
            decision: Mutex::new(decision),
            asked: Mutex::new(Vec::new()),
        })
    }
    pub fn set(&self, decision: HostKeyDecision) {
        *self.decision.lock().unwrap() = decision;
    }
    pub fn count(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

impl HostKeyPrompter for Answer {
    fn ask(&self, prompt: &HostKeyPrompt) -> HostKeyDecision {
        self.asked.lock().unwrap().push(prompt.clone());
        *self.decision.lock().unwrap()
    }
}

/// Gives `passphrase` and counts the questions.
pub struct Passphrase {
    pub passphrase: Option<String>,
    pub asked: AtomicUsize,
}

impl PassphrasePrompter for Passphrase {
    fn ask(&self, _key: &SshKey) -> Option<String> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.passphrase.clone()
    }
}

/// A user with a fresh home: `<home>/.ssh` (empty), `<home>/config` as the app's config folder,
/// no agent, the keychain in memory, host keys trusted always (tests that check the question
/// change `host_keys`).
pub struct User {
    pub home: Tmp,
    pub secrets: Arc<MemorySecrets>,
    pub env: SshEnv,
}

pub fn user(answer: Arc<dyn HostKeyPrompter>) -> User {
    let home = tmp("home");
    let secrets = Arc::new(MemorySecrets::default());
    let env = SshEnv {
        ssh_dir: home.path().join(".ssh"),
        config_dir: home.path().join("config"),
        agent: AgentSource::None,
        secrets: secrets.clone(),
        host_keys: answer,
        passphrases: None,
        timeout: Duration::from_secs(10),
        local_user: "tester".into(),
        home: home.path().to_path_buf(),
    };
    std::fs::create_dir_all(&env.ssh_dir).unwrap();
    User { home, secrets, env }
}

impl User {
    pub fn client(&self) -> SshClient {
        SshClient::new(self.env.clone())
    }
    pub fn ssh_dir(&self) -> &Path {
        &self.env.ssh_dir
    }
}

// --- the SSH server ----------------------------------------------------------------------

/// What the server saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exec {
    pub user: String,
    pub command: String,
}

pub struct Server {
    pub port: u16,
    /// The repositories live below this folder; URL paths are relative to it.
    pub root: Tmp,
    pub host_key: PrivateKey,
    pub authorized: Arc<Mutex<Vec<PublicKey>>>,
    /// The user name the server accepts.
    pub user: Arc<Mutex<String>>,
    pub execs: Arc<Mutex<Vec<Exec>>>,
}

impl Server {
    pub fn start() -> Self {
        let root = tmp("server");
        let host_key = ed25519("test host");
        let authorized = Arc::new(Mutex::new(Vec::new()));
        let user = Arc::new(Mutex::new("git".to_owned()));
        let execs = Arc::new(Mutex::new(Vec::new()));
        let config = Arc::new(russh::server::Config {
            keys: vec![host_key.clone()],
            auth_rejection_time: Duration::from_millis(10),
            auth_rejection_time_initial: Some(Duration::from_millis(0)),
            inactivity_timeout: Some(Duration::from_secs(60)),
            ..Default::default()
        });
        let listener = runtime()
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Conn {
            root: root.path().to_path_buf(),
            authorized: authorized.clone(),
            user: user.clone(),
            execs: execs.clone(),
            login: String::new(),
            stdin: HashMap::new(),
        };
        runtime().spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                let handler = state.clone();
                let config = config.clone();
                tokio::spawn(async move {
                    if let Ok(session) = russh::server::run_stream(config, stream, handler).await {
                        let _ = session.await;
                    }
                });
            }
        });
        Self {
            port,
            root,
            host_key,
            authorized,
            user,
            execs,
        }
    }

    pub fn authorize(&self, key: &PublicKey) {
        self.authorized.lock().unwrap().push(key.clone());
    }

    pub fn url(&self, path: &str) -> String {
        format!("ssh://git@127.0.0.1:{}/{path}", self.port)
    }

    /// The `known_hosts` line that trusts this server.
    pub fn known_hosts_line(&self) -> String {
        let key = self.host_key.public_key().to_openssh().unwrap();
        let mut parts = key.split_whitespace();
        format!(
            "[127.0.0.1]:{} {} {}\n",
            self.port,
            parts.next().unwrap(),
            parts.next().unwrap()
        )
    }

    /// A bare repository `<root>/<name>`.
    pub fn bare(&self, name: &str) -> PathBuf {
        let path = self.root.path().join(name);
        git(
            self.root.path(),
            &["init", "-q", "--bare", "-b", "main", name],
        );
        path
    }
}

#[derive(Clone)]
struct Conn {
    root: PathBuf,
    authorized: Arc<Mutex<Vec<PublicKey>>>,
    user: Arc<Mutex<String>>,
    execs: Arc<Mutex<Vec<Exec>>>,
    login: String,
    stdin: HashMap<ChannelId, tokio::sync::mpsc::UnboundedSender<Option<Vec<u8>>>>,
}

impl Conn {
    fn allowed(&self, user: &str, key: &PublicKey) -> bool {
        *self.user.lock().unwrap() == user
            && self
                .authorized
                .lock()
                .unwrap()
                .iter()
                .any(|k| k.key_data() == key.key_data())
    }
}

/// `git-upload-pack '/a/b.git'` → (`upload-pack`, `a/b.git`).
fn parse_command(command: &str) -> Option<(String, String)> {
    let (service, quoted) = command.split_once(' ')?;
    let service = service.strip_prefix("git-")?;
    if service != "upload-pack" && service != "receive-pack" {
        return None;
    }
    let path = quoted
        .strip_prefix('\'')?
        .strip_suffix('\'')?
        .replace(r"'\''", "'");
    Some((service.to_owned(), path.trim_start_matches('/').to_owned()))
}

impl russh::server::Handler for Conn {
    type Error = russh::Error;

    async fn auth_publickey_offered(
        &mut self,
        user: &str,
        offer: russh::server::PublicKeyOffer<'_>,
    ) -> Result<Auth, Self::Error> {
        Ok(if self.allowed(user, offer.public_key) {
            Auth::Accept
        } else {
            Auth::reject()
        })
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: russh::server::VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        if self.allowed(user, key.public_key) {
            self.login = user.to_owned();
            Ok(Auth::Accept)
        } else {
            Ok(Auth::reject())
        }
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        reply: russh::server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let command = String::from_utf8_lossy(data).into_owned();
        self.execs.lock().unwrap().push(Exec {
            user: self.login.clone(),
            command: command.clone(),
        });
        let Some((service, path)) = parse_command(&command) else {
            session.channel_failure(channel)?;
            return Ok(());
        };
        let mut child = match tokio::process::Command::new("git")
            .arg(&service)
            .arg(self.root.join(&path))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
        {
            Ok(c) => c,
            Err(_) => {
                session.channel_failure(channel)?;
                return Ok(());
            }
        };
        session.channel_success(channel)?;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Option<Vec<u8>>>();
        self.stdin.insert(channel, tx);
        let mut stdin = child.stdin.take().unwrap();
        tokio::spawn(async move {
            use tokio::io::AsyncWriteExt as _;
            while let Some(Some(data)) = rx.recv().await {
                if stdin.write_all(&data).await.is_err() {
                    break;
                }
            }
            drop(stdin);
        });
        let handle = session.handle();
        let mut stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt as _;
            let err_handle = handle.clone();
            let errors = tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                while let Ok(n) = stderr.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    let _ = err_handle
                        .extended_data(channel, 1, buf[..n].to_vec())
                        .await;
                }
            });
            let mut buf = vec![0u8; 32768];
            while let Ok(n) = stdout.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                if handle.data(channel, buf[..n].to_vec()).await.is_err() {
                    break;
                }
            }
            let _ = errors.await;
            let code = child.wait().await.ok().and_then(|s| s.code()).unwrap_or(1);
            let _ = handle.exit_status_request(channel, code as u32).await;
            let _ = handle.eof(channel).await;
            let _ = handle.close(channel).await;
        });
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(tx) = self.stdin.get(&channel) {
            let _ = tx.send(Some(data.to_vec()));
        }
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(tx) = self.stdin.remove(&channel) {
            let _ = tx.send(None);
        }
        Ok(())
    }
}

// --- an agent ----------------------------------------------------------------------------

#[derive(Clone)]
struct CountingAgent(Arc<AtomicUsize>);

impl russh::keys::agent::server::Agent for CountingAgent {
    fn confirm_request(
        &self,
        msg: russh::keys::agent::server::MessageType,
    ) -> impl Future<Output = bool> + Send {
        if matches!(msg, russh::keys::agent::server::MessageType::Sign) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
        async { true }
    }
}

/// An agent on a Unix socket holding `keys` in memory; returns the socket and the number of
/// signatures it made.
#[cfg(unix)]
pub fn agent(dir: &Path, keys: &[PrivateKey]) -> (PathBuf, Arc<AtomicUsize>) {
    let socket = dir.join("agent.sock");
    let listener = runtime()
        .block_on(async { tokio::net::UnixListener::bind(&socket) })
        .unwrap();
    let signed = Arc::new(AtomicUsize::new(0));
    let agent = CountingAgent(signed.clone());
    runtime().spawn(async move {
        let stream = Box::pin(futures::stream::unfold(listener, |l| async move {
            let next = l.accept().await.map(|(s, _)| s);
            Some((next, l))
        }));
        let _ = russh::keys::agent::server::serve(stream, agent).await;
    });
    let socket_path = socket.clone();
    let keys = keys.to_vec();
    runtime().block_on(async move {
        let mut client = russh::keys::agent::client::AgentClient::connect_uds(&socket_path)
            .await
            .unwrap();
        for key in &keys {
            client.add_identity(key, &[]).await.unwrap();
        }
    });
    (socket, signed)
}

// --- git ---------------------------------------------------------------------------------

/// Runs the installed `git` in `dir` with a fixed identity and no user configuration; panics on
/// failure; returns standard output.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = git_raw(dir, args, &[]);
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn git_raw(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> std::process::Output {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.com")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.com")
        .env("GIT_AUTHOR_DATE", "2026-11-27T10:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-11-27T10:00:00Z");
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.output().unwrap()
}

/// A work tree at `dir` with one commit per entry of `files` on `main`.
pub fn work(dir: &Path, commits: &[(&str, &str)]) {
    git(dir, &["init", "-q", "-b", "main"]);
    for (file, text) in commits {
        std::fs::write(dir.join(file), text).unwrap();
        git(dir, &["add", file]);
        git(dir, &["commit", "-q", "-m", &format!("write {file}")]);
    }
}

/// `git for-each-ref` of a repository: refs and their values, sorted.
pub fn refs(dir: &Path) -> String {
    git(dir, &["for-each-ref", "--format=%(refname) %(objectname)"])
}

/// Every object reachable from any ref.
pub fn objects(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = git(dir, &["rev-list", "--objects", "--all"])
        .lines()
        .map(|l| l.split_whitespace().next().unwrap_or_default().to_owned())
        .collect();
    all.sort();
    all
}

/// RepoTailor's profile, without the user's global Git configuration.
pub fn opts() -> tk_git::Options {
    tk_git::Options {
        isolated: true,
        profile: rpt_app::git::profile(),
    }
}

/// Opens the repository at `dir` with RepoTailor's profile and `client` as its SSH connector.
pub fn repo(dir: &Path, client: &SshClient) -> tk_git::Repo {
    tk_git::Repo::open_repository(dir, &opts())
        .unwrap()
        .unwrap()
        .with_ssh(Some(Arc::new(client.clone())))
}

/// Clones `url` into `parent` through `client`.
pub fn clone(url: &str, parent: &Path, client: &SshClient) -> Result<PathBuf, tk_git::GitError> {
    tk_git::clone_with_ssh(
        url,
        parent,
        None,
        &tk_git::NoCredentials,
        &opts(),
        Some(Arc::new(client.clone())),
    )
}
