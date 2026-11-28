// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 7 follow-up F2: the review methods of the Tauri backend (`review_list`, `review_open`,
//! `review_comments`, `review_ci`, `review_comment`) on the host providers, against a local HTTP
//! stub standing in for the Git host. The token comes from the secret store and goes only into the
//! `Authorization` header. Opening a pull request fetches its head into our own review ref and
//! changes nothing the user sees (no checkout, no branch, no file).

mod sync_fixture;

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use rpt_app::AppError;
use rpt_app::sync;
use serde_json::{Value, json};
use sync_fixture::*;
use tk_review::{NewReviewComment, ReviewKind, ReviewRepo};

fn token() -> String {
    ["test", "token", "for", "the", "stub"].join("-")
}

/// What the stub received.
#[derive(Clone, Debug)]
struct Seen {
    line: String,
    authorization: Option<String>,
    body: Value,
}

/// A GitHub API stub on a free local port: `routes` maps "METHOD /path-prefix" to a reply, in
/// order; unknown requests get 404. Serves until the process ends.
fn stub(routes: Vec<(&'static str, u16, Value)>) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(conn) = conn else { break };
            let mut reader = BufReader::new(conn.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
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
            let line = line.trim().to_owned();
            let key = line.rsplit_once(' ').map(|(a, _)| a).unwrap_or(&line);
            let (status, reply) = routes
                .iter()
                .find(|(prefix, _, _)| key.starts_with(prefix))
                .map(|(_, s, r)| (*s, r.clone()))
                .unwrap_or((404, json!({ "message": "Not Found" })));
            log.lock().unwrap().push(Seen {
                line,
                authorization: headers
                    .iter()
                    .find(|(k, _)| k == "authorization")
                    .map(|(_, v)| v.clone()),
                body: serde_json::from_slice(&body).unwrap_or_default(),
            });
            let text = reply.to_string();
            let mut out = conn;
            let _ = write!(
                out,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    (format!("http://127.0.0.1:{port}"), seen)
}

fn repo(api: &str) -> ReviewRepo {
    ReviewRepo {
        kind: ReviewKind::Github,
        host: "github.com".into(),
        api: api.into(),
        project: "acme/app".into(),
    }
}

fn pull_json(number: u64, head: &str, base: &str) -> Value {
    json!({
        "number": number, "title": format!("Pull {number}"), "state": "open", "draft": false,
        "user": {"login": "bob"},
        "head": {"ref": "feature/x", "sha": head},
        "base": {"ref": "main", "sha": base},
        "html_url": format!("https://github.com/acme/app/pull/{number}"),
        "updated_at": "2026-11-27T10:00:00Z"
    })
}

fn with_token() -> MemoryStore {
    let store = MemoryStore::default();
    sync::set_token(&store, "github.com", &token()).unwrap();
    store
}

#[test]
fn list_reads_the_open_pull_requests_with_the_token() {
    let store = with_token();
    let (api, seen) = stub(vec![(
        "GET /repos/acme/app/pulls?",
        200,
        json!([
            pull_json(7, &"a".repeat(40), &"b".repeat(40)),
            pull_json(3, &"c".repeat(40), &"b".repeat(40))
        ]),
    )]);
    let pulls = sync::review_list(&repo(&api), &store).unwrap();
    assert_eq!(pulls.iter().map(|p| p.number).collect::<Vec<_>>(), [7, 3]);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(
        seen[0]
            .line
            .starts_with("GET /repos/acme/app/pulls?state=open")
    );
    assert!(
        seen[0]
            .authorization
            .as_deref()
            .is_some_and(|a| a.ends_with(&token()))
    );
}

#[test]
fn a_missing_or_refused_token_asks_for_a_token_and_never_shows_it() {
    let empty = MemoryStore::default();
    let missing = sync::review_list(&repo("http://127.0.0.1:9"), &empty).unwrap_err();
    assert_eq!(
        missing,
        AppError::GitAuth {
            message: "github.com".into()
        }
    );

    let store = with_token();
    let (api, _) = stub(vec![(
        "GET /repos/acme/app/pulls",
        401,
        json!({ "message": "Bad credentials" }),
    )]);
    let refused = sync::review_list(&repo(&api), &store).unwrap_err();
    assert_eq!(
        refused,
        AppError::GitAuth {
            message: "github.com".into()
        }
    );
    assert!(!format!("{refused:?}").contains(&token()));
}

#[test]
fn open_fetches_the_head_into_our_review_ref_and_changes_nothing_the_user_sees() {
    let f = fixture();
    // Bob's branch is the pull request's head on the host.
    git(&f.other, &["checkout", "-q", "-b", "feature/x"]);
    write(&f.other, "src/new.txt", "new\n");
    git(&f.other, &["add", "-A"]);
    git(&f.other, &["commit", "-q", "-m", "feature"]);
    let head = git(&f.other, &["rev-parse", "HEAD"]);
    git(&f.other, &["push", "-q", "origin", "HEAD:refs/pull/7/head"]);
    // The target moved on after the branch point.
    git(&f.other, &["checkout", "-q", "main"]);
    let base = f.they_push("README.md", "# App\n\nmoved\n", "main moves on");
    let fork = git(&f.other, &["rev-parse", "feature/x~1"]);

    let store = with_token();
    let (api, seen) = stub(vec![(
        "GET /repos/acme/app/pulls/7",
        200,
        pull_json(7, &head, &base),
    )]);
    let before = snapshot(&f.work);
    let session = sync::review_open(&f.work, &repo(&api), &store, 7).unwrap();

    assert_eq!(session.pull.number, 7);
    assert_eq!(session.head_ref, "refs/repotailor/review/github/7");
    assert_eq!(session.merge_base, fork);
    assert_eq!(git(&f.work, &["rev-parse", &session.head_ref]), head);
    assert_eq!(git(&f.work, &["cat-file", "-t", &head]), "commit");
    // Only our own refs and objects changed: no checkout, no branch, no working file.
    assert_eq!(snapshot(&f.work), before);
    assert_eq!(
        seen.lock().unwrap().len(),
        1,
        "one call to the host: the pull request itself"
    );

    // Opening again overwrites our ref; an unknown number is "not found".
    sync::review_open(&f.work, &repo(&api), &store, 7).unwrap();
    let missing = sync::review_open(&f.work, &repo(&api), &store, 99).unwrap_err();
    assert!(matches!(missing, AppError::NotFound { .. }), "{missing:?}");
}

#[test]
fn comment_posts_one_line_comment_and_answers_it() {
    let store = with_token();
    let head = "a".repeat(40);
    let (api, seen) = stub(vec![
        (
            "GET /repos/acme/app/pulls/7",
            200,
            pull_json(7, &head, &"b".repeat(40)),
        ),
        (
            "POST /repos/acme/app/pulls/7/comments",
            201,
            json!({
                "id": 55, "user": {"login": "ada"}, "body": "Why this?", "created_at": "2026-11-28T09:00:00Z",
                "path": "src/app.txt", "line": 3
            }),
        ),
    ]);
    let made = sync::review_comment(
        &repo(&api),
        &store,
        7,
        &NewReviewComment {
            path: "/src/app.txt".into(),
            line: 3,
            body: "Why this?".into(),
        },
    )
    .unwrap();
    assert_eq!(made.id, "55");
    assert_eq!(made.line, Some(3));
    let seen = seen.lock().unwrap();
    let post = seen.iter().find(|s| s.line.starts_with("POST ")).unwrap();
    assert_eq!(
        post.body["path"], "src/app.txt",
        "the leading slash of our paths is not the host's"
    );
    assert_eq!(post.body["line"], 3);
    assert_eq!(post.body["body"], "Why this?");
    assert_eq!(post.body["commit_id"], head.as_str());
    assert!(
        post.authorization
            .as_deref()
            .is_some_and(|a| a.ends_with(&token()))
    );
}

#[test]
fn a_comment_that_is_empty_or_has_no_place_is_refused_before_anything_is_sent() {
    let store = with_token();
    let (api, seen) = stub(vec![]);
    for bad in [
        NewReviewComment {
            path: "a.txt".into(),
            line: 1,
            body: "  ".into(),
        },
        NewReviewComment {
            path: " ".into(),
            line: 1,
            body: "x".into(),
        },
        NewReviewComment {
            path: "a.txt".into(),
            line: 0,
            body: "x".into(),
        },
    ] {
        let e = sync::review_comment(&repo(&api), &store, 7, &bad).unwrap_err();
        assert!(matches!(e, AppError::Invalid { .. }), "{e:?}");
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn comments_and_checks_are_read_only_calls() {
    let store = with_token();
    let head = "a".repeat(40);
    let (api, seen) = stub(vec![
        (
            "GET /repos/acme/app/pulls/7/comments",
            200,
            json!([{
                "id": 1, "user": {"login": "bob"}, "body": "Nit", "created_at": "2026-11-27T10:00:00Z",
                "path": "a.txt", "line": 2
            }]),
        ),
        ("GET /repos/acme/app/issues/7/comments", 200, json!([])),
        (
            "GET /repos/acme/app/pulls/7",
            200,
            pull_json(7, &head, &"b".repeat(40)),
        ),
        (
            "GET /repos/acme/app/commits/",
            200,
            json!({ "check_runs": [], "statuses": [] }),
        ),
    ]);
    let comments = sync::review_comments(&repo(&api), &store, 7).unwrap();
    assert_eq!(comments.len(), 1);
    let ci = sync::review_ci(&repo(&api), &store, 7).unwrap();
    assert_eq!(ci.checks.len(), 0);
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|s| s.line.starts_with("GET "))
    );
}
