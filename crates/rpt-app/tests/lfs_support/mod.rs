// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! A Git LFS server on loopback for the tests (no network beyond `127.0.0.1`): the batch API
//! (`POST <base>/objects/batch`), basic transfer (`GET`/`PUT /objects/<oid>`), `POST /verify`.
//! It wants HTTP Basic `user:secret` (or the header an SSH `git-lfs-authenticate` handed out),
//! remembers every request, and can cut a download in half to test aborted transfers.

#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// `Basic base64("user:secret")`.
pub const BASIC: &str = "Basic dXNlcjpzZWNyZXQ=";
/// What the fake SSH server's `git-lfs-authenticate` hands out.
pub const SSH_TOKEN: &str = "RemoteAuth ssh-token";

#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub authorization: Option<String>,
    pub body: Vec<u8>,
}

#[derive(Default)]
pub struct State {
    pub objects: Mutex<HashMap<String, Vec<u8>>>,
    pub seen: Mutex<Vec<Seen>>,
    /// The next download sends half the object, then closes the connection.
    pub cut_next_download: AtomicBool,
    /// Every upload answers 500.
    pub refuse_uploads: AtomicBool,
    /// Milliseconds a download pauses after its first half (to watch the progress).
    pub slow_ms: AtomicU64,
}

pub struct Server {
    pub port: u16,
    pub state: Arc<State>,
}

impl Server {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(State::default());
        let s = state.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let s = s.clone();
                std::thread::spawn(move || {
                    let _ = serve(stream, port, &s);
                });
            }
        });
        Self { port, state }
    }

    /// The LFS endpoint (`lfs.url`).
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/repo.git/info/lfs", self.port)
    }

    pub fn put(&self, content: &[u8]) -> String {
        let oid = sha256(content);
        self.state
            .objects
            .lock()
            .unwrap()
            .insert(oid.clone(), content.to_vec());
        oid
    }

    pub fn has(&self, oid: &str) -> bool {
        self.state.objects.lock().unwrap().contains_key(oid)
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.state.seen.lock().unwrap().clone()
    }
}

pub fn sha256(data: &[u8]) -> String {
    rpt_app::lfs::pointer::of(data).oid
}

fn serve(stream: TcpStream, port: u16, state: &State) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut out = stream;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let mut parts = line.split_whitespace();
        let method = parts.next().unwrap_or("").to_owned();
        let path = parts.next().unwrap_or("").to_owned();
        let mut headers = HashMap::new();
        loop {
            let mut h = String::new();
            reader.read_line(&mut h)?;
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
            }
        }
        let len: usize = headers
            .get("content-length")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let mut body = vec![0; len];
        reader.read_exact(&mut body)?;
        let authorization = headers.get("authorization").cloned();
        state.seen.lock().unwrap().push(Seen {
            method: method.clone(),
            path: path.clone(),
            authorization: authorization.clone(),
            body: body.clone(),
        });
        let authorized = matches!(authorization.as_deref(), Some(BASIC) | Some(SSH_TOKEN));
        if !authorized {
            respond(
                &mut out,
                401,
                "application/vnd.git-lfs+json",
                br#"{"message":"Credentials needed"}"#,
            )?;
            continue;
        }
        if method == "POST" && path.ends_with("/objects/batch") {
            let answer = batch(&body, port, state);
            respond(
                &mut out,
                200,
                "application/vnd.git-lfs+json",
                answer.as_bytes(),
            )?;
        } else if method == "GET" && path.starts_with("/objects/") {
            let oid = &path["/objects/".len()..];
            let data = state.objects.lock().unwrap().get(oid).cloned();
            let Some(data) = data else {
                respond(&mut out, 404, "text/plain", b"not found")?;
                continue;
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
                data.len()
            );
            out.write_all(head.as_bytes())?;
            let half = data.len() / 2;
            out.write_all(&data[..half])?;
            out.flush()?;
            if state.cut_next_download.swap(false, Ordering::SeqCst) {
                // The connection breaks in the middle of the object.
                let _ = out.shutdown(std::net::Shutdown::Both);
                return Ok(());
            }
            let pause = state.slow_ms.load(Ordering::SeqCst);
            if pause > 0 {
                std::thread::sleep(Duration::from_millis(pause));
            }
            out.write_all(&data[half..])?;
            out.flush()?;
        } else if method == "PUT" && path.starts_with("/objects/") {
            if state.refuse_uploads.load(Ordering::SeqCst) {
                respond(
                    &mut out,
                    500,
                    "application/vnd.git-lfs+json",
                    br#"{"message":"disk full"}"#,
                )?;
                continue;
            }
            let oid = path["/objects/".len()..].to_owned();
            assert_eq!(sha256(&body), oid, "an upload with the wrong content");
            state.objects.lock().unwrap().insert(oid, body);
            respond(&mut out, 200, "text/plain", b"")?;
        } else if method == "POST" && path == "/verify" {
            let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let oid = v["oid"].as_str().unwrap_or("");
            let ok = state.objects.lock().unwrap().contains_key(oid);
            respond(
                &mut out,
                if ok { 200 } else { 404 },
                "application/vnd.git-lfs+json",
                b"{}",
            )?;
        } else {
            respond(&mut out, 404, "text/plain", b"no such route")?;
        }
    }
}

fn respond(out: &mut TcpStream, status: u16, media: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: {media}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    out.write_all(head.as_bytes())?;
    out.write_all(body)?;
    out.flush()
}

fn batch(body: &[u8], port: u16, state: &State) -> String {
    let req: serde_json::Value = serde_json::from_slice(body).unwrap();
    let operation = req["operation"].as_str().unwrap_or("");
    let base = format!("http://127.0.0.1:{port}");
    let objects: Vec<serde_json::Value> = req["objects"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|o| {
            let oid = o["oid"].as_str().unwrap_or("").to_owned();
            let size = o["size"].as_u64().unwrap_or(0);
            let have = state.objects.lock().unwrap().contains_key(&oid);
            match (operation, have) {
                ("download", true) => serde_json::json!({
                    "oid": oid, "size": size,
                    "actions": { "download": { "href": format!("{base}/objects/{oid}") } }
                }),
                ("download", false) => serde_json::json!({
                    "oid": oid, "size": size,
                    "error": { "code": 404, "message": "Object does not exist" }
                }),
                (_, true) => serde_json::json!({ "oid": oid, "size": size }),
                (_, false) => serde_json::json!({
                    "oid": oid, "size": size,
                    "actions": {
                        "upload": { "href": format!("{base}/objects/{oid}") },
                        "verify": { "href": format!("{base}/verify") }
                    }
                }),
            }
        })
        .collect();
    serde_json::json!({ "transfer": "basic", "objects": objects }).to_string()
}

/// Credentials for every host: `user:secret` (in the app: the keychain's).
pub struct TestCredentials;

impl tk_git::CredentialSource for TestCredentials {
    fn get(&self, _host: &str) -> Result<Option<tk_git::Credentials>, tk_git_types::GitError> {
        Ok(Some(tk_git::Credentials {
            username: "user".into(),
            password: "secret".into(),
        }))
    }
}

/// An SSH server that only knows `git-lfs-authenticate`: it hands out the stub's endpoint and
/// [`SSH_TOKEN`], and remembers the commands.
pub struct FakeSsh {
    pub href: String,
    pub commands: Mutex<Vec<String>>,
}

impl tk_git_types::ssh::SshConnector for FakeSsh {
    fn exec(
        &self,
        _target: &tk_git_types::ssh::SshTarget,
        command: &str,
    ) -> Result<tk_git_types::ssh::SshStream, tk_git_types::GitError> {
        self.commands.lock().unwrap().push(command.to_owned());
        let answer = serde_json::json!({
            "href": self.href,
            "header": { "Authorization": SSH_TOKEN },
            "expires_in": 3600
        })
        .to_string();
        Ok(tk_git_types::ssh::SshStream {
            reader: Box::new(std::io::Cursor::new(answer.into_bytes())),
            writer: Box::new(std::io::sink()),
        })
    }
}
