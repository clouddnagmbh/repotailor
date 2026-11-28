// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! One authenticated call to a Git host over the kit's `Transport` (the same HTTP stack the kit's
//! GitHub and GitLab providers use). The token travels only in the `Authorization` header, to the
//! API's own origin, never follows a redirect and is masked in every error.

use std::time::Duration;

use base64::Engine as _;
use bytes::Bytes;
use serde_json::Value;
use tk_net::transport::{HttpBody, HttpRequest, SendOptions, Transport, collect};
use tk_review::ReviewError;
use tk_secrets::redact;

const TIMEOUT: Duration = Duration::from_secs(30);
const ANSWER_LIMIT: usize = 16 * 1024 * 1024;

/// How the token goes into `Authorization`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Auth {
    /// `Bearer <token>`: Bitbucket (access tokens, Data Center HTTP access tokens).
    Bearer,
    /// `token <token>`: Gitea and Forgejo.
    Token,
    /// `Basic base64(":" + token)`: Azure DevOps personal access tokens.
    BasicPat,
}

/// A 2xx answer.
pub(crate) struct Reply {
    pub headers: Vec<(String, String)>,
    pub text: String,
}

impl Reply {
    pub fn json(&self) -> Result<Value, ReviewError> {
        if self.text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&self.text).map_err(|_| {
            ReviewError::Host("the answer is not JSON (is the API address right?)".into())
        })
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub(crate) struct Client<'t, T: Transport> {
    transport: &'t T,
    token: String,
    auth: Auth,
    /// API base without a trailing slash.
    pub api: String,
    user_agent: String,
}

fn options() -> SendOptions {
    SendOptions {
        timeout: Some(TIMEOUT),
        // A redirect could carry the token to another host.
        follow_redirects: false,
        max_redirects: 0,
        client_identity: None,
    }
}

/// The message of an error body of any of the hosts.
fn error_text(body: &Result<Value, String>) -> String {
    let text = match body {
        Ok(v) => {
            let pick = |p: &str| v.pointer(p).and_then(Value::as_str).map(str::to_owned);
            pick("/message")
                .or_else(|| pick("/error/message"))
                .or_else(|| pick("/errors/0/message"))
                .or_else(|| pick("/error"))
                .unwrap_or_else(|| v.to_string())
        }
        Err(text) => text.clone(),
    };
    text.trim().chars().take(300).collect()
}

impl<'t, T: Transport> Client<'t, T> {
    pub fn new(transport: &'t T, token: &str, auth: Auth, api: &str, user_agent: &str) -> Self {
        Self {
            transport,
            token: token.trim().to_owned(),
            auth,
            api: api.trim().trim_end_matches('/').to_owned(),
            user_agent: user_agent.to_owned(),
        }
    }

    fn authorization(&self) -> String {
        match self.auth {
            Auth::Bearer => format!("Bearer {}", self.token),
            Auth::Token => format!("token {}", self.token),
            Auth::BasicPat => format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(format!(":{}", self.token))
            ),
        }
    }

    /// Everything that must never appear in an error: the token and its `Basic` form.
    fn secrets(&self) -> Vec<String> {
        vec![self.token.clone(), format!(":{}", self.token)]
    }

    fn mask(&self, text: &str) -> String {
        redact(text, &self.secrets())
    }

    /// Whether `url` is on the API's own origin: only then may the token go there.
    pub fn same_origin(&self, url: &str) -> bool {
        match (url::Url::parse(&self.api), url::Url::parse(url)) {
            (Ok(a), Ok(b)) => a.origin() == b.origin(),
            _ => false,
        }
    }

    /// `method url` with an optional JSON body.
    pub async fn call(
        &self,
        method: &str,
        url: &str,
        body: Option<&Value>,
    ) -> Result<Reply, ReviewError> {
        if !self.same_origin(url) {
            return Err(ReviewError::Host(
                "refusing to send the token to another host than the API's".into(),
            ));
        }
        let request = HttpRequest {
            method: method.to_owned(),
            url: url.to_owned(),
            headers: vec![
                ("authorization".to_owned(), self.authorization()),
                ("accept".to_owned(), "application/json".to_owned()),
                ("user-agent".to_owned(), self.user_agent.clone()),
            ],
            body: body.map(|b| HttpBody {
                content_type: Some("application/json".to_owned()),
                bytes: Bytes::from(serde_json::to_vec(b).unwrap_or_default()),
            }),
            options: options(),
        };
        let started = web_time::Instant::now();
        let transport_err = |e: String| ReviewError::Transport(self.mask(&e));
        let response = self
            .transport
            .send(request)
            .await
            .map_err(|e| transport_err(e.to_string()))?;
        let done = collect(response, ANSWER_LIMIT, started)
            .await
            .map_err(|e| transport_err(e.to_string()))?;
        let status = done.head.status;
        let text = String::from_utf8_lossy(&done.body).into_owned();
        if (200..300).contains(&status) {
            return Ok(Reply {
                headers: done.head.headers,
                text,
            });
        }
        let parsed = serde_json::from_str::<Value>(&text).map_err(|_| text);
        let message = self.mask(&error_text(&parsed));
        Err(match status {
            401 => ReviewError::Auth(format!("401 {message}")),
            403 if !message.to_lowercase().contains("rate limit") => {
                ReviewError::Auth(format!("403 {message}"))
            }
            404 => ReviewError::NotFound(message),
            _ => ReviewError::Host(format!("{status} {message}")),
        })
    }

    pub async fn get(&self, url: &str) -> Result<Value, ReviewError> {
        self.call("GET", url, None).await?.json()
    }

    pub async fn post(&self, url: &str, body: &Value) -> Result<Value, ReviewError> {
        self.call("POST", url, Some(body)).await?.json()
    }

    pub async fn put(&self, url: &str, body: &Value) -> Result<Value, ReviewError> {
        self.call("PUT", url, Some(body)).await?.json()
    }
}

/// The array in `v` at `pointer` (anything else is empty).
pub(crate) fn array<'v>(v: &'v Value, pointer: &str) -> &'v [Value] {
    v.pointer(pointer)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

pub(crate) fn text(v: &Value, pointer: &str) -> String {
    v.pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Percent-encodes what is not unreserved or already a `%XX` escape (a path segment in a URL).
pub(crate) fn segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'%') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Percent-encodes everything but unreserved characters (a query value, a branch name).
pub(crate) fn component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
