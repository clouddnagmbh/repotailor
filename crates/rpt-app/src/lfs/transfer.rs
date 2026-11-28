// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The Git LFS batch API (`docs/api/batch.md` of git-lfs), basic transfer, over the kit's
//! HTTP stack (`tk-net`): `POST <endpoint>/objects/batch` names the objects, the answer says
//! where to download or upload each (`actions`), then each object goes on its own (`GET`,
//! `PUT`, `POST verify`). Credentials are the stored ones of the Git host (the same as for
//! HTTPS Git), Basic, sent over plain `http://` only to loopback hosts; an SSH remote asks the
//! server with `git-lfs-authenticate` instead. A remote on this machine is copied from and to
//! directly. Every object is checked (SHA-256, size) before it appears in the store.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use tk_git::CredentialSource;
use tk_git_types::ssh::{SshConnector, SshTarget};
use tk_net::transport::{HttpBody, HttpRequest, SendOptions, Transport as _};

use super::endpoint::{Endpoint, SshAuth};
use super::progress::Progress;
use super::store::{self, Incoming};
use super::{LfsDirection, LfsPointer};
use crate::AppError;

const MEDIA: &str = "application/vnd.git-lfs+json";
/// Objects per batch request (git-lfs: 100).
const BATCH: usize = 100;
const BATCH_TIMEOUT: Duration = Duration::from_secs(60);

/// What a transfer needs besides the endpoint.
pub struct Client<'a> {
    pub endpoint: &'a Endpoint,
    pub credentials: &'a (dyn CredentialSource + Sync),
    pub ssh: Option<Arc<dyn SshConnector>>,
    /// The repository's common Git dir (the local store).
    pub common_dir: &'a Path,
    /// The branch the objects belong to (`ref` of the batch request), if known.
    pub refname: Option<String>,
}

#[derive(Serialize)]
struct BatchRequest<'a> {
    operation: &'a str,
    transfers: [&'a str; 1],
    #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
    refname: Option<RefName<'a>>,
    objects: Vec<ObjectSpec<'a>>,
    hash_algo: &'a str,
}

#[derive(Serialize)]
struct RefName<'a> {
    name: &'a str,
}

#[derive(Serialize)]
struct ObjectSpec<'a> {
    oid: &'a str,
    size: u64,
}

#[derive(Deserialize)]
struct BatchResponse {
    #[serde(default)]
    objects: Vec<ObjectAnswer>,
}

#[derive(Deserialize)]
struct ObjectAnswer {
    oid: String,
    #[serde(default)]
    actions: BTreeMap<String, Action>,
    #[serde(default)]
    error: Option<ObjectError>,
}

#[derive(Deserialize, Clone)]
struct Action {
    href: String,
    #[serde(default)]
    header: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct ObjectError {
    #[serde(default)]
    code: u16,
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct SshAnswer {
    href: String,
    #[serde(default)]
    header: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct ServerMessage {
    #[serde(default)]
    message: String,
}

/// The objects that could not be downloaded, with the reason (plain words).
pub type Failures = Vec<(LfsPointer, String)>;

impl Client<'_> {
    /// Downloads `wanted` (those the store lacks) into the store; what failed is returned, an
    /// error only when nothing could be asked at all (no network, refused credentials).
    pub fn download(
        &self,
        wanted: &[LfsPointer],
        progress: &Progress,
    ) -> Result<Failures, AppError> {
        let mut wanted: Vec<LfsPointer> = wanted
            .iter()
            .filter(|p| !store::has(self.common_dir, p))
            .cloned()
            .collect();
        wanted.sort_by(|a, b| a.oid.cmp(&b.oid));
        wanted.dedup();
        if wanted.is_empty() {
            return Ok(Vec::new());
        }
        let _running = progress.start(LfsDirection::Download, &wanted);
        match self.endpoint {
            Endpoint::Local(remote) => Ok(wanted
                .iter()
                .filter_map(|p| {
                    let r = copy(remote, self.common_dir, p);
                    progress.bytes(p.size);
                    progress.done(p);
                    r.err().map(|e| (p.clone(), e.to_string()))
                })
                .collect()),
            Endpoint::Http { .. } => run_off_runtime(|| self.http(&wanted, "download", progress)),
        }
    }

    /// Uploads `objects` the server lacks (the server says which); any failure is an error.
    pub fn upload(&self, objects: &[LfsPointer], progress: &Progress) -> Result<(), AppError> {
        if objects.is_empty() {
            return Ok(());
        }
        for p in objects {
            if !store::has(self.common_dir, p) {
                return Err(AppError::Git {
                    message: format!(
                        "cannot push: the LFS object {} is missing on this machine (run Download first on the clone that has it)",
                        store::short(&p.oid)
                    ),
                });
            }
        }
        let _running = progress.start(LfsDirection::Upload, objects);
        match self.endpoint {
            Endpoint::Local(remote) => {
                for p in objects {
                    if !store::has(remote, p) {
                        copy(self.common_dir, remote, p)?;
                    }
                    progress.bytes(p.size);
                    progress.done(p);
                }
                Ok(())
            }
            Endpoint::Http { .. } => {
                let failures = run_off_runtime(|| self.http(objects, "upload", progress))?;
                match failures.first() {
                    None => Ok(()),
                    Some((p, why)) => Err(AppError::Git {
                        message: format!(
                            "cannot push: uploading the LFS object {} failed: {why}",
                            store::short(&p.oid)
                        ),
                    }),
                }
            }
        }
    }

    fn http(
        &self,
        objects: &[LfsPointer],
        operation: &str,
        progress: &Progress,
    ) -> Result<Failures, AppError> {
        let Endpoint::Http {
            url,
            host,
            https,
            loopback,
            ssh,
        } = self.endpoint
        else {
            return Ok(Vec::new());
        };
        // Where to ask, and with which headers.
        let (base, mut headers) = match ssh {
            Some(auth) => self.ssh_authenticate(auth, operation)?,
            None => (url.clone(), BTreeMap::new()),
        };
        let basic = match self.credentials.get(host)? {
            Some(_) if !https && !loopback => {
                return Err(AppError::Git {
                    message: format!(
                        "refusing to send credentials over unencrypted http:// to {host}; use an https:// URL"
                    ),
                });
            }
            Some(c) if ssh.is_none() => Some(format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD
                    .encode(format!("{}:{}", c.username, c.password))
            )),
            _ => None,
        };
        if let Some(b) = &basic {
            headers.insert("Authorization".into(), b.clone());
        }
        // What authorizes the transfers that go back to the batch host: our Basic credentials,
        // or the header `git-lfs-authenticate` handed out.
        let auth = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
            .map(|(_, v)| v.clone());
        let batch_host = href_host(&base).unwrap_or(host).to_owned();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            let transport =
                tk_net::transport::native::NativeTransport::new().map_err(|e| AppError::Git {
                    message: format!("the LFS server could not be reached: {e}"),
                })?;
            let mut failures = Vec::new();
            for chunk in objects.chunks(BATCH) {
                let body = serde_json::to_vec(&BatchRequest {
                    operation,
                    transfers: ["basic"],
                    refname: self.refname.as_deref().map(|name| RefName { name }),
                    objects: chunk
                        .iter()
                        .map(|p| ObjectSpec {
                            oid: &p.oid,
                            size: p.size,
                        })
                        .collect(),
                    hash_algo: "sha256",
                })
                .map_err(json)?;
                let mut req_headers: Vec<(String, String)> = headers
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                req_headers.push(("Accept".into(), MEDIA.into()));
                let response = send(
                    &transport,
                    HttpRequest {
                        method: "POST".into(),
                        url: format!("{}/objects/batch", base.trim_end_matches('/')),
                        headers: req_headers,
                        body: Some(HttpBody {
                            content_type: Some(MEDIA.into()),
                            bytes: body.into(),
                        }),
                        options: SendOptions {
                            timeout: Some(BATCH_TIMEOUT),
                            ..SendOptions::default()
                        },
                    },
                    host,
                )
                .await?;
                let answer: BatchResponse =
                    serde_json::from_slice(&response).map_err(|e| AppError::Git {
                        message: format!("the LFS server sent an invalid answer: {e}"),
                    })?;
                for p in chunk {
                    let Some(a) = answer.objects.iter().find(|o| o.oid == p.oid) else {
                        failures.push((p.clone(), "the server did not answer for it".into()));
                        continue;
                    };
                    if let Some(e) = &a.error {
                        failures.push((p.clone(), format!("{} ({})", e.message, e.code)));
                        continue;
                    }
                    let result = match operation {
                        "download" => match a.actions.get("download") {
                            Some(action) => {
                                self.get(
                                    &transport,
                                    action,
                                    p,
                                    &batch_host,
                                    auth.as_deref(),
                                    progress,
                                )
                                .await
                            }
                            None => Err(AppError::Git {
                                message: "the server offered no download".into(),
                            }),
                        },
                        _ => match a.actions.get("upload") {
                            // Nothing to do: the server has it.
                            None => Ok(()),
                            Some(action) => {
                                let r = self
                                    .put(
                                        &transport,
                                        action,
                                        p,
                                        &batch_host,
                                        auth.as_deref(),
                                        progress,
                                    )
                                    .await;
                                match (r, a.actions.get("verify")) {
                                    (Ok(()), Some(verify)) => {
                                        self.verify(
                                            &transport,
                                            verify,
                                            p,
                                            &batch_host,
                                            auth.as_deref(),
                                        )
                                        .await
                                    }
                                    (r, _) => r,
                                }
                            }
                        },
                    };
                    progress.done(p);
                    if let Err(e) = result {
                        failures.push((p.clone(), e.to_string()));
                    }
                }
            }
            Ok(failures)
        })
    }

    fn ssh_authenticate(
        &self,
        auth: &SshAuth,
        operation: &str,
    ) -> Result<(String, BTreeMap<String, String>), AppError> {
        let connector = self.ssh.as_ref().ok_or_else(|| {
            AppError::unsupported(format!(
                "LFS over SSH needs the SSH connection to {}",
                auth.host
            ))
        })?;
        let target = SshTarget {
            user: auth.user.clone(),
            host: auth.host.clone(),
            port: auth.port,
            path: auth.path.clone(),
        };
        let quoted = format!("'{}'", auth.path.replace('\'', "'\\''"));
        let stream = connector.exec(
            &target,
            &format!("git-lfs-authenticate {quoted} {operation}"),
        )?;
        drop(stream.writer);
        let mut out = Vec::new();
        let mut reader = stream.reader;
        reader.read_to_end(&mut out)?;
        let answer: SshAnswer = serde_json::from_slice(&out).map_err(|_| AppError::Git {
            message: format!("{} did not answer git-lfs-authenticate", auth.host),
        })?;
        Ok((answer.href, answer.header))
    }

    /// Request headers of `action`: its own, else our Basic credentials when the action goes
    /// back to the endpoint's host.
    fn action_headers(action: &Action, host: &str, basic: Option<&str>) -> Vec<(String, String)> {
        let mut headers: Vec<(String, String)> = action
            .header
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let has_auth = headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("authorization"));
        let same_host = href_host(&action.href).is_some_and(|h| h == host);
        if !has_auth
            && same_host
            && let Some(b) = basic
        {
            headers.push(("Authorization".into(), b.to_owned()));
        }
        headers
    }

    async fn get(
        &self,
        transport: &tk_net::transport::native::NativeTransport,
        action: &Action,
        pointer: &LfsPointer,
        host: &str,
        basic: Option<&str>,
        progress: &Progress,
    ) -> Result<(), AppError> {
        let response = transport
            .send(HttpRequest {
                method: "GET".into(),
                url: action.href.clone(),
                headers: Self::action_headers(action, host, basic),
                body: None,
                options: SendOptions::default(),
            })
            .await
            .map_err(net_error)?;
        if response.head.status / 100 != 2 {
            return Err(status_error(response.head.status, host, &[]));
        }
        let mut body = response.body;
        let mut incoming = Incoming::new(self.common_dir, pointer)?;
        while let Some(chunk) = std::future::poll_fn(|cx| body.as_mut().poll_next(cx)).await {
            let chunk = chunk.map_err(net_error)?;
            incoming.write(&chunk)?;
            progress.bytes(chunk.len() as u64);
        }
        incoming.finish()
    }

    async fn put(
        &self,
        transport: &tk_net::transport::native::NativeTransport,
        action: &Action,
        pointer: &LfsPointer,
        host: &str,
        basic: Option<&str>,
        progress: &Progress,
    ) -> Result<(), AppError> {
        let data = store::read(self.common_dir, pointer).ok_or_else(|| AppError::Git {
            message: format!("the LFS object {} is missing", store::short(&pointer.oid)),
        })?;
        let len = data.len() as u64;
        let response = transport
            .send(HttpRequest {
                method: "PUT".into(),
                url: action.href.clone(),
                headers: Self::action_headers(action, host, basic),
                body: Some(HttpBody {
                    content_type: Some("application/octet-stream".into()),
                    bytes: data.into(),
                }),
                options: SendOptions::default(),
            })
            .await
            .map_err(net_error)?;
        let status = response.head.status;
        let body = read_body(response, 64 * 1024).await?;
        if status / 100 != 2 {
            return Err(status_error(status, host, &body));
        }
        progress.bytes(len);
        Ok(())
    }

    async fn verify(
        &self,
        transport: &tk_net::transport::native::NativeTransport,
        action: &Action,
        pointer: &LfsPointer,
        host: &str,
        basic: Option<&str>,
    ) -> Result<(), AppError> {
        let mut headers = Self::action_headers(action, host, basic);
        headers.push(("Accept".into(), MEDIA.into()));
        let body = serde_json::to_vec(&ObjectSpec {
            oid: &pointer.oid,
            size: pointer.size,
        })
        .map_err(json)?;
        send(
            transport,
            HttpRequest {
                method: "POST".into(),
                url: action.href.clone(),
                headers,
                body: Some(HttpBody {
                    content_type: Some(MEDIA.into()),
                    bytes: body.into(),
                }),
                options: SendOptions {
                    timeout: Some(BATCH_TIMEOUT),
                    ..SendOptions::default()
                },
            },
            host,
        )
        .await
        .map(|_| ())
    }
}

/// Sends `request` and reads the (small) answer; a status other than 2xx is an error.
async fn send(
    transport: &tk_net::transport::native::NativeTransport,
    request: HttpRequest,
    host: &str,
) -> Result<Vec<u8>, AppError> {
    let response = transport.send(request).await.map_err(net_error)?;
    let status = response.head.status;
    let body = read_body(response, 16 * 1024 * 1024).await?;
    if status / 100 != 2 {
        return Err(status_error(status, host, &body));
    }
    Ok(body)
}

/// The body of `response`, at most `limit` bytes kept.
async fn read_body(
    response: tk_net::transport::Response,
    limit: usize,
) -> Result<Vec<u8>, AppError> {
    let mut body = response.body;
    let mut out = Vec::new();
    while let Some(chunk) = std::future::poll_fn(|cx| body.as_mut().poll_next(cx)).await {
        let chunk = chunk.map_err(net_error)?;
        let room = limit.saturating_sub(out.len());
        out.extend_from_slice(&chunk[..chunk.len().min(room)]);
    }
    Ok(out)
}

fn json(e: serde_json::Error) -> AppError {
    AppError::Git {
        message: format!("cannot write an LFS request: {e}"),
    }
}

fn net_error(e: tk_net::transport::TransportError) -> AppError {
    AppError::Git {
        message: format!("the LFS server could not be reached: {e}"),
    }
}

fn status_error(status: u16, host: &str, body: &[u8]) -> AppError {
    if status == 401 || status == 403 {
        return AppError::GitAuth {
            message: host.to_owned(),
        };
    }
    let said = serde_json::from_slice::<ServerMessage>(body)
        .map(|m| m.message)
        .unwrap_or_default();
    AppError::Git {
        message: if said.is_empty() {
            format!("the LFS server answered {status}")
        } else {
            format!("the LFS server answered {status}: {said}")
        },
    }
}

/// `host[:port]` of an absolute URL.
fn href_host(href: &str) -> Option<&str> {
    let rest = href
        .strip_prefix("https://")
        .or_else(|| href.strip_prefix("http://"))?;
    let authority = rest.split('/').next()?;
    Some(authority.rsplit('@').next().unwrap_or(authority))
}

/// Copies one object between two stores on this machine (checked like a download).
fn copy(from: &Path, to: &Path, pointer: &LfsPointer) -> Result<(), AppError> {
    let data = store::read(from, pointer).ok_or_else(|| AppError::Git {
        message: format!(
            "the LFS object {} is not in {}",
            store::short(&pointer.oid),
            from.display()
        ),
    })?;
    let mut incoming = Incoming::new(to, pointer)?;
    incoming.write(&data)?;
    incoming.finish()
}

/// Runs `f` where a runtime of its own may block: on this thread, or on a helper thread when
/// this one already belongs to a tokio runtime (a desktop command's blocking thread does).
fn run_off_runtime<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    if tokio::runtime::Handle::try_current().is_err() {
        return f();
    }
    std::thread::scope(|s| s.spawn(f).join().expect("the LFS transfer thread panicked"))
}
