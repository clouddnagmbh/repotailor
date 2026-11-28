// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The allowed signers file of OpenSSH (`ssh-keygen(1)`, section ALLOWED SIGNERS), as
//! `gpg.ssh.allowedSignersFile` points to it:
//!
//! ```text
//! # principals [options] key
//! ada@example.com namespaces="git" ssh-ed25519 AAAA…
//! "Ada Lovelace",*@example.com valid-after="20260101" ssh-ed25519 AAAA… comment
//! ```
//!
//! Reading keeps every line; changing the file rewrites only the lines that change, keeps the
//! previous file as `<file>.bak` and writes atomically (undo class `Trash`).

use std::path::{Path, PathBuf};

use rpt_app::AppError;
use rpt_app::signing::AllowedSigner;
use ssh_key::PublicKey;
use ssh_key::public::KeyData;

/// One line of the file that names a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The principals field as written (comma-separated patterns, unquoted).
    pub principals: String,
    pub cert_authority: bool,
    /// `namespaces="…"`; `None`: every namespace.
    pub namespaces: Option<String>,
    /// `valid-after` / `valid-before` as Unix seconds.
    pub valid_after: Option<i64>,
    pub valid_before: Option<i64>,
    pub key: KeyData,
    /// `ssh-ed25519 AAAA…` (no comment).
    pub public_key: String,
}

impl Entry {
    /// Whether this line trusts `key` for signatures in `namespace` made at `time` (Unix
    /// seconds, the committer date; `None`: now is not checked), as `ssh-keygen -Y
    /// find-principals` decides. Certificate authorities do not match plain keys.
    pub fn trusts(&self, key: &KeyData, namespace: &str, time: Option<i64>) -> bool {
        if self.cert_authority || &self.key != key {
            return false;
        }
        if let Some(ns) = &self.namespaces
            && !match_list(namespace, ns)
        {
            return false;
        }
        if let Some(t) = time
            && (self.valid_after.is_some_and(|a| t < a) || self.valid_before.is_some_and(|b| t > b))
        {
            return false;
        }
        true
    }
}

/// The lines of `text` that name a key; comments, blank and unreadable lines are skipped (as
/// `ssh-keygen` skips them).
pub fn parse(text: &str) -> Vec<Entry> {
    text.lines().filter_map(parse_line).collect()
}

/// The next whitespace-delimited token, with `"…"` quoting (OpenSSH `strdelimw`).
fn token(line: &mut &str) -> Option<String> {
    let s = line.trim_start();
    if s.is_empty() {
        *line = s;
        return None;
    }
    let mut out = String::new();
    let mut quoted = false;
    let mut end = s.len();
    for (i, c) in s.char_indices() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                end = i;
                break;
            }
            c => out.push(c),
        }
    }
    *line = &s[end..];
    Some(out)
}

/// The options field kept raw (quotes included), split later.
fn raw_token<'a>(line: &mut &'a str) -> Option<&'a str> {
    let s = line.trim_start();
    if s.is_empty() {
        return None;
    }
    let mut quoted = false;
    let mut end = s.len();
    for (i, c) in s.char_indices() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    *line = &s[end..];
    Some(&s[..end])
}

fn looks_like_key_type(t: &str) -> bool {
    t.starts_with("ssh-") || t.starts_with("ecdsa-") || t.starts_with("sk-")
}

fn parse_line(line: &str) -> Option<Entry> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let mut rest = trimmed;
    let principals = token(&mut rest)?;
    let mut entry_opts = (false, None, None, None);
    let mut probe = rest;
    let next = raw_token(&mut probe)?;
    if !looks_like_key_type(next) {
        entry_opts = parse_options(next)?;
        rest = probe;
    }
    let mut probe = rest;
    let kind = raw_token(&mut probe)?;
    let data = raw_token(&mut probe)?;
    let public_key = format!("{kind} {data}");
    let key = PublicKey::from_openssh(&public_key).ok()?;
    let (cert_authority, namespaces, valid_after, valid_before) = entry_opts;
    Some(Entry {
        principals,
        cert_authority,
        namespaces,
        valid_after,
        valid_before,
        key: key.key_data().clone(),
        public_key,
    })
}

type Options = (bool, Option<String>, Option<i64>, Option<i64>);

fn parse_options(field: &str) -> Option<Options> {
    let mut out: Options = (false, None, None, None);
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in field.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                current.push(c);
            }
            ',' if !quoted => parts.push(std::mem::take(&mut current)),
            c => current.push(c),
        }
    }
    parts.push(current);
    for part in parts {
        let (name, value) = match part.split_once('=') {
            Some((n, v)) => (n.to_ascii_lowercase(), Some(v.trim_matches('"').to_owned())),
            None => (part.to_ascii_lowercase(), None),
        };
        match (name.as_str(), value) {
            ("cert-authority", None) => out.0 = true,
            ("namespaces", Some(v)) => out.1 = Some(v),
            ("valid-after", Some(v)) => out.2 = Some(parse_time(&v)?),
            ("valid-before", Some(v)) => out.3 = Some(parse_time(&v)?),
            // OpenSSH rejects unknown options: the line does not count.
            _ => return None,
        }
    }
    Some(out)
}

/// `YYYYMMDD[HHMM[SS]][Z]` as Unix seconds. Times without `Z` are local in OpenSSH; they are
/// read as UTC here (a difference of hours at most, on the day the validity starts or ends).
fn parse_time(v: &str) -> Option<i64> {
    let v = v
        .strip_suffix('Z')
        .or_else(|| v.strip_suffix('z'))
        .unwrap_or(v);
    if !v.bytes().all(|b| b.is_ascii_digit()) || !matches!(v.len(), 8 | 12 | 14) {
        return None;
    }
    let n = |r: std::ops::Range<usize>| v.get(r).and_then(|s| s.parse::<i64>().ok());
    let (y, m, d) = (n(0..4)?, n(4..6)?, n(6..8)?);
    let (hh, mm, ss) = (
        n(8..10).unwrap_or(0),
        n(10..12).unwrap_or(0),
        n(12..14).unwrap_or(0),
    );
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// Days since 1970-01-01 (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// OpenSSH's `match_pattern_list`: comma-separated `*`/`?` patterns, `!` negates (a negated
/// match wins).
pub fn match_list(value: &str, list: &str) -> bool {
    let mut matched = false;
    for pattern in list.split(',') {
        let pattern = pattern.trim();
        if let Some(neg) = pattern.strip_prefix('!') {
            if glob(value, neg) {
                return false;
            }
        } else if glob(value, pattern) {
            matched = true;
        }
    }
    matched
}

fn glob(value: &str, pattern: &str) -> bool {
    fn go(v: &[char], p: &[char]) -> bool {
        match p.split_first() {
            None => v.is_empty(),
            Some(('*', rest)) => (0..=v.len()).any(|i| go(&v[i..], rest)),
            Some(('?', rest)) => !v.is_empty() && go(&v[1..], rest),
            Some((c, rest)) => v.first() == Some(c) && go(&v[1..], rest),
        }
    }
    let v: Vec<char> = value.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    go(&v, &p)
}

/// The allowed signers file at a path.
#[derive(Debug, Clone)]
pub struct AllowedSigners {
    pub path: PathBuf,
}

fn io(path: &Path, what: &str, e: std::io::Error) -> AppError {
    AppError::Io {
        message: format!("cannot {what} {}: {e}", path.display()),
    }
}

impl AllowedSigners {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    fn text(&self) -> Result<String, AppError> {
        match std::fs::read_to_string(&self.path) {
            Ok(t) => Ok(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(io(&self.path, "read", e)),
        }
    }

    /// Every line that names a key (a missing file is empty).
    pub fn list(&self) -> Result<Vec<AllowedSigner>, AppError> {
        Ok(parse(&self.text()?)
            .into_iter()
            .map(|e| AllowedSigner {
                principal: e.principals,
                public_key: e.public_key,
            })
            .collect())
    }

    /// Adds `principal namespaces="git" <key>` unless that principal already trusts that key.
    pub fn allow(&self, signer: &AllowedSigner) -> Result<Vec<AllowedSigner>, AppError> {
        let principal = signer.principal.trim();
        if principal.is_empty() || principal.contains(['"', '\n', '\r']) {
            return Err(AppError::invalid(
                "The principal is the email address (or name) whose signatures this key may make; \
                 it cannot be empty or contain quotes or line breaks.",
            ));
        }
        let key = PublicKey::from_openssh(signer.public_key.trim()).map_err(|_| {
            AppError::invalid(
                "That is not an SSH public key. Paste one line like \"ssh-ed25519 AAAA… comment\" \
                 (the contents of the .pub file).",
            )
        })?;
        let text = self.text()?;
        if parse(&text)
            .iter()
            .any(|e| e.principals == principal && &e.key == key.key_data())
        {
            return self.list();
        }
        let mut line_key = key.clone();
        line_key.set_comment("");
        let encoded = line_key
            .to_openssh()
            .map_err(|e| AppError::invalid(format!("cannot write the key: {e}")))?;
        let quoted = if principal.contains(char::is_whitespace) {
            format!("\"{principal}\"")
        } else {
            principal.to_owned()
        };
        let mut next = text.clone();
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str(&format!("{quoted} namespaces=\"git\" {}\n", encoded.trim()));
        self.write(&text, &next)?;
        self.list()
    }

    /// Removes the lines where `principal` trusts `public_key`.
    pub fn remove(
        &self,
        principal: &str,
        public_key: &str,
    ) -> Result<Vec<AllowedSigner>, AppError> {
        let key = PublicKey::from_openssh(public_key.trim())
            .map_err(|_| AppError::invalid("That is not an SSH public key."))?;
        let text = self.text()?;
        let mut removed = false;
        let mut next = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            let hit = parse_line(line)
                .is_some_and(|e| e.principals == principal.trim() && &e.key == key.key_data());
            if hit {
                removed = true;
            } else {
                next.push_str(line);
            }
        }
        if !removed {
            return Err(AppError::not_found(format!(
                "{principal} with that key is not in {}",
                self.path.display()
            )));
        }
        self.write(&text, &next)?;
        self.list()
    }

    /// Keeps `before` as `<file>.bak` (when there was a file), then replaces the file atomically.
    fn write(&self, before: &str, text: &str) -> Result<(), AppError> {
        let dir = self.path.parent().unwrap_or(Path::new("."));
        if !dir.exists() {
            std::fs::create_dir_all(dir).map_err(|e| io(dir, "create", e))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            }
        }
        if self.path.exists() {
            let mut bak = self.path.clone().into_os_string();
            bak.push(".bak");
            std::fs::write(&bak, before).map_err(|e| io(Path::new(&bak), "write", e))?;
        }
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| io(dir, "write in", e))?;
        std::io::Write::write_all(&mut tmp, text.as_bytes())
            .map_err(|e| io(&self.path, "write", e))?;
        tmp.persist(&self.path)
            .map_err(|e| io(&self.path, "write", e.error))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOo9Ub6pZP0gSk2d4dCT6SALWrsP7ZqYvXjvIW4Cx5Ff";

    #[test]
    fn lines_with_options_and_quotes() {
        let text = format!(
            "# comment\n\nada@example.com {KEY} laptop\n\"Ada L\",*@example.com namespaces=\"git,file\" {KEY}\n\
             ca@example.com cert-authority {KEY}\nbad@example.com valid-after=\"20260101\",valid-before=\"20270101Z\" {KEY}\n\
             broken line\n"
        );
        let e = parse(&text);
        assert_eq!(e.len(), 4);
        assert_eq!(e[0].principals, "ada@example.com");
        assert_eq!(e[0].public_key, KEY);
        assert_eq!(e[1].principals, "Ada L,*@example.com");
        assert_eq!(e[1].namespaces.as_deref(), Some("git,file"));
        assert!(e[2].cert_authority);
        assert_eq!(e[3].valid_after, Some(1_767_225_600));
        assert_eq!(e[3].valid_before, Some(1_798_761_600));
        let key = e[0].key.clone();
        assert!(e[0].trusts(&key, "git", None));
        assert!(e[1].trusts(&key, "git", None));
        assert!(!e[2].trusts(&key, "git", None));
        assert!(e[3].trusts(&key, "git", Some(1_780_000_000)));
        assert!(!e[3].trusts(&key, "git", Some(1_700_000_000)));
    }

    #[test]
    fn patterns_as_openssh_matches_them() {
        assert!(match_list("git", "git"));
        assert!(match_list("git", "file,g*"));
        assert!(!match_list("git", "file"));
        assert!(!match_list("git", "*,!git"));
        assert!(match_list("gat", "g?t"));
    }
}
