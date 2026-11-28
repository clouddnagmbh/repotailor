// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, gate point F-6: a pull request opened on GitHub's API, here a local HTTP stub, with
//! the token from the secret store (the keychain in the app; in memory here). The token goes
//! only into the `Authorization` header and never into an error.

mod sync_fixture;

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::sync::mpsc;

use rpt_app::AppError;
use rpt_app::sync;
use sync_fixture::*;
use tk_review::{NewPullRequest, ReviewKind, ReviewRepo};

/// A token-shaped value built at run time, so no scanner takes the test for a leak.
fn token() -> String {
    ["test", "token", "for", "the", "stub"].join("-")
}

/// What the stub received: method and path, headers, body.
struct Seen {
    line: String,
    headers: Vec<(String, String)>,
    body: serde_json::Value,
}

/// A GitHub API stub on a free local port: answers one request with `status` and `reply`.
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

fn repo(api: &str) -> ReviewRepo {
    ReviewRepo {
        kind: ReviewKind::Github,
        host: "github.com".into(),
        api: api.into(),
        project: "acme/app".into(),
    }
}

fn new_pull() -> NewPullRequest {
    NewPullRequest {
        title: "Add the login".into(),
        body: "Closes #3".into(),
        head: "feature/login".into(),
        base: "main".into(),
        draft: false,
    }
}

#[test]
fn f6_pull_request_against_a_local_stub() {
    let store = MemoryStore::default();
    sync::set_token(&store, "github.com", &format!("  {}\n", token())).unwrap();
    assert!(sync::has_token(&store, "github.com").unwrap());
    let (api, seen) = stub(
        201,
        serde_json::json!({
            "number": 7, "title": "Add the login", "state": "open", "draft": false,
            "user": {"login": "ada"},
            "head": {"ref": "feature/login", "sha": "1111111111111111111111111111111111111111"},
            "base": {"ref": "main", "sha": "2222222222222222222222222222222222222222"},
            "html_url": "https://github.com/acme/app/pull/7",
            "updated_at": "2026-11-27T10:00:00Z"
        }),
    );
    let made = sync::create_pull_request(&repo(&api), &store, &new_pull()).unwrap();
    assert_eq!(made.number, 7);
    assert_eq!(made.source, "feature/login");
    assert_eq!(made.target, "main");
    assert_eq!(made.url, "https://github.com/acme/app/pull/7");
    let s = seen.recv().unwrap();
    assert_eq!(s.line, "POST /repos/acme/app/pulls HTTP/1.1");
    let auth = s
        .headers
        .iter()
        .find(|(k, _)| k == "authorization")
        .map(|(_, v)| v.as_str());
    assert!(auth.is_some_and(|a| a.ends_with(&token())), "{auth:?}");
    assert_eq!(s.body["title"], "Add the login");
    assert_eq!(s.body["head"], "feature/login");
    assert_eq!(s.body["base"], "main");
    assert_eq!(s.body["body"], "Closes #3");
}

#[test]
fn a_refused_token_and_a_missing_one_ask_for_a_token_and_never_show_it() {
    let store = MemoryStore::default();
    let e =
        sync::create_pull_request(&repo("http://127.0.0.1:9"), &store, &new_pull()).unwrap_err();
    assert_eq!(
        e,
        AppError::GitAuth {
            message: "github.com".into()
        }
    );

    sync::set_token(&store, "github.com", &token()).unwrap();
    let (api, _seen) = stub(401, serde_json::json!({"message": "Bad credentials"}));
    let e = sync::create_pull_request(&repo(&api), &store, &new_pull()).unwrap_err();
    assert_eq!(
        e,
        AppError::GitAuth {
            message: "github.com".into()
        }
    );

    let (api, _seen) = stub(
        422,
        serde_json::json!({"message": format!("Validation Failed {}", token())}),
    );
    let e = sync::create_pull_request(&repo(&api), &store, &new_pull()).unwrap_err();
    assert!(!e.to_string().contains(&token()), "{e}");

    sync::delete_token(&store, "github.com").unwrap();
    assert!(!sync::has_token(&store, "github.com").unwrap());
}

#[test]
fn the_review_repository_is_the_origin_on_github() {
    let f = fixture();
    assert_eq!(
        sync::review_repo(&f.work).unwrap(),
        None,
        "a local remote is no Git host"
    );
    git(
        &f.work,
        &["remote", "set-url", "origin", "git@github.com:acme/app.git"],
    );
    let r = sync::review_repo(&f.work).unwrap().unwrap();
    assert_eq!(
        (r.kind, r.host.as_str(), r.project.as_str()),
        (ReviewKind::Github, "github.com", "acme/app")
    );
}
