// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The russh connector behind the kit's SSH remotes (seam N10).
//!
//! One connection per Git command, like `ssh`: resolve the name through `~/.ssh/config`,
//! connect, check the host key against `known_hosts` (asking the [`HostKeyPrompter`] for unknown
//! and changed keys), authenticate (the agent's keys first, then key files), run the command and
//! hand its standard streams to the Git core. russh is asynchronous; the connection runs on a
//! small runtime of its own and the streams are blocking adapters over channels.
//!
//! Errors (gate point A-7): every key refused → `GitError::Auth(host)`; anything else is
//! `GitError::Failed` with a sentence for the user (the name could not be found, the connection
//! was refused, no answer, host key not trusted, an encrypted key without its passphrase).

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use rpt_app::profiles::ProfileLookup;
use rpt_app::ssh::{HostKeyDecision, HostKeyProblem, HostKeyPrompt};
use russh::ChannelMsg;
use russh::client::{self, AuthResult, Handle};
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKey};
use tk_git_types::GitError;
use tk_git_types::ssh::{SshConnector, SshStream, SshTarget};

use crate::config::SshConfig;
use crate::keys::{KeyFile, fingerprint, passphrase_slot};
use crate::known_hosts::{HostCheck, host_key_name};
use crate::{SshEnv, agent};

/// The runtime every SSH connection of this process runs on.
fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("rpt-ssh")
            .enable_all()
            .build()
            .expect("the SSH runtime starts")
    })
}

/// Runs `future` on the SSH runtime and waits for it (from any thread, also one of another
/// runtime's blocking pool).
pub(crate) fn block_on<T: Send + 'static>(
    future: impl Future<Output = T> + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    runtime().spawn(async move {
        let _ = tx.send(future.await);
    });
    rx.recv().ok()
}

/// russh's futures boxed as `Send` where they are made: rustc cannot prove `Send` for them
/// inside the connection's future (higher-ranked lifetimes), only here.
fn send<'a, T>(
    future: impl Future<Output = T> + Send + 'a,
) -> std::pin::Pin<Box<dyn Future<Output = T> + Send + 'a>> {
    Box::pin(future)
}

fn fail(message: impl Into<String>) -> GitError {
    GitError::Failed(message.into())
}

/// The connector: an [`SshEnv`] and, from the profile of the repository, the one key to use.
#[derive(Clone)]
pub struct SshClient {
    env: Arc<SshEnv>,
    key: Option<String>,
}

impl SshClient {
    pub fn new(env: SshEnv) -> Self {
        Self {
            env: Arc::new(env),
            key: None,
        }
    }

    /// Connects with this key only (fingerprint `SHA256:…`, from the profile; agent or file);
    /// `None`: every key of the agent, then the key files of `~/.ssh/config` or the default ones.
    pub fn with_key(mut self, fingerprint: Option<String>) -> Self {
        self.key = fingerprint;
        self
    }

    pub fn env(&self) -> &SshEnv {
        &self.env
    }

    /// The connector for the repository at `worktree`: the SSH key of its profile (strand E's
    /// [`ProfileLookup`]), or every key when the profile names none or none applies.
    pub fn for_worktree(&self, profiles: &dyn ProfileLookup, worktree: &std::path::Path) -> Self {
        let key = profiles
            .resolve(worktree)
            .ok()
            .and_then(|r| r.profile)
            .and_then(|p| p.ssh_key);
        self.clone().with_key(key)
    }
}

impl SshConnector for SshClient {
    fn exec(&self, target: &SshTarget, command: &str) -> Result<SshStream, GitError> {
        let env = self.env.clone();
        let key = self.key.clone();
        let target = target.clone();
        let command = command.to_owned();
        block_on(async move { open(&env, key.as_deref(), &target, &command).await })
            .unwrap_or_else(|| Err(fail("the SSH connection stopped unexpectedly")))
    }
}

/// `host` or `host:port` as the URL names it: what messages and `GitError::Auth` carry.
fn label(target: &SshTarget) -> String {
    match target.port {
        Some(port) if target.host.contains(':') => format!("[{}]:{port}", target.host),
        Some(port) => format!("{}:{port}", target.host),
        None => target.host.clone(),
    }
}

struct Checker {
    env: Arc<SshEnv>,
    host: String,
    port: u16,
    /// Why the host key was not accepted, for the error.
    refused: Arc<Mutex<Option<String>>>,
    /// A question is open (the connect timeout waits for the user).
    asking: Arc<AtomicBool>,
}

impl Checker {
    async fn decide(&self, key: &PublicKey) -> Result<bool, String> {
        let name = host_key_name(&self.host, self.port);
        let known = self.env.known_hosts();
        let check = known
            .check(&self.host, self.port, key)
            .map_err(|e| format!("cannot read {}: {}", known.path().display(), e))?;
        let (problem, previous) = match check {
            HostCheck::Known => return Ok(true),
            HostCheck::Revoked => {
                return Err(format!("the host key of {name} is marked as revoked"));
            }
            HostCheck::Unknown => (HostKeyProblem::Unknown, None),
            HostCheck::Changed { previous } => (HostKeyProblem::Changed, Some(previous)),
        };
        let prompt = HostKeyPrompt {
            id: String::new(),
            host: name.clone(),
            key_type: key.algorithm().as_str().to_owned(),
            fingerprint: fingerprint(key),
            problem,
            previous_fingerprint: previous,
        };
        self.asking.store(true, Ordering::SeqCst);
        let prompter = self.env.host_keys.clone();
        let decision = tokio::task::spawn_blocking(move || prompter.ask(&prompt))
            .await
            .unwrap_or(HostKeyDecision::Reject);
        self.asking.store(false, Ordering::SeqCst);
        match (decision, problem) {
            (HostKeyDecision::TrustOnce, _) => Ok(true),
            (HostKeyDecision::TrustAlways, HostKeyProblem::Unknown) => {
                known.add(&self.host, self.port, key).map_err(|e| {
                    format!("cannot add {name} to {}: {}", known.path().display(), e)
                })?;
                Ok(true)
            }
            (HostKeyDecision::TrustAlways, HostKeyProblem::Changed) => Err(format!(
                "the host key of {name} has changed; a changed key can only be trusted once, \
                 or remove the old entry from known_hosts first"
            )),
            (HostKeyDecision::Reject, HostKeyProblem::Changed) => Err(format!(
                "the host key of {name} has changed and was not trusted (this can mean someone \
                 is intercepting the connection)"
            )),
            (HostKeyDecision::Reject, HostKeyProblem::Unknown) => Err(format!(
                "the host key of {name} is not known and was not trusted"
            )),
        }
    }
}

impl client::Handler for Checker {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let russh::keys::PublicKeyOrCertificate::PublicKey { key, .. } = key else {
            *self.refused.lock().unwrap_or_else(|e| e.into_inner()) = Some(
                "the server shows a host certificate; RepoTailor checks plain host keys only"
                    .to_owned(),
            );
            return Ok(false);
        };
        match self.decide(key).await {
            Ok(ok) => Ok(ok),
            Err(why) => {
                *self.refused.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
                Ok(false)
            }
        }
    }
}

/// Plain words for a failed TCP connection.
fn unreachable(label: &str, e: &std::io::Error) -> GitError {
    use std::io::ErrorKind as K;
    let why = match e.kind() {
        K::ConnectionRefused => {
            "the connection was refused (is the address and port right?)".to_owned()
        }
        K::TimedOut => "there was no answer".to_owned(),
        K::HostUnreachable | K::NetworkUnreachable | K::NetworkDown => {
            "the network is not reachable (are you online?)".to_owned()
        }
        K::ConnectionReset | K::ConnectionAborted => {
            "the connection was closed by the other side".to_owned()
        }
        _ => e.to_string(),
    };
    fail(format!("cannot reach {label}: {why}"))
}

async fn open(
    env: &Arc<SshEnv>,
    only_key: Option<&str>,
    target: &SshTarget,
    command: &str,
) -> Result<SshStream, GitError> {
    let label = label(target);
    let config = SshConfig::load(&env.ssh_dir.join("config"));
    let host = config.resolve(
        &target.host,
        target.user.as_deref(),
        &env.home,
        &env.local_user,
    );
    let port = target.port.or(host.port).unwrap_or(22);
    let user = target
        .user
        .clone()
        .or(host.user.clone())
        .unwrap_or_else(|| env.local_user.clone());
    let secs = env.timeout.as_secs();

    // The address first: "not found" is a different sentence than "refused".
    let addrs: Vec<std::net::SocketAddr> = match tokio::time::timeout(
        env.timeout,
        tokio::net::lookup_host((host.host_name.as_str(), port)),
    )
    .await
    {
        Ok(Ok(a)) => a.collect(),
        Ok(Err(_)) => {
            return Err(fail(format!(
                "cannot reach {label}: the host name {} could not be found (check the address \
                     and your network)",
                host.host_name
            )));
        }
        Err(_) => {
            return Err(fail(format!(
                "cannot reach {label}: no answer within {secs} seconds"
            )));
        }
    };
    let mut last = None;
    let mut tcp = None;
    for addr in addrs {
        match tokio::time::timeout(env.timeout, tokio::net::TcpStream::connect(addr)).await {
            Ok(Ok(s)) => {
                tcp = Some(s);
                break;
            }
            Ok(Err(e)) => last = Some(unreachable(&label, &e)),
            Err(_) => {
                last = Some(fail(format!(
                    "cannot reach {label}: no answer within {secs} seconds"
                )))
            }
        }
    }
    let Some(tcp) = tcp else {
        return Err(
            last.unwrap_or_else(|| fail(format!("cannot reach {label}: it has no address")))
        );
    };
    let _ = tcp.set_nodelay(true);

    let refused = Arc::new(Mutex::new(None));
    let asking = Arc::new(AtomicBool::new(false));
    let checker = Checker {
        env: env.clone(),
        host: host.host_name.clone(),
        port,
        refused: refused.clone(),
        asking: asking.clone(),
    };
    let ssh_config = Arc::new(client::Config {
        inactivity_timeout: None,
        keepalive_interval: Some(Duration::from_secs(15)),
        keepalive_max: 4,
        nodelay: true,
        ..Default::default()
    });
    let connecting = send(client::connect_stream(ssh_config, tcp, checker));
    tokio::pin!(connecting);
    let connected = loop {
        match tokio::time::timeout(env.timeout, &mut connecting).await {
            Ok(r) => break r,
            // The user is looking at the host key: keep waiting (the prompter has its own limit).
            Err(_) if asking.load(Ordering::SeqCst) => continue,
            Err(_) => {
                return Err(fail(format!(
                    "{label} did not answer as an SSH server within {secs} seconds"
                )));
            }
        }
    };
    let mut handle = match connected {
        Ok(h) => h,
        Err(e) => {
            if let Some(why) = refused.lock().unwrap_or_else(|e| e.into_inner()).take() {
                return Err(fail(format!("not connected to {label}: {why}")));
            }
            return Err(fail(format!("the SSH connection to {label} failed: {e}")));
        }
    };

    authenticate(
        env,
        only_key,
        &mut handle,
        &user,
        &label,
        &host.identity_files,
    )
    .await?;

    let channel = match tokio::time::timeout(env.timeout, send(handle.channel_open_session())).await
    {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => return Err(fail(format!("{label} did not open a session: {e}"))),
        Err(_) => {
            return Err(fail(format!(
                "{label} did not open a session within {secs} seconds"
            )));
        }
    };
    let (read_half, write_half) = channel.split();
    // Boxed as `Send` here: rustc cannot prove it for russh's future inside the outer one.
    if let Err(e) = send(write_half.exec(true, command.to_owned())).await {
        return Err(fail(format!("{label} did not run {command}: {e}")));
    }
    Ok(streams(handle, read_half, write_half, label))
}

/// The RSA signature hash the server takes (OpenSSH's default without the server's word).
async fn rsa_hash(handle: &Handle<Checker>, key: &PublicKey) -> Option<HashAlg> {
    if !key.algorithm().is_rsa() {
        return None;
    }
    match send(handle.best_supported_rsa_hash()).await {
        Ok(Some(hash)) => hash,
        _ => Some(HashAlg::Sha512),
    }
}

/// The key files to try: the configured ones, else OpenSSH's defaults.
fn key_files(env: &SshEnv, configured: &[PathBuf]) -> Vec<PathBuf> {
    if !configured.is_empty() {
        return configured.to_vec();
    }
    ["id_ed25519", "id_ecdsa", "id_rsa"]
        .iter()
        .map(|n| env.ssh_dir.join(n))
        .collect()
}

/// Whether the key `fp` may be offered (a profile key allows only itself).
fn wanted(only_key: Option<&str>, fp: &str) -> bool {
    only_key.is_none_or(|k| k == fp)
}

async fn authenticate(
    env: &Arc<SshEnv>,
    only_key: Option<&str>,
    handle: &mut Handle<Checker>,
    user: &str,
    label: &str,
    configured: &[PathBuf],
) -> Result<(), GitError> {
    let mut tried: HashSet<String> = HashSet::new();
    let dropped = |e: russh::Error| fail(format!("the SSH connection to {label} broke off: {e}"));

    // 1. The agent: it signs, no key file is read.
    if let Some((_, mut agent, keys)) = send(agent::connect(&env.agent)).await {
        for key in keys {
            let fp = fingerprint(&key);
            if !wanted(only_key, &fp) || !tried.insert(fp) {
                continue;
            }
            let hash = rsa_hash(handle, &key).await;
            match send(handle.authenticate_publickey_with(user, key, hash, &mut agent)).await {
                Ok(AuthResult::Success) => return Ok(()),
                Ok(AuthResult::Failure { .. }) => {}
                // The agent could not sign (locked, key gone): try the files.
                Err(_) => {}
            }
        }
    }

    // 2. Key files. With a profile key, every key in ~/.ssh is a candidate for it.
    let mut files = key_files(env, configured);
    if only_key.is_some() {
        files.extend(crate::keys::scan(&env.ssh_dir).into_iter().map(|k| k.path));
    }
    let mut missing_passphrase = Vec::new();
    for path in files {
        let Some(public) = KeyFile::public_only(&path) else {
            continue;
        };
        let fp = fingerprint(&public);
        if !wanted(only_key, &fp) || tried.contains(&fp) {
            continue;
        }
        let Some(file) = KeyFile::read(&path) else {
            continue;
        };
        tried.insert(fp.clone());
        let private = match unlock(env, &file).await {
            Some(k) => k,
            None => {
                if file.encrypted {
                    missing_passphrase.push(file.name());
                }
                continue;
            }
        };
        let hash = rsa_hash(handle, &public).await;
        let key = PrivateKeyWithHashAlg::new(Arc::new(private), hash);
        match send(handle.authenticate_publickey(user, key))
            .await
            .map_err(dropped)?
        {
            AuthResult::Success => return Ok(()),
            AuthResult::Failure { .. } => {}
        }
    }
    if let Some(key) = only_key
        && !tried.contains(key)
    {
        return Err(fail(format!(
            "the SSH key {key} of the profile is neither in the agent nor in {}",
            env.ssh_dir.display()
        )));
    }
    if !missing_passphrase.is_empty() {
        return Err(fail(format!(
            "{label} needs a key that is protected by a passphrase ({}): enter its passphrase in \
             the SSH settings, or add the key to your SSH agent",
            missing_passphrase.join(", ")
        )));
    }
    Err(GitError::Auth(label.to_owned()))
}

/// The decrypted key: unencrypted as it is; encrypted with the passphrase in the keychain, or the
/// one the prompter gets (asked once: a passphrase that works is kept in the keychain).
async fn unlock(env: &Arc<SshEnv>, file: &KeyFile) -> Option<russh::keys::PrivateKey> {
    if !file.encrypted {
        return file.load(None).ok();
    }
    let slot = passphrase_slot(&file.id());
    if let Ok(Some(saved)) = env.secrets.get(&slot)
        && let Ok(key) = file.load(Some(&saved))
    {
        return Some(key);
    }
    let prompter = env.passphrases.clone()?;
    let wire = file.to_wire(false, false);
    let passphrase = tokio::task::spawn_blocking(move || prompter.ask(&wire))
        .await
        .ok()??;
    let key = file.load(Some(&passphrase)).ok()?;
    // Kept even if the keychain refuses: the key works for this connection.
    let _ = env.secrets.set(&slot, &passphrase);
    Some(key)
}

/// Blocking reader over the remote command's standard output.
struct ChannelReader {
    rx: tokio::sync::mpsc::Receiver<std::io::Result<Vec<u8>>>,
    buf: Vec<u8>,
    pos: usize,
}

impl Read for ChannelReader {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        while self.pos >= self.buf.len() {
            match self.rx.blocking_recv() {
                Some(Ok(data)) => {
                    self.buf = data;
                    self.pos = 0;
                }
                Some(Err(e)) => return Err(e),
                None => return Ok(0),
            }
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// Blocking writer into the remote command's standard input; dropping it sends end-of-file.
struct ChannelWriter {
    tx: tokio::sync::mpsc::Sender<Vec<u8>>,
}

impl Write for ChannelWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.tx.blocking_send(data.to_vec()).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::BrokenPipe, "the SSH channel is closed")
        })?;
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The largest part of the remote command's error output kept for the message.
const MAX_STDERR: usize = 4096;

fn streams(
    handle: Handle<Checker>,
    mut read_half: russh::ChannelReadHalf,
    write_half: russh::ChannelWriteHalf<client::Msg>,
    label: String,
) -> SshStream {
    let (out_tx, out_rx) = tokio::sync::mpsc::channel::<std::io::Result<Vec<u8>>>(64);
    let (in_tx, mut in_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(64);
    let rt = runtime();
    rt.spawn(async move {
        while let Some(data) = in_rx.recv().await {
            if write_half.data(std::io::Cursor::new(data)).await.is_err() {
                return;
            }
        }
        let _ = write_half.eof().await;
    });
    rt.spawn(async move {
        let mut stderr = Vec::new();
        let mut status = None;
        while let Some(msg) = read_half.wait().await {
            match msg {
                ChannelMsg::Data { data } => {
                    if out_tx.send(Ok(data.to_vec())).await.is_err() {
                        break;
                    }
                }
                ChannelMsg::ExtendedData { data, ext: 1 } => {
                    let room = MAX_STDERR.saturating_sub(stderr.len());
                    stderr.extend_from_slice(&data[..data.len().min(room)]);
                }
                ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
                ChannelMsg::Failure => {
                    let _ = out_tx
                        .send(Err(std::io::Error::other(format!(
                            "{label} refused to run Git (is this a Git server?)"
                        ))))
                        .await;
                    break;
                }
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        if status.is_some_and(|s| s != 0) {
            let text = String::from_utf8_lossy(&stderr);
            let text = text.trim();
            let message = if text.is_empty() {
                format!("Git on {label} stopped with an error")
            } else {
                format!("the server says: {text}")
            };
            let _ = out_tx.send(Err(std::io::Error::other(message))).await;
        }
        drop(out_tx);
        let _ = handle
            .disconnect(russh::Disconnect::ByApplication, "", "en")
            .await;
    });
    SshStream {
        reader: Box::new(ChannelReader {
            rx: out_rx,
            buf: Vec::new(),
            pos: 0,
        }),
        writer: Box::new(ChannelWriter { tx: in_tx }),
    }
}
