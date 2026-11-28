// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Where the LFS objects of a remote live (git-lfs "server discovery"): `lfs.url`, then
//! `remote.<name>.lfsurl` (Git configuration, then `.lfsconfig`), else derived from the remote's
//! URL: `https://host/path.git/info/lfs`, also for SSH remotes (which first ask the server with
//! `git-lfs-authenticate`). A remote on this machine keeps its objects in its own
//! `lfs/objects` (git-lfs' standalone file transfer).

use std::path::{Path, PathBuf};

use crate::AppError;

/// An SSH remote: `git-lfs-authenticate <path> <operation>` runs there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshAuth {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    Http {
        /// The batch API's base (`…/info/lfs`), without credentials.
        url: String,
        /// `host` or `host:port`: the key of the stored credentials (as for HTTPS Git).
        host: String,
        https: bool,
        loopback: bool,
        ssh: Option<SshAuth>,
    },
    /// The common Git dir of a repository on this machine.
    Local(PathBuf),
}

impl Endpoint {
    /// What the LFS view shows: never a user name or password.
    pub fn shown(&self) -> String {
        match self {
            Self::Http { url, .. } => url.clone(),
            Self::Local(dir) => dir.display().to_string(),
        }
    }
}

/// The remote LFS talks to: `branch.<current>.remote`, else `origin`.
pub fn default_remote(config: &gix::config::Snapshot<'_>, branch: Option<&str>) -> String {
    branch
        .and_then(|b| config.string(format!("branch.{b}.remote").as_str()))
        .map(|v| v.to_string())
        .unwrap_or_else(|| "origin".to_owned())
}

/// The endpoint of `remote` in the repository at `workdir`; `None` without one.
pub fn discover(workdir: &Path, remote: Option<&str>) -> Result<Option<Endpoint>, AppError> {
    let repo = gix::open(workdir).map_err(|e| AppError::Git {
        message: format!("cannot open the Git repository: {e}"),
    })?;
    let config = repo.config_snapshot();
    let branch = repo
        .head_name()
        .ok()
        .flatten()
        .map(|n| n.shorten().to_string());
    let remote = remote
        .map(str::to_owned)
        .unwrap_or_else(|| default_remote(&config, branch.as_deref()));
    let lfsconfig = std::fs::read_to_string(workdir.join(".lfsconfig")).unwrap_or_default();
    let configured = config
        .string("lfs.url")
        .map(|v| v.to_string())
        .or_else(|| {
            config
                .string(format!("remote.{remote}.lfsurl").as_str())
                .map(|v| v.to_string())
        })
        .or_else(|| ini_value(&lfsconfig, "lfs", None, "url"))
        .or_else(|| ini_value(&lfsconfig, "remote", Some(&remote), "lfsurl"));
    if let Some(url) = configured {
        return Ok(Some(from_url(&url, workdir, true)?));
    }
    let Some(url) = config
        .string(format!("remote.{remote}.url").as_str())
        .map(|v| v.to_string())
    else {
        return Ok(None);
    };
    Ok(Some(from_url(&url, workdir, false)?))
}

/// The endpoint for a remote URL (`lfs` = the URL already is the LFS endpoint).
pub fn from_url(url: &str, workdir: &Path, lfs: bool) -> Result<Endpoint, AppError> {
    let url = url.trim();
    if let Some(rest) = url
        .strip_prefix("https://")
        .map(|r| (r, true))
        .or_else(|| url.strip_prefix("http://").map(|r| (r, false)))
    {
        let (rest, https) = rest;
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = authority.rsplit('@').next().unwrap_or(authority).to_owned();
        let path = path.trim_end_matches('/');
        let base = format!("{}://{host}/{path}", if https { "https" } else { "http" });
        let url = if lfs {
            base.trim_end_matches('/').to_owned()
        } else if path.ends_with(".git") {
            format!("{base}/info/lfs")
        } else {
            format!("{base}.git/info/lfs")
        };
        return Ok(http(url, host, https, None));
    }
    if let Some(rest) = url.strip_prefix("ssh://") {
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (user, hostport) = match authority.rsplit_once('@') {
            Some((u, h)) => (Some(u.to_owned()), h),
            None => (None, authority),
        };
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) if p.bytes().all(|b| b.is_ascii_digit()) => (h, p.parse().ok()),
            _ => (hostport, None),
        };
        return Ok(ssh(user, host, port, &format!("/{path}")));
    }
    if url.starts_with("file://") || Path::new(url).is_absolute() || !url.contains(':') {
        let path = url.strip_prefix("file://").unwrap_or(url);
        let path = workdir.join(path);
        let dot_git = path.join(".git");
        return Ok(Endpoint::Local(if dot_git.is_dir() {
            dot_git
        } else {
            path
        }));
    }
    // scp form: [user@]host:path
    let (authority, path) = url
        .split_once(':')
        .ok_or_else(|| AppError::invalid(format!("cannot read {url:?} as a remote")))?;
    let (user, host) = match authority.rsplit_once('@') {
        Some((u, h)) => (Some(u.to_owned()), h),
        None => (None, authority),
    };
    Ok(ssh(user, host, None, path))
}

fn ssh(user: Option<String>, host: &str, port: Option<u16>, path: &str) -> Endpoint {
    let trimmed = path.trim_start_matches('/').trim_end_matches('/');
    let url = if trimmed.ends_with(".git") {
        format!("https://{host}/{trimmed}/info/lfs")
    } else {
        format!("https://{host}/{trimmed}.git/info/lfs")
    };
    http(
        url,
        host.to_owned(),
        true,
        Some(SshAuth {
            user,
            host: host.to_owned(),
            port,
            path: path.to_owned(),
        }),
    )
}

fn http(url: String, host: String, https: bool, ssh: Option<SshAuth>) -> Endpoint {
    let bare = host
        .rsplit_once(':')
        .filter(|(_, p)| p.bytes().all(|b| b.is_ascii_digit()))
        .map_or(host.as_str(), |(h, _)| h)
        .trim_start_matches('[')
        .trim_end_matches(']');
    let loopback = bare.eq_ignore_ascii_case("localhost")
        || bare
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    Endpoint::Http {
        url,
        host,
        https,
        loopback,
        ssh,
    }
}

/// A value of a Git-config-style file (`.lfsconfig`), only plain `key = value` lines.
fn ini_value(text: &str, section: &str, sub: Option<&str>, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if let Some(head) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let (name, subsection) = match head.split_once(' ') {
                Some((n, s)) => (n, Some(s.trim().trim_matches('"'))),
                None => (head, None),
            };
            inside = name.eq_ignore_ascii_case(section) && subsection == sub;
            continue;
        }
        if inside
            && let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            return Some(v.trim().trim_matches('"').to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url_of(remote: &str) -> String {
        match from_url(remote, Path::new("/w"), false).unwrap() {
            Endpoint::Http { url, .. } => url,
            Endpoint::Local(p) => p.display().to_string(),
        }
    }

    #[test]
    fn endpoints_follow_git_lfs_server_discovery() {
        assert_eq!(
            url_of("https://github.com/o/r.git"),
            "https://github.com/o/r.git/info/lfs"
        );
        assert_eq!(
            url_of("https://user@github.com/o/r"),
            "https://github.com/o/r.git/info/lfs"
        );
        assert_eq!(
            url_of("git@github.com:o/r.git"),
            "https://github.com/o/r.git/info/lfs"
        );
        assert_eq!(
            url_of("ssh://git@example.com:2222/o/r"),
            "https://example.com/o/r.git/info/lfs"
        );
        assert_eq!(url_of("/srv/remote.git"), "/srv/remote.git");
        match from_url("http://127.0.0.1:8080/lfs", Path::new("/w"), true).unwrap() {
            Endpoint::Http {
                url,
                host,
                loopback,
                https,
                ssh,
            } => {
                assert_eq!(url, "http://127.0.0.1:8080/lfs");
                assert_eq!(host, "127.0.0.1:8080");
                assert!(loopback && !https && ssh.is_none());
            }
            other => panic!("{other:?}"),
        }
        match from_url("git@example.com:o/r.git", Path::new("/w"), false).unwrap() {
            Endpoint::Http { ssh: Some(s), .. } => {
                assert_eq!(s.user.as_deref(), Some("git"));
                assert_eq!(s.path, "o/r.git");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn lfsconfig_values() {
        let text =
            "[lfs]\n\turl = https://lfs.example.com/x\n[remote \"origin\"]\n\tlfsurl = https://o\n";
        assert_eq!(
            ini_value(text, "lfs", None, "url").as_deref(),
            Some("https://lfs.example.com/x")
        );
        assert_eq!(
            ini_value(text, "remote", Some("origin"), "lfsurl").as_deref(),
            Some("https://o")
        );
    }
}
