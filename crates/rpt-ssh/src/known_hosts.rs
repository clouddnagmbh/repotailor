// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! `~/.ssh/known_hosts` in OpenSSH's format (sshd(8), "SSH_KNOWN_HOSTS FILE FORMAT"): host
//! patterns (comma-separated, `*`, `?`, `!`, `[host]:port` for other ports than 22, or a hashed
//! `|1|salt|hmac`), key type, base64 key, comment; markers `@revoked` (never trusted) and
//! `@cert-authority` (certificates are not supported, so those lines are skipped).
//!
//! RepoTailor adds plain lines (`ssh-keygen -F host` finds them) and never changes or removes a
//! line without keeping it in the trash folder first.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use rpt_app::AppError;
use rpt_app::ssh::KnownHost;
use russh::keys::PublicKey;

use crate::config::matches_patterns;
use crate::keys::fingerprint;

/// The name a host has in `known_hosts`: `host`, or `[host]:port` when the port is not 22.
pub fn host_key_name(host: &str, port: u16) -> String {
    if port == 22 {
        host.to_owned()
    } else {
        format!("[{host}]:{port}")
    }
}

/// What `known_hosts` says about a host's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostCheck {
    Known,
    /// First contact (keys of other types may be known: OpenSSH asks then too).
    Unknown,
    /// Known with another key of the same type: `previous` is its fingerprint.
    Changed {
        previous: String,
    },
    /// The key is marked `@revoked`.
    Revoked,
}

#[derive(Debug, Clone)]
struct Line {
    marker: Option<String>,
    hosts: String,
    key_type: String,
    key: String,
}

fn parse_line(line: &str) -> Option<Line> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut parts = line.split_whitespace();
    let mut first = parts.next()?;
    let marker = if first.starts_with('@') {
        let m = first.to_owned();
        first = parts.next()?;
        Some(m)
    } else {
        None
    };
    Some(Line {
        marker,
        hosts: first.to_owned(),
        key_type: parts.next()?.to_owned(),
        key: parts.next()?.to_owned(),
    })
}

/// A hashed entry `|1|salt|hash` names `name` when HMAC-SHA1(salt, name) is the hash.
fn hashed_matches(entry: &str, name: &str) -> bool {
    let Some(rest) = entry.strip_prefix("|1|") else {
        return false;
    };
    let Some((salt, hash)) = rest.split_once('|') else {
        return false;
    };
    let (Ok(salt), Ok(hash)) = (STANDARD.decode(salt), STANDARD.decode(hash)) else {
        return false;
    };
    let Ok(mut mac) = Hmac::<sha1::Sha1>::new_from_slice(&salt) else {
        return false;
    };
    mac.update(name.as_bytes());
    mac.verify_slice(&hash).is_ok()
}

impl Line {
    fn names(&self, name: &str) -> bool {
        if self.hosts.starts_with('|') {
            hashed_matches(&self.hosts, name)
        } else {
            matches_patterns(self.hosts.split(','), name)
        }
    }

    fn public_key(&self) -> Option<PublicKey> {
        PublicKey::from_openssh(&format!("{} {}", self.key_type, self.key)).ok()
    }
}

/// The `known_hosts` file.
#[derive(Debug, Clone)]
pub struct KnownHosts {
    path: PathBuf,
}

impl KnownHosts {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn text(&self) -> Result<String, AppError> {
        match std::fs::read_to_string(&self.path) {
            Ok(t) => Ok(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(AppError::from(e)),
        }
    }

    /// What the file says about `key` of `host` on `port`.
    pub fn check(&self, host: &str, port: u16, key: &PublicKey) -> Result<HostCheck, AppError> {
        let name = host_key_name(host, port);
        let mut known = false;
        let mut previous = None;
        for line in self.text()?.lines().filter_map(parse_line) {
            if !line.names(&name) {
                continue;
            }
            let Some(public) = line.public_key() else {
                continue;
            };
            let same = public.key_data() == key.key_data();
            match line.marker.as_deref() {
                Some("@revoked") if same => return Ok(HostCheck::Revoked),
                Some(_) => continue,
                None if same => known = true,
                None if public.algorithm() == key.algorithm() => {
                    previous.get_or_insert_with(|| fingerprint(&public));
                }
                None => {}
            }
        }
        Ok(match (known, previous) {
            (true, _) => HostCheck::Known,
            (false, Some(previous)) => HostCheck::Changed { previous },
            (false, None) => HostCheck::Unknown,
        })
    }

    /// Adds a plain line for `host` on `port` (the folder and file are created if needed).
    pub fn add(&self, host: &str, port: u16, key: &PublicKey) -> Result<(), AppError> {
        let line = format!(
            "{} {}\n",
            host_key_name(host, port),
            key.to_openssh()
                .map_err(|e| AppError::invalid(format!("cannot write the host key: {e}")))?
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" ")
        );
        if let Some(dir) = self.path.parent() {
            crate::keys::create_ssh_dir(dir)?;
        }
        let existing = self.text()?;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        if !existing.is_empty() && !existing.ends_with('\n') {
            file.write_all(b"\n")?;
        }
        file.write_all(line.as_bytes())?;
        file.sync_all()?;
        Ok(())
    }

    /// One entry per key line (marker lines and unreadable lines are left out).
    pub fn list(&self) -> Result<Vec<KnownHost>, AppError> {
        Ok(self
            .text()?
            .lines()
            .filter_map(parse_line)
            .filter(|l| l.marker.is_none())
            .filter_map(|l| {
                let public = l.public_key()?;
                Some(KnownHost {
                    hashed: l.hosts.starts_with('|'),
                    host: l.hosts.clone(),
                    key_type: l.key_type.clone(),
                    fingerprint: fingerprint(&public),
                })
            })
            .collect())
    }

    /// Removes every line that names `host` (`host`, `[host]:port`, or an entry exactly as
    /// [`list`](Self::list) shows it); returns the removed lines, the rest of the file is kept
    /// byte for byte. `keep` gets the lines before the file changes (the trash folder); the file
    /// is replaced atomically.
    pub fn remove(
        &self,
        host: &str,
        keep: impl FnOnce(&[String]) -> Result<(), AppError>,
    ) -> Result<Vec<String>, AppError> {
        let text = self.text()?;
        let mut kept = String::with_capacity(text.len());
        let mut removed = Vec::new();
        for raw in text.split_inclusive('\n') {
            let hit = parse_line(raw).is_some_and(|l| l.hosts == host || l.names(host));
            if hit {
                removed.push(raw.trim_end_matches(['\r', '\n']).to_owned());
            } else {
                kept.push_str(raw);
            }
        }
        if removed.is_empty() {
            return Err(AppError::not_found(format!(
                "{host} is not in {}",
                self.path.display()
            )));
        }
        keep(&removed)?;
        crate::trash::write_atomic(&self.path, kept.as_bytes())?;
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashed_entries_match_their_name() {
        // `ssh-keygen -H` of `github.com` with a fixed salt.
        let salt = [7u8; 20];
        let mut mac = Hmac::<sha1::Sha1>::new_from_slice(&salt).unwrap();
        mac.update(b"github.com");
        let entry = format!(
            "|1|{}|{}",
            STANDARD.encode(salt),
            STANDARD.encode(mac.finalize().into_bytes())
        );
        assert!(hashed_matches(&entry, "github.com"));
        assert!(!hashed_matches(&entry, "gitlab.com"));
        assert_eq!(host_key_name("h", 22), "h");
        assert_eq!(host_key_name("127.0.0.1", 2222), "[127.0.0.1]:2222");
    }
}
