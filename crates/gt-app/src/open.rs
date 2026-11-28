// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! "Open in GitTailor" and `gittailor://` links (wave 7, strand D; interface).
//!
//! The rules (docs/wellen/welle-7.md, decision 4):
//! - `gittailor://open?path=<path>` opens a folder as a tab; `gittailor://clone?url=<url>` opens
//!   the clone dialog **prefilled and never starts a clone**: the user confirms, and chooses the
//!   target folder. Only `https://`, `ssh://` and `git@host:path` URLs are accepted.
//! - A running app receives calls through a single instance; a call before the window listens is
//!   queued ([`OpenService::take_pending`]) and delivered once.
//! - The CLI `gittailor open <path>` starts the app or notifies the running one.
//! - A link only ever asks the app to show something; nothing is changed by a link alone.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::hooks::Platform;

/// The URL scheme.
pub const SCHEME: &str = "gittailor";
/// The longest link text taken in, in bytes.
pub const MAX_LINK: usize = 4096;
/// Name of the Tauri event that carries a [`DeepLink`] to a running window.
pub const EVENT: &str = "open://link";

/// What a link or a shell integration asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DeepLink {
    /// Open this folder (its working tree) as a tab.
    Open { path: String },
    /// Show the clone dialog with this URL filled in.
    Clone { url: String },
}

/// What the desktop and the CLI call (strand D).
pub trait OpenService: Send + Sync {
    /// Reads a `gittailor://` link; refused with `invalid` for another scheme, an unknown
    /// action, a missing or malformed parameter or a URL that is not clonable (see above).
    fn parse(&self, link: &str) -> Result<DeepLink, AppError>;
    /// The calls received before the window listened, oldest first; the queue is emptied.
    fn take_pending(&self) -> Result<Vec<DeepLink>, AppError>;
}

/// The longest clone address taken in, in bytes.
const MAX_URL: usize = 2048;

/// Control characters (also NUL and line breaks) never belong in a link, a path or an address:
/// they would split a command line or a log line.
fn has_control(text: &str) -> bool {
    text.chars().any(char::is_control)
}

/// Decodes `%XX` escapes; the result must be UTF-8. `+` stays a plus (paths contain it).
fn percent_decode(text: &str) -> Result<String, AppError> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
                .ok_or_else(|| AppError::invalid("the link has a broken % escape"))?;
            out.push(hex);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| AppError::invalid("the link is not valid UTF-8 text"))
}

/// Encodes everything but unreserved characters and `/`, so a path survives a link.
fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn is_absolute(path: &str) -> bool {
    let b = path.as_bytes();
    path.starts_with('/')
        || path.starts_with("\\\\")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'\\' | b'/'))
}

fn host_ok(host: &str) -> bool {
    if let Some(v6) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return !v6.is_empty()
            && v6
                .chars()
                .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.');
    }
    !host.is_empty()
        && !host.starts_with(['-', '.'])
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

/// `host` or `host:port`.
fn host_port_ok(authority: &str) -> bool {
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.ends_with(':') && !port.contains(']') => {
            host_ok(host)
                && !port.is_empty()
                && port.len() <= 5
                && port.bytes().all(|b| b.is_ascii_digit())
        }
        _ => host_ok(authority),
    }
}

/// Why `url` may not fill the clone dialog, or `None` if it may. Only `https://host/path`,
/// `ssh://[user@]host[:port]/path` and `git@host:path`; never credentials in the address, never
/// `file://`, `http://`, `ext::` or anything else Git could run.
pub fn clone_url_problem(url: &str) -> Option<&'static str> {
    if url.is_empty() || url.len() > MAX_URL {
        return Some("the address is empty or too long");
    }
    if has_control(url) || url.chars().any(char::is_whitespace) {
        return Some("the address contains spaces or control characters");
    }
    let split = |rest: &str| -> (String, String) {
        match rest.find('/') {
            Some(i) => (rest[..i].to_owned(), rest[i + 1..].to_owned()),
            None => (rest.to_owned(), String::new()),
        }
    };
    if let Some(rest) = url.strip_prefix("https://") {
        let (authority, path) = split(rest);
        if authority.contains('@') {
            return Some("the address must not contain credentials");
        }
        if !host_port_ok(&authority) || path.is_empty() {
            return Some("the address needs a host and a path");
        }
        return None;
    }
    if let Some(rest) = url.strip_prefix("ssh://") {
        let (authority, path) = split(rest);
        let (user, host) = match authority.split_once('@') {
            Some((u, h)) => (Some(u), h),
            None => (None, authority.as_str()),
        };
        if let Some(u) = user {
            if u.is_empty()
                || !u
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            {
                return Some("the address must not contain credentials");
            }
        }
        if !host_port_ok(host) || path.is_empty() {
            return Some("the address needs a host and a path");
        }
        return None;
    }
    if let Some(rest) = url.strip_prefix("git@") {
        return match rest.split_once(':') {
            Some((host, path)) if host_ok(host) && !path.is_empty() => None,
            _ => Some("the address needs a host and a path"),
        };
    }
    Some("only https://, ssh:// and git@host:path addresses are accepted")
}

/// Parses a link: `gittailor://open?path=<absolute path>` or `gittailor://clone?url=<address>`,
/// parameters percent-encoded. Anything else is `invalid` and says why.
pub fn parse_link(link: &str) -> Result<DeepLink, AppError> {
    if link.len() > MAX_LINK {
        return Err(AppError::invalid("the link is too long"));
    }
    if has_control(link) {
        return Err(AppError::invalid("the link contains control characters"));
    }
    let prefix = format!("{SCHEME}://");
    let rest = match link.get(..prefix.len()) {
        Some(p) if p.eq_ignore_ascii_case(&prefix) => &link[prefix.len()..],
        _ => return Err(AppError::invalid(format!("not a {SCHEME}:// link"))),
    };
    if rest.contains('#') {
        return Err(AppError::invalid("the link must not have a fragment"));
    }
    let (action, query) = rest.split_once('?').unwrap_or((rest, ""));
    let action = action.trim_end_matches('/').to_ascii_lowercase();
    let wanted = match action.as_str() {
        "open" => "path",
        "clone" => "url",
        other => {
            return Err(AppError::invalid(format!(
                "unknown link action \"{other}\" (expected open or clone)"
            )));
        }
    };
    let mut value: Option<String> = None;
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (key, raw) = pair.split_once('=').unwrap_or((pair, ""));
        if key != wanted {
            return Err(AppError::invalid(format!(
                "unknown parameter \"{key}\" (expected {wanted})"
            )));
        }
        if value.is_some() {
            return Err(AppError::invalid(format!("\"{wanted}\" is given twice")));
        }
        let decoded = percent_decode(raw)?;
        if has_control(&decoded) {
            return Err(AppError::invalid("the link contains control characters"));
        }
        value = Some(decoded);
    }
    let value = value
        .filter(|v| !v.is_empty())
        .ok_or_else(|| AppError::invalid(format!("the link needs \"{wanted}\"")))?;
    if wanted == "path" {
        if !is_absolute(&value) {
            return Err(AppError::invalid("the path must be absolute"));
        }
        Ok(DeepLink::Open { path: value })
    } else {
        match clone_url_problem(&value) {
            None => Ok(DeepLink::Clone { url: value }),
            Some(why) => Err(AppError::invalid(why)),
        }
    }
}

/// The link that opens `path` (an absolute path) in GitTailor.
pub fn open_link(path: &str) -> String {
    format!("{SCHEME}://open?path={}", percent_encode(path))
}

/// The link that fills the clone dialog with `url` (the "Clone in GitTailor" link of a web page).
pub fn clone_link(url: &str) -> String {
    format!("{SCHEME}://clone?url={}", percent_encode(url))
}

/// The program and arguments that hand `link` to the installed app (or start it): the system's
/// own URL opener, so a running instance gets it through the single instance and a closed app is
/// started with it. Never a shell; the link is one argument.
pub fn open_command(platform: Platform, link: &str) -> (String, Vec<String>) {
    match platform {
        Platform::Mac => ("open".into(), vec![link.into()]),
        Platform::Windows => (
            "rundll32".into(),
            vec!["url.dll,FileProtocolHandler".into(), link.into()],
        ),
        Platform::Other => ("xdg-open".into(), vec![link.into()]),
    }
}

/// `file:///a/b%20c` to `/a/b c` (and `file:///C:/x` to `C:/x`): what the system hands over when
/// a folder is dropped on the app. Only an empty or `localhost` host.
fn file_url_path(url: &str) -> Option<String> {
    let rest = url
        .get(..7)
        .filter(|p| p.eq_ignore_ascii_case("file://"))
        .map(|_| &url[7..])?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let path = percent_decode(rest).ok()?;
    let path = match path.as_bytes() {
        [b'/', d, b':', ..] if d.is_ascii_alphabetic() => path[1..].to_owned(),
        _ => path,
    };
    (!has_control(&path) && is_absolute(&path)).then_some(path)
}

/// What a command line or the system hands over: `gittailor://` links and folders (the "Open
/// with" and "Open in GitTailor" entries pass the folder as an argument; macOS passes `file://`
/// URLs). `args` has no program name. A relative folder is taken from `cwd`; anything that is not
/// a link or an existing folder is dropped (a file, an option, a broken link).
pub fn links_from_args(args: &[String], cwd: Option<&Path>) -> Vec<DeepLink> {
    let mut out = Vec::new();
    for arg in args {
        if arg.len() > MAX_LINK || has_control(arg) {
            continue;
        }
        if arg
            .get(..SCHEME.len() + 1)
            .is_some_and(|p| p.eq_ignore_ascii_case("gittailor:"))
        {
            if let Ok(link) = parse_link(arg) {
                out.push(link);
            }
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        let path: PathBuf = match file_url_path(arg) {
            Some(p) => PathBuf::from(p),
            None if arg.contains("://") => continue,
            None => match cwd {
                Some(cwd) => cwd.join(arg),
                None => PathBuf::from(arg),
            },
        };
        if path.is_dir() {
            out.push(DeepLink::Open {
                path: path.to_string_lossy().into_owned(),
            });
        }
    }
    out
}

/// Calls that arrived before the window listened, and whether it listens now. One per process
/// ([`Opener`] uses it); a type of its own so tests build fresh ones.
#[derive(Debug, Default)]
pub struct Pending {
    queue: Mutex<Vec<DeepLink>>,
    listening: AtomicBool,
}

impl Pending {
    pub const fn new() -> Self {
        Self {
            queue: Mutex::new(Vec::new()),
            listening: AtomicBool::new(false),
        }
    }

    /// Hands a call over: `Some(link)` when the window listens (send the event), else it is
    /// queued and `None` comes back.
    pub fn deliver(&self, link: DeepLink) -> Option<DeepLink> {
        // The lock is held while the flag is read: a `take` in between would lose the call.
        let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        if self.listening.load(Ordering::SeqCst) {
            return Some(link);
        }
        queue.push(link);
        None
    }

    /// Empties the queue; from now on the window listens.
    pub fn take(&self) -> Vec<DeepLink> {
        let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        self.listening.store(true, Ordering::SeqCst);
        std::mem::take(&mut *queue)
    }
}

static PENDING: Pending = Pending::new();

/// The process-wide queue the desktop fills and the window empties.
pub fn pending() -> &'static Pending {
    &PENDING
}

/// The open service.
#[derive(Debug, Default, Clone, Copy)]
pub struct Opener;

impl OpenService for Opener {
    fn parse(&self, link: &str) -> Result<DeepLink, AppError> {
        parse_link(link)
    }
    fn take_pending(&self) -> Result<Vec<DeepLink>, AppError> {
        Ok(PENDING.take())
    }
}
