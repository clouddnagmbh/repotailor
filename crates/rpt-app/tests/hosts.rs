// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, gate point H-3: the host list in `<config>/hosts.json` (version 1, atomic, a damaged or
//! newer file is never overwritten, no token in it) and a pull request on every kind of host
//! through the review seams of `rpt_app::sync`, against a local stub. H-2 (every provider call)
//! is tested in `rpt-hosts`.

mod sync_fixture;

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, mpsc};

use rpt_app::AppError;
use rpt_app::hosts::{self, FileHosts, HostConfig, HostKind, HostService};
use rpt_app::sync;
use sync_fixture::*;
use tk_review::{NewPullRequest, ReviewKind};

fn token() -> String {
    ["hosts", "gate", "token", "value"].join("-")
}

fn entry(host: &str, kind: HostKind, api: &str) -> HostConfig {
    HostConfig {
        host: host.into(),
        kind,
        api: api.into(),
    }
}

fn service(dir: &std::path::Path) -> (FileHosts, Arc<MemoryStore>) {
    let store = Arc::new(MemoryStore::default());
    (FileHosts::new(dir, store.clone()), store)
}

#[test]
fn h3_host_list_in_config_hosts_json() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("hosts.json");
    let (svc, store) = service(tmp.path());

    // Missing is empty.
    assert!(svc.list().unwrap().is_empty());

    // Saving adds, a second save of the same host replaces it; the host name is normalised.
    svc.save(&entry(
        "Git.Corp.Example",
        HostKind::Gitea,
        "https://git.corp.example/api/v1/",
    ))
    .unwrap();
    let list = svc
        .save(&entry(
            "bb.corp.example",
            HostKind::Bitbucket,
            "https://bb.corp.example/rest/api/1.0",
        ))
        .unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].host, "git.corp.example");
    assert_eq!(list[0].api, "https://git.corp.example/api/v1");
    let list = svc
        .save(&entry(
            "git.corp.example",
            HostKind::Gitea,
            "https://git.corp.example/api/v1",
        ))
        .unwrap();
    assert_eq!(list.len(), 2);

    // The file is version 1, holds no secret, and no temporary file is left behind.
    sync::set_token(store.as_ref(), "git.corp.example", &token()).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["version"], 1);
    assert_eq!(json["hosts"].as_array().unwrap().len(), 2);
    assert!(!text.contains(&token()));
    assert!(!tmp.path().join("hosts.json.tmp").exists());
    assert!(tmp.path().join("hosts.json.bak").exists());

    // Invalid entries are refused and change nothing.
    for bad in [
        entry("", HostKind::Gitea, "https://x.example/api/v1"),
        entry("a b", HostKind::Gitea, "https://x.example/api/v1"),
        entry("x.example", HostKind::Gitea, "ftp://x.example"),
    ] {
        assert!(matches!(svc.save(&bad), Err(AppError::Invalid { .. })));
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);

    // Remove.
    let list = svc.remove("BB.corp.example").unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(svc.remove("unknown.example").unwrap().len(), 1);
}

#[test]
fn h3_a_damaged_or_newer_file_is_never_overwritten() {
    for content in [
        "{ not json".to_owned(),
        r#"{"version": 2, "hosts": []}"#.to_owned(),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("hosts.json");
        std::fs::write(&file, &content).unwrap();
        let (svc, _) = service(tmp.path());
        assert!(svc.list().is_err());
        let e = svc
            .save(&entry(
                "x.example",
                HostKind::Gitea,
                "https://x.example/api/v1",
            ))
            .unwrap_err();
        assert!(matches!(e, AppError::Invalid { .. }), "{e:?}");
        assert!(svc.remove("x.example").is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), content);
        assert!(!tmp.path().join("hosts.json.bak").exists());
    }
}

#[test]
fn h3_detect_reads_the_public_hosts_the_list_and_the_remote_of_the_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let (svc, store) = service(tmp.path());
    let repo = tmp.path().join("work");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);

    // No origin: nothing.
    assert_eq!(svc.detect(&repo).unwrap(), None);

    for (url, kind, host, project) in [
        (
            "git@bitbucket.org:acme/app.git",
            HostKind::Bitbucket,
            "bitbucket.org",
            "acme/app",
        ),
        (
            "https://dev.azure.com/acme/shop/_git/api",
            HostKind::Azure,
            "dev.azure.com",
            "acme/shop/api",
        ),
        (
            "git@ssh.dev.azure.com:v3/acme/shop/api",
            HostKind::Azure,
            "dev.azure.com",
            "acme/shop/api",
        ),
        (
            "https://codeberg.org/acme/app.git",
            HostKind::Gitea,
            "codeberg.org",
            "acme/app",
        ),
    ] {
        let _ = std::process::Command::new("git")
            .args(["remote", "remove", "origin"])
            .current_dir(&repo)
            .output();
        git(&repo, &["remote", "add", "origin", url]);
        let found = svc
            .detect(&repo)
            .unwrap()
            .unwrap_or_else(|| panic!("{url}"));
        assert_eq!(
            (found.kind, found.host.as_str(), found.project.as_str()),
            (kind, host, project),
            "{url}"
        );
        assert!(!found.has_token);
    }

    // A custom host only after it was listed; the token of its host shows.
    let _ = std::process::Command::new("git")
        .args(["remote", "remove", "origin"])
        .current_dir(&repo)
        .output();
    git(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://git.corp.example/acme/app.git",
        ],
    );
    assert_eq!(svc.detect(&repo).unwrap(), None);
    svc.save(&entry(
        "git.corp.example",
        HostKind::Gitea,
        "https://git.corp.example/api/v1",
    ))
    .unwrap();
    sync::set_token(store.as_ref(), "git.corp.example", &token()).unwrap();
    let found = svc.detect(&repo).unwrap().unwrap();
    assert_eq!(found.kind, HostKind::Gitea);
    assert_eq!(found.api, "https://git.corp.example/api/v1");
    assert!(found.has_token);

    // The seam of `sync::review_repo` reads the same file.
    hosts::set_config_dir(Some(tmp.path().to_path_buf()));
    let repo_info = sync::review_repo(&repo).unwrap().unwrap();
    assert_eq!(repo_info.kind, ReviewKind::Gitea);
    hosts::set_config_dir(None);
    assert!(sync::review_repo(&repo).unwrap().is_none());
}

// ----------------------------------------------------------------- a pull request on each host

struct Seen {
    line: String,
    headers: Vec<(String, String)>,
    body: serde_json::Value,
}

/// A stub that answers one request with `status` and `reply`.
fn stub(status: u16, reply: serde_json::Value) -> (String, mpsc::Receiver<Seen>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (conn, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(conn.try_clone().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let mut headers = Vec::new();
        loop {
            let mut h = String::new();
            reader.read_line(&mut h).unwrap();
            let h = h.trim_end().to_owned();
            if h.is_empty() {
                break;
            }
            let (k, v) = h.split_once(':').unwrap();
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_owned()));
        }
        let len: usize = headers
            .iter()
            .find(|(k, _)| k == "content-length")
            .map(|(_, v)| v.parse().unwrap())
            .unwrap_or(0);
        let mut body = vec![0; len];
        reader.read_exact(&mut body).unwrap();
        let text = reply.to_string();
        let mut out = conn;
        write!(
            out,
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
            text.len()
        )
        .unwrap();
        tx.send(Seen {
            line: line.trim().to_owned(),
            headers,
            body: serde_json::from_slice(&body).unwrap_or_default(),
        })
        .unwrap();
    });
    (format!("http://127.0.0.1:{port}"), rx)
}

fn new_pull() -> NewPullRequest {
    NewPullRequest {
        title: "Add the login".into(),
        body: "Closes the ticket".into(),
        head: "feature/login".into(),
        base: "main".into(),
        draft: false,
    }
}

fn sha(c: char) -> String {
    c.to_string().repeat(40)
}

/// Lists `host` with `api`, detects `remote` through the list and opens a pull request there.
fn create_on(
    kind: HostKind,
    host: &str,
    api: &str,
    remote: &str,
    status: u16,
    reply: serde_json::Value,
) -> (
    Result<tk_review::PullRequest, AppError>,
    Option<Seen>,
    String,
) {
    let list = [entry(host, kind, api)];
    let repo = hosts::detect_with(remote, &list).unwrap_or_else(|| panic!("{remote}"));
    let store = MemoryStore::default();
    sync::set_token(&store, &repo.host, &token()).unwrap();
    let (stub_api, seen) = stub(status, reply);
    // Point the listed host at the stub: the stub plays the host's API.
    let path = api
        .split_once("://")
        .and_then(|(_, r)| r.split_once('/'))
        .map_or("", |(_, p)| p);
    let repo = tk_review::ReviewRepo {
        api: format!("{stub_api}/{path}")
            .trim_end_matches('/')
            .to_owned(),
        ..repo
    };
    let made = sync::create_pull_request(&repo, &store, &new_pull());
    (made, seen.try_recv().ok(), repo.project)
}

fn auth(s: &Seen) -> &str {
    s.headers
        .iter()
        .find(|(k, _)| k == "authorization")
        .map(|(_, v)| v.as_str())
        .unwrap_or_default()
}

#[test]
fn h3_a_pull_request_on_gitea() {
    let (made, seen, _) = create_on(
        HostKind::Gitea,
        "git.corp.example",
        "https://git.corp.example/api/v1",
        "https://git.corp.example/acme/app.git",
        201,
        serde_json::json!({"number": 8, "title": "Add the login", "state": "open", "user": {"login": "ada"},
            "head": {"ref": "feature/login", "sha": sha('1')}, "base": {"ref": "main", "sha": sha('2')},
            "html_url": "https://git.corp.example/acme/app/pulls/8", "updated_at": "2026-11-27T10:00:00Z"}),
    );
    let made = made.unwrap();
    assert_eq!(
        (made.number, made.url.as_str()),
        (8, "https://git.corp.example/acme/app/pulls/8")
    );
    let s = seen.unwrap();
    assert_eq!(s.line, "POST /api/v1/repos/acme/app/pulls HTTP/1.1");
    assert_eq!(auth(&s), format!("token {}", token()));
    assert_eq!(s.body["head"], "feature/login");
}

#[test]
fn h3_a_pull_request_on_bitbucket_cloud_and_data_center() {
    let cloud = serde_json::json!({"id": 5, "title": "Add the login", "state": "OPEN",
        "author": {"display_name": "Ada"},
        "source": {"branch": {"name": "feature/login"}, "commit": {"hash": sha('1')}},
        "destination": {"branch": {"name": "main"}, "commit": {"hash": sha('2')}},
        "links": {"html": {"href": "https://bitbucket.org/acme/app/pull-requests/5"}},
        "updated_on": "2026-11-27T10:00:00+00:00"});
    // bitbucket.org is public; its API base is the stub's.
    let repo = hosts::detect("https://bitbucket.org/acme/app.git").unwrap();
    assert_eq!(repo.api, "https://api.bitbucket.org/2.0");
    let (made, seen, _) = create_on(
        HostKind::Bitbucket,
        "bitbucket.org",
        "https://api.bitbucket.org/2.0",
        "https://bitbucket.org/acme/app.git",
        201,
        cloud,
    );
    assert_eq!(made.unwrap().number, 5);
    let s = seen.unwrap();
    assert_eq!(
        s.line,
        "POST /2.0/repositories/acme/app/pullrequests HTTP/1.1"
    );
    assert_eq!(auth(&s), format!("Bearer {}", token()));
    assert_eq!(s.body["source"]["branch"]["name"], "feature/login");

    let server = serde_json::json!({"id": 6, "title": "Add the login", "state": "OPEN",
        "author": {"user": {"displayName": "Ada"}},
        "fromRef": {"displayId": "feature/login", "latestCommit": sha('1')},
        "toRef": {"displayId": "main", "latestCommit": sha('2')},
        "links": {"self": [{"href": "https://bb.corp.example/projects/PROJ/repos/app/pull-requests/6"}]},
        "updatedDate": 1_795_770_000_000_i64});
    let (made, seen, project) = create_on(
        HostKind::Bitbucket,
        "bb.corp.example",
        "https://bb.corp.example/rest/api/1.0",
        "https://bb.corp.example/scm/PROJ/app.git",
        201,
        server,
    );
    assert_eq!(project, "PROJ/app");
    assert_eq!(made.unwrap().number, 6);
    let s = seen.unwrap();
    assert_eq!(
        s.line,
        "POST /rest/api/1.0/projects/PROJ/repos/app/pull-requests HTTP/1.1"
    );
    assert_eq!(s.body["fromRef"]["repository"]["project"]["key"], "PROJ");
}

#[test]
fn h3_a_pull_request_on_azure_devops_server() {
    let (made, seen, project) = create_on(
        HostKind::Azure,
        "tfs.corp.example",
        "https://tfs.corp.example/tfs/Main",
        "https://tfs.corp.example/tfs/Main/shop/_git/api",
        201,
        serde_json::json!({"pullRequestId": 13, "title": "Add the login", "status": "active",
            "createdBy": {"displayName": "Ada"},
            "sourceRefName": "refs/heads/feature/login", "targetRefName": "refs/heads/main",
            "lastMergeSourceCommit": {"commitId": sha('1')}, "lastMergeTargetCommit": {"commitId": sha('2')},
            "creationDate": "2026-11-27T10:00:00Z"}),
    );
    assert_eq!(project, "Main/shop/api");
    assert_eq!(made.unwrap().number, 13);
    let s = seen.unwrap();
    assert_eq!(
        s.line,
        "POST /tfs/Main/shop/_apis/git/repositories/api/pullrequests?api-version=6.0 HTTP/1.1"
    );
    assert!(auth(&s).starts_with("Basic "));
    assert!(!auth(&s).contains(&token()));
    assert_eq!(s.body["sourceRefName"], "refs/heads/feature/login");
}

#[test]
fn h3_a_refused_token_asks_for_a_token_and_never_shows_it() {
    let (made, _, _) = create_on(
        HostKind::Gitea,
        "git.corp.example",
        "https://git.corp.example/api/v1",
        "https://git.corp.example/acme/app.git",
        401,
        serde_json::json!({"message": format!("bad token {}", token())}),
    );
    let e = made.unwrap_err();
    assert_eq!(
        e,
        AppError::GitAuth {
            message: "git.corp.example".into()
        }
    );
    let (made, _, _) = create_on(
        HostKind::Gitea,
        "git.corp.example",
        "https://git.corp.example/api/v1",
        "https://git.corp.example/acme/app.git",
        422,
        serde_json::json!({"message": format!("Validation Failed {}", token())}),
    );
    assert!(!made.unwrap_err().to_string().contains(&token()));
}
