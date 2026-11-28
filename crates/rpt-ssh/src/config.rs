// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The part of `~/.ssh/config` RepoTailor reads: `Host`, `HostName`, `User`, `Port`,
//! `IdentityFile`. As in OpenSSH (ssh_config(5)): keywords are case-insensitive, `Keyword value`
//! or `Keyword=value`, the first value obtained for a keyword wins (`IdentityFile` collects
//! every value), `Host` patterns match the name as given (the alias), with `*`, `?` and `!`.
//! A `Match` block is not evaluated and never applies.

use std::path::{Path, PathBuf};

/// What the configuration says for one host name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostConfig {
    /// The real host to connect to (`HostName`, `%h` expanded); the name itself without one.
    pub host_name: String,
    pub user: Option<String>,
    pub port: Option<u16>,
    /// `IdentityFile` values in order, `~`, `%d`, `%u`, `%h`, `%r` and `%%` expanded.
    pub identity_files: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Block {
    /// Before the first `Host`: applies to every host.
    Global,
    Host(Vec<String>),
    /// `Match …`: not evaluated, never applies.
    Match,
}

#[derive(Debug, Clone, Default)]
pub struct SshConfig {
    /// `(block, keyword in lower case, value)` in file order.
    lines: Vec<(usize, String, String)>,
    blocks: Vec<Block>,
}

/// Splits a line into keyword and arguments (quotes group, `=` may separate the keyword).
fn split(line: &str) -> Option<(String, Vec<String>)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let end = line
        .find(|c: char| c.is_whitespace() || c == '=')
        .unwrap_or(line.len());
    let keyword = line[..end].to_ascii_lowercase();
    let mut rest = line[end..].trim_start();
    if let Some(r) = rest.strip_prefix('=') {
        rest = r.trim_start();
    }
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in rest.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    args.push(std::mem::take(&mut current));
                    any = false;
                }
            }
            '#' if !quoted && !any => break,
            c => {
                current.push(c);
                any = true;
            }
        }
    }
    if any {
        args.push(current);
    }
    Some((keyword, args))
}

/// `*` and `?` wildcards, case-insensitive (host names).
fn wildcard(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// A pattern list (`Host a b !c`): some positive pattern matches and no negated one.
pub(crate) fn matches_patterns<'a>(
    patterns: impl IntoIterator<Item = &'a str>,
    host: &str,
) -> bool {
    let mut matched = false;
    for pattern in patterns {
        if let Some(negated) = pattern.strip_prefix('!') {
            if wildcard(negated, host) {
                return false;
            }
        } else if wildcard(pattern, host) {
            matched = true;
        }
    }
    matched
}

impl SshConfig {
    pub fn parse(text: &str) -> Self {
        let mut config = Self {
            lines: Vec::new(),
            blocks: vec![Block::Global],
        };
        for line in text.lines() {
            let Some((keyword, args)) = split(line) else {
                continue;
            };
            match keyword.as_str() {
                "host" => config.blocks.push(Block::Host(args)),
                "match" => config.blocks.push(Block::Match),
                _ => {
                    if let Some(value) = args.into_iter().next() {
                        config.lines.push((config.blocks.len() - 1, keyword, value));
                    }
                }
            }
        }
        config
    }

    /// `path`; a missing or unreadable file is an empty configuration.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    fn applies(&self, block: usize, host: &str) -> bool {
        match &self.blocks[block] {
            Block::Global => true,
            Block::Host(patterns) => matches_patterns(patterns.iter().map(String::as_str), host),
            Block::Match => false,
        }
    }

    /// What applies to `host` (the name in the URL). `user` is the URL's user, if any, for `%r`;
    /// `home` and `local_user` expand `~`, `%d` and `%u`.
    pub fn resolve(
        &self,
        host: &str,
        user: Option<&str>,
        home: &Path,
        local_user: &str,
    ) -> HostConfig {
        let mut out = HostConfig::default();
        let mut host_name = None;
        let mut identity = Vec::new();
        for (block, keyword, value) in &self.lines {
            if !self.applies(*block, host) {
                continue;
            }
            match keyword.as_str() {
                "hostname" if host_name.is_none() => host_name = Some(value.clone()),
                "user" if out.user.is_none() => out.user = Some(value.clone()),
                "port" if out.port.is_none() => out.port = value.parse().ok(),
                "identityfile" => identity.push(value.clone()),
                _ => {}
            }
        }
        out.host_name = host_name.map_or_else(|| host.to_owned(), |h| h.replace("%h", host));
        let remote_user = user
            .map(str::to_owned)
            .or_else(|| out.user.clone())
            .unwrap_or_else(|| local_user.to_owned());
        out.identity_files = identity
            .iter()
            .map(|v| expand(v, home, local_user, &out.host_name, &remote_user))
            .collect();
        out
    }
}

/// `~`, `%d`, `%u`, `%h`, `%r`, `%%` in a file name, relative names below `~/.ssh`… as OpenSSH:
/// relative to the home folder.
fn expand(value: &str, home: &Path, local_user: &str, host: &str, remote_user: &str) -> PathBuf {
    let mut out = String::new();
    let mut chars = value.chars().peekable();
    if let Some(rest) = value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("~\\"))
    {
        out.push_str(&home.to_string_lossy());
        out.push('/');
        chars = rest.chars().peekable();
    } else if value == "~" {
        return home.to_path_buf();
    }
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('d') => out.push_str(&home.to_string_lossy()),
            Some('u') => out.push_str(local_user),
            Some('h') => out.push_str(host),
            Some('r') => out.push_str(remote_user),
            Some('%') => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    let path = PathBuf::from(out);
    if path.is_absolute() {
        path
    } else {
        home.join(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards_and_negation() {
        assert!(wildcard("*.example.com", "git.example.com"));
        assert!(!wildcard("*.example.com", "example.com"));
        assert!(wildcard("h?st", "HOST"));
        assert!(matches_patterns(["*", "!secret"], "open"));
        assert!(!matches_patterns(["*", "!secret"], "secret"));
        assert!(!matches_patterns(["!secret"], "open"));
    }

    #[test]
    fn splits_like_openssh() {
        assert_eq!(
            split("  IdentityFile=\"~/my keys/id\" # c"),
            Some(("identityfile".into(), vec!["~/my keys/id".into()]))
        );
        assert_eq!(split("# only a comment"), None);
        assert_eq!(
            split("Host a b"),
            Some(("host".into(), vec!["a".into(), "b".into()]))
        );
    }
}
