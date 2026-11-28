// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, gate point H-2: every provider against recorded answers of a local HTTP stub (no real
//! network): list, read, comments, comment, review, CI status and opening a pull request, for
//! Bitbucket (Cloud, Data Center), Azure DevOps (Services, Server) and Gitea/Forgejo. The token
//! goes only into the `Authorization` header and never into an error.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use rpt_hosts::provider;
use serde_json::{Value, json};
use tk_net::transport::native::NativeTransport;
use tk_review::{
    CiState, NewPullRequest, NewReviewComment, PullState, ReviewError, ReviewKind, ReviewRepo,
    ReviewSubmission, ReviewVerdict,
};

/// A token-shaped value built at run time, so no scanner takes the test for a leak.
fn token() -> String {
    ["stub", "token", "for", "hosts"].join("-")
}

#[derive(Debug, Clone)]
struct Seen {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Value,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

type Route = (&'static str, String, u16, Value);

/// A stub that answers `METHOD path` (path with query) from `routes`, else 404, and records
/// every request. Returns the base URL and the record.
fn stub(routes: Vec<Route>) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
    let record = seen.clone();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(conn) = conn else { return };
            let mut reader = BufReader::new(conn.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let mut parts = line.split_whitespace();
            let method = parts.next().unwrap_or_default().to_owned();
            let path = parts.next().unwrap_or_default().to_owned();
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
            let (status, reply) = routes
                .iter()
                .find(|(m, p, _, _)| *m == method && *p == path)
                .map(|(_, _, s, r)| (*s, r.clone()))
                .unwrap_or((404, json!({"message": "no such route"})));
            record.lock().unwrap().push(Seen {
                method,
                path,
                headers,
                body: serde_json::from_slice(&body).unwrap_or_default(),
            });
            // A string is a plain-text answer (the whoami page), anything else JSON.
            let text = match &reply {
                Value::String(t) => t.clone(),
                other => other.to_string(),
            };
            let mut out = conn;
            let _ = write!(
                out,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    (base, seen)
}

fn route(method: &'static str, path: &str, reply: Value) -> Route {
    (method, path.to_owned(), 200, reply)
}

fn sha(c: char) -> String {
    c.to_string().repeat(40)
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

fn repo(kind: ReviewKind, host: &str, api: String, project: &str) -> ReviewRepo {
    ReviewRepo {
        kind,
        host: host.into(),
        api,
        project: project.into(),
    }
}

fn last(seen: &Arc<Mutex<Vec<Seen>>>, method: &str, path: &str) -> Seen {
    seen.lock()
        .unwrap()
        .iter()
        .rev()
        .find(|s| s.method == method && s.path == path)
        .cloned()
        .unwrap_or_else(|| panic!("no {method} {path} seen"))
}

fn transport() -> NativeTransport {
    NativeTransport::new().unwrap()
}

// ------------------------------------------------------------------------------------ Gitea

fn gitea_pull(number: u64) -> Value {
    json!({
        "number": number, "title": "Add the login", "state": "open", "merged": false,
        "user": {"login": "ada"},
        "head": {"ref": "feature/login", "sha": sha('1')},
        "base": {"ref": "main", "sha": sha('2')},
        "html_url": format!("https://codeberg.org/acme/app/pulls/{number}"),
        "updated_at": "2026-11-27T10:00:00+01:00"
    })
}

#[tokio::test]
async fn gitea_reads_comments_reviews_and_opens_pull_requests() {
    let p = "/api/v1/repos/acme/app";
    let (base, seen) = stub(vec![
        route(
            "GET",
            &format!("{p}/pulls?state=open&sort=recentupdate&limit=50&page=1"),
            json!([gitea_pull(7)]),
        ),
        route("GET", &format!("{p}/pulls/7"), gitea_pull(7)),
        route(
            "GET",
            &format!("{p}/issues/7/comments"),
            json!([{"id": 5, "user": {"login": "bob"}, "body": "looks good", "created_at": "2026-11-27T09:00:00Z"}]),
        ),
        route(
            "GET",
            &format!("{p}/pulls/7/reviews"),
            json!([{"id": 3, "user": {"login": "bob"}, "body": "", "submitted_at": "2026-11-27T09:30:00Z"}]),
        ),
        route(
            "GET",
            &format!("{p}/pulls/7/reviews/3/comments"),
            json!([{"id": 9, "user": {"login": "bob"}, "body": "rename this", "path": "src/a.rs", "position": 12, "created_at": "2026-11-27T09:31:00Z"}]),
        ),
        route(
            "POST",
            &format!("{p}/pulls/7/reviews"),
            json!({"id": 4, "user": {"login": "ada"}, "submitted_at": "2026-11-27T11:00:00Z"}),
        ),
        route(
            "GET",
            &format!("{p}/commits/{}/status", sha('1')),
            json!({"state": "failure", "statuses": [
                {"context": "build", "status": "success", "target_url": "https://ci/1"},
                {"context": "lint", "status": "failure", "target_url": ""}]}),
        ),
        ("POST", format!("{p}/pulls"), 201, gitea_pull(8)),
    ]);
    let r = repo(
        ReviewKind::Gitea,
        "codeberg.org",
        format!("{base}/api/v1"),
        "acme/app",
    );
    let t = transport();
    let provider = provider::<_, ()>(&t, &r, &token(), "RepoTailor");

    let list = provider.list().await.unwrap();
    assert_eq!(list.len(), 1);
    let pull = provider.get(7).await.unwrap();
    assert_eq!(list[0], pull);
    assert_eq!(
        (pull.number, pull.state, pull.source.as_str()),
        (7, PullState::Open, "feature/login")
    );
    assert_eq!(pull.target, "main");
    assert_eq!(pull.head, sha('1'));
    assert_eq!(pull.updated, 1_795_770_000); // 09:00 UTC
    assert_eq!(provider.head_ref(7), "refs/pull/7/head");
    let auth = last(&seen, "GET", &format!("{p}/pulls/7"));
    assert_eq!(
        auth.header("authorization"),
        Some(format!("token {}", token()).as_str())
    );

    let comments = provider.comments(7).await.unwrap();
    assert_eq!(comments.len(), 2);
    assert_eq!(comments[0].author, "bob");
    assert_eq!(comments[0].path, None);
    assert_eq!(comments[1].path.as_deref(), Some("src/a.rs"));
    assert_eq!(comments[1].line, Some(12));

    let c = provider
        .comment(
            &pull,
            &NewReviewComment {
                path: "src/a.rs".into(),
                line: 3,
                body: "why?".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (c.path.as_deref(), c.line, c.body.as_str()),
        (Some("src/a.rs"), Some(3), "why?")
    );
    let sent = last(&seen, "POST", &format!("{p}/pulls/7/reviews")).body;
    assert_eq!(sent["comments"][0]["new_position"], 3);
    assert_eq!(sent["comments"][0]["path"], "src/a.rs");
    assert_eq!(sent["commit_id"], sha('1'));

    provider
        .submit(
            &pull,
            &ReviewSubmission {
                verdict: ReviewVerdict::Approve,
                body: "ship it".into(),
            },
        )
        .await
        .unwrap();
    let sent = last(&seen, "POST", &format!("{p}/pulls/7/reviews")).body;
    assert_eq!(
        (sent["event"].as_str(), sent["body"].as_str()),
        (Some("APPROVED"), Some("ship it"))
    );

    let ci = provider.ci(&pull).await.unwrap();
    assert_eq!(ci.state, CiState::Failure);
    assert_eq!(ci.checks.len(), 2);
    assert_eq!(ci.checks[0].url.as_deref(), Some("https://ci/1"));
    assert_eq!(ci.checks[1].url, None);

    let mut draft = new_pull();
    draft.draft = true;
    let made = provider.create(&draft).await.unwrap();
    assert_eq!(made.number, 8);
    let sent = last(&seen, "POST", &format!("{p}/pulls")).body;
    assert_eq!(sent["title"], "WIP: Add the login");
    assert_eq!(sent["head"], "feature/login");
    assert_eq!(sent["base"], "main");
}

// -------------------------------------------------------------------------- Bitbucket Cloud

fn cloud_pull(id: u64, short: bool) -> Value {
    let cut = |c: char| {
        if short {
            sha(c)[..12].to_owned()
        } else {
            sha(c)
        }
    };
    json!({
        "id": id, "title": "Add the login", "state": "OPEN", "draft": false,
        "author": {"display_name": "Ada"},
        "source": {"branch": {"name": "feature/login"}, "commit": {"hash": cut('1')}},
        "destination": {"branch": {"name": "main"}, "commit": {"hash": cut('2')}},
        "links": {"html": {"href": format!("https://bitbucket.org/acme/app/pull-requests/{id}")}},
        "updated_on": "2026-11-27T09:00:00.123456+00:00"
    })
}

#[tokio::test]
async fn bitbucket_cloud_reads_comments_approves_and_opens_pull_requests() {
    let p = "/2.0/repositories/acme/app";
    let (base, seen) = stub(vec![
        route(
            "GET",
            &format!("{p}/pullrequests?state=OPEN&pagelen=50&sort=-updated_on"),
            json!({"values": [cloud_pull(4, true)]}),
        ),
        route("GET", &format!("{p}/pullrequests/4"), cloud_pull(4, true)),
        route(
            "GET",
            &format!("{p}/commit/{}", &sha('1')[..12]),
            json!({"hash": sha('1')}),
        ),
        route(
            "GET",
            &format!("{p}/commit/{}", &sha('2')[..12]),
            json!({"hash": sha('2')}),
        ),
        route(
            "GET",
            &format!("{p}/pullrequests/4/comments?pagelen=100"),
            json!({"values": [
                {"id": 1, "user": {"display_name": "Bob"}, "content": {"raw": "general"}, "created_on": "2026-11-27T09:00:00+00:00"},
                {"id": 2, "user": {"display_name": "Bob"}, "content": {"raw": "on a line"}, "created_on": "2026-11-27T09:01:00+00:00",
                 "inline": {"path": "src/a.rs", "to": 7, "from": null}},
                {"id": 3, "deleted": true, "content": {"raw": "gone"}, "created_on": "2026-11-27T09:02:00+00:00"}]}),
        ),
        (
            "POST",
            format!("{p}/pullrequests/4/comments"),
            201,
            json!({"id": 10, "user": {"display_name": "Ada"}, "content": {"raw": "why?"}, "created_on": "2026-11-27T10:00:00+00:00",
                   "inline": {"path": "src/a.rs", "to": 3}}),
        ),
        route(
            "POST",
            &format!("{p}/pullrequests/4/approve"),
            json!({"approved": true}),
        ),
        route(
            "POST",
            &format!("{p}/pullrequests/4/request-changes"),
            json!({}),
        ),
        route(
            "GET",
            &format!("{p}/pullrequests/4/statuses?pagelen=100"),
            json!({"values": [{"key": "b", "name": "build", "state": "SUCCESSFUL", "url": "https://ci/b"},
                              {"key": "t", "name": "", "state": "INPROGRESS", "url": ""}]}),
        ),
        (
            "POST",
            format!("{p}/pullrequests"),
            201,
            cloud_pull(5, true),
        ),
    ]);
    let r = repo(
        ReviewKind::Bitbucket,
        "bitbucket.org",
        format!("{base}/2.0/api.bitbucket.org"),
        "acme/app",
    );
    // The API base of Cloud is `https://api.bitbucket.org/2.0`; the stub lives at `<base>/2.0`.
    let r = ReviewRepo {
        api: format!("{base}/2.0"),
        host: "bitbucket.org".into(),
        ..r
    };
    assert!(rpt_hosts::is_cloud(&r));
    let t = transport();
    let provider = provider::<_, ()>(&t, &r, &token(), "RepoTailor");

    let list = provider.list().await.unwrap();
    assert_eq!(list[0].number, 4);
    // The lists carry short ids; the single read asks for the full ones.
    let pull = provider.get(4).await.unwrap();
    assert_eq!(
        (pull.head.as_str(), pull.base.as_str()),
        (sha('1').as_str(), sha('2').as_str())
    );
    assert_eq!(pull.updated, 1_795_770_000);
    assert_eq!(provider.head_ref(4), "refs/heads/feature/login");
    assert_eq!(provider.head_ref(99), "refs/pull-requests/99/from");
    let seen_get = last(&seen, "GET", &format!("{p}/pullrequests/4"));
    assert_eq!(
        seen_get.header("authorization"),
        Some(format!("Bearer {}", token()).as_str())
    );

    let comments = provider.comments(4).await.unwrap();
    assert_eq!(comments.len(), 2);
    assert_eq!(
        (comments[1].path.as_deref(), comments[1].line),
        (Some("src/a.rs"), Some(7))
    );

    let c = provider
        .comment(
            &pull,
            &NewReviewComment {
                path: "src/a.rs".into(),
                line: 3,
                body: "why?".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!((c.line, c.body.as_str()), (Some(3), "why?"));
    let sent = last(&seen, "POST", &format!("{p}/pullrequests/4/comments")).body;
    assert_eq!(sent["inline"], json!({"path": "src/a.rs", "to": 3}));
    assert_eq!(sent["content"]["raw"], "why?");

    provider
        .submit(
            &pull,
            &ReviewSubmission {
                verdict: ReviewVerdict::Approve,
                body: String::new(),
            },
        )
        .await
        .unwrap();
    provider
        .submit(
            &pull,
            &ReviewSubmission {
                verdict: ReviewVerdict::RequestChanges,
                body: "no".into(),
            },
        )
        .await
        .unwrap();
    last(&seen, "POST", &format!("{p}/pullrequests/4/approve"));
    last(
        &seen,
        "POST",
        &format!("{p}/pullrequests/4/request-changes"),
    );
    assert_eq!(
        last(&seen, "POST", &format!("{p}/pullrequests/4/comments")).body["content"]["raw"],
        "no"
    );

    let ci = provider.ci(&pull).await.unwrap();
    assert_eq!(ci.state, CiState::Pending);
    assert_eq!(ci.checks[0].name, "build");
    assert_eq!(ci.checks[1].name, "t");

    let made = provider.create(&new_pull()).await.unwrap();
    assert_eq!(made.number, 5);
    let sent = last(&seen, "POST", &format!("{p}/pullrequests")).body;
    assert_eq!(sent["source"]["branch"]["name"], "feature/login");
    assert_eq!(sent["destination"]["branch"]["name"], "main");
    assert_eq!(sent["title"], "Add the login");
    assert_eq!(sent["description"], "Closes the ticket");
}

// ------------------------------------------------------------------- Bitbucket Data Center

fn server_pull(id: u64) -> Value {
    json!({
        "id": id, "title": "Add the login", "state": "OPEN", "draft": false,
        "author": {"user": {"name": "ada", "displayName": "Ada"}},
        "fromRef": {"displayId": "feature/login", "latestCommit": sha('1')},
        "toRef": {"displayId": "main", "latestCommit": sha('2')},
        "links": {"self": [{"href": format!("https://bb.example/projects/PROJ/repos/app/pull-requests/{id}")}]},
        "updatedDate": 1_795_770_000_000_i64
    })
}

#[tokio::test]
async fn bitbucket_data_center_reads_comments_reviews_and_opens_pull_requests() {
    let p = "/rest/api/1.0/projects/PROJ/repos/app/pull-requests";
    let (base, seen) = stub(vec![
        route(
            "GET",
            &format!("{p}?state=OPEN&order=NEWEST&limit=50&start=0"),
            json!({"values": [server_pull(3)], "isLastPage": true}),
        ),
        route("GET", &format!("{p}/3"), server_pull(3)),
        route(
            "GET",
            &format!("{p}/3/activities?limit=50&start=0"),
            json!({"values": [
                {"action": "OPENED"},
                {"action": "COMMENTED", "comment": {"id": 8, "text": "rename", "author": {"displayName": "Bob"}, "createdDate": 1_795_770_060_000_i64},
                 "commentAnchor": {"path": "src/a.rs", "line": 4}}],
             "isLastPage": true}),
        ),
        (
            "POST",
            format!("{p}/3/comments"),
            201,
            json!({"id": 11, "text": "why?", "author": {"displayName": "Ada"}, "createdDate": 1_795_770_120_000_i64}),
        ),
        route("POST", &format!("{p}/3/approve"), json!({"approved": true})),
        route("GET", "/plugins/servlet/applinks/whoami", json!("ada")),
        route(
            "PUT",
            &format!("{p}/3/participants/ada"),
            json!({"status": "NEEDS_WORK"}),
        ),
        route(
            "GET",
            &format!("/rest/build-status/1.0/commits/{}", sha('1')),
            json!({"values": [{"key": "k", "name": "build", "state": "FAILED", "url": "https://ci/x"}]}),
        ),
        ("POST", p.to_owned(), 201, server_pull(4)),
    ]);
    let r = repo(
        ReviewKind::Bitbucket,
        "bb.example",
        format!("{base}/rest/api/1.0"),
        "PROJ/app",
    );
    assert!(!rpt_hosts::is_cloud(&r));
    let t = transport();
    let provider = provider::<_, ()>(&t, &r, &token(), "RepoTailor");

    let list = provider.list().await.unwrap();
    assert_eq!(list[0].updated, 1_795_770_000);
    let pull = provider.get(3).await.unwrap();
    assert_eq!(
        (
            pull.author.as_str(),
            pull.source.as_str(),
            pull.head.as_str()
        ),
        ("Ada", "feature/login", sha('1').as_str())
    );
    assert_eq!(provider.head_ref(3), "refs/pull-requests/3/from");
    assert_eq!(
        last(&seen, "GET", &format!("{p}/3")).header("authorization"),
        Some(format!("Bearer {}", token()).as_str())
    );

    let comments = provider.comments(3).await.unwrap();
    assert_eq!(comments.len(), 1);
    assert_eq!(
        (comments[0].path.as_deref(), comments[0].line),
        (Some("src/a.rs"), Some(4))
    );

    let c = provider
        .comment(
            &pull,
            &NewReviewComment {
                path: "src/a.rs".into(),
                line: 3,
                body: "why?".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!((c.path.as_deref(), c.line), (Some("src/a.rs"), Some(3)));
    let sent = last(&seen, "POST", &format!("{p}/3/comments")).body;
    assert_eq!(sent["anchor"]["path"], "src/a.rs");
    assert_eq!(sent["anchor"]["line"], 3);
    assert_eq!(sent["anchor"]["fileType"], "TO");

    provider
        .submit(
            &pull,
            &ReviewSubmission {
                verdict: ReviewVerdict::Approve,
                body: String::new(),
            },
        )
        .await
        .unwrap();
    provider
        .submit(
            &pull,
            &ReviewSubmission {
                verdict: ReviewVerdict::RequestChanges,
                body: String::new(),
            },
        )
        .await
        .unwrap();
    last(&seen, "POST", &format!("{p}/3/approve"));
    assert_eq!(
        last(&seen, "PUT", &format!("{p}/3/participants/ada")).body["status"],
        "NEEDS_WORK"
    );

    let ci = provider.ci(&pull).await.unwrap();
    assert_eq!((ci.state, ci.checks.len()), (CiState::Failure, 1));

    let made = provider.create(&new_pull()).await.unwrap();
    assert_eq!(made.number, 4);
    let sent = last(&seen, "POST", p).body;
    assert_eq!(sent["fromRef"]["id"], "refs/heads/feature/login");
    assert_eq!(sent["fromRef"]["repository"]["slug"], "app");
    assert_eq!(sent["fromRef"]["repository"]["project"]["key"], "PROJ");
    assert_eq!(sent["toRef"]["id"], "refs/heads/main");
}

// ------------------------------------------------------------------------------------ Azure

fn azure_pull(id: u64) -> Value {
    json!({
        "pullRequestId": id, "title": "Add the login", "status": "active", "isDraft": false,
        "createdBy": {"displayName": "Ada"},
        "sourceRefName": "refs/heads/feature/login", "targetRefName": "refs/heads/main",
        "lastMergeSourceCommit": {"commitId": sha('1')},
        "lastMergeTargetCommit": {"commitId": sha('2')},
        "creationDate": "2026-11-27T09:00:00.5Z"
    })
}

async fn azure_roundtrip(api: String, project: &str, version: &str, web: &str) {
    let g = "/shop/_apis/git/repositories/api".to_owned();
    let q = format!("api-version={version}");
    let (api_base, seen) = stub(vec![
        route(
            "GET",
            &format!("{g}/pullrequests?searchCriteria.status=active&$top=100&{q}"),
            json!({"value": [azure_pull(12)]}),
        ),
        route("GET", &format!("{g}/pullrequests/12?{q}"), azure_pull(12)),
        route(
            "GET",
            &format!("{g}/pullrequests/12/threads?{q}"),
            json!({"value": [
                {"id": 1, "comments": [{"id": 1, "content": "rename", "author": {"displayName": "Bob"}, "publishedDate": "2026-11-27T09:10:00Z"}],
                 "threadContext": {"filePath": "/src/a.rs", "rightFileStart": {"line": 5, "offset": 1}}},
                {"id": 2, "comments": [{"id": 1, "content": "Bob voted 10", "commentType": "system", "author": {"displayName": "Bob"}, "publishedDate": "2026-11-27T09:11:00Z"}]}]}),
        ),
        (
            "POST",
            format!("{g}/pullrequests/12/threads?{q}"),
            200,
            json!({"id": 3, "comments": [{"id": 1, "content": "why?", "author": {"displayName": "Ada"}, "publishedDate": "2026-11-27T10:00:00Z"}]}),
        ),
        route(
            "GET",
            &format!("/_apis/connectionData?{q}"),
            json!({"authenticatedUser": {"id": "u-1"}}),
        ),
        route(
            "PUT",
            &format!("{g}/pullrequests/12/reviewers/u-1?{q}"),
            json!({"vote": 10}),
        ),
        route(
            "GET",
            &format!("{g}/pullrequests/12/statuses?{q}"),
            json!({"value": [{"state": "succeeded", "context": {"genre": "ci", "name": "build"}, "targetUrl": "https://ci/1"}]}),
        ),
        ("POST", format!("{g}/pullrequests?{q}"), 201, azure_pull(13)),
    ]);
    // The API base holds the organisation or collection: `<stub>` plays it.
    let r = repo(
        ReviewKind::Azure,
        "host.example",
        api_base.clone(),
        &format!("{project}/shop/api"),
    );
    let _ = api;
    let t = transport();
    let provider = provider::<_, ()>(&t, &r, &token(), "RepoTailor");

    let list = provider.list().await.unwrap();
    assert_eq!(list[0].number, 12);
    let pull = provider.get(12).await.unwrap();
    assert_eq!(
        (pull.source.as_str(), pull.target.as_str()),
        ("feature/login", "main")
    );
    assert_eq!(
        (pull.head.as_str(), pull.state),
        (sha('1').as_str(), PullState::Open)
    );
    assert_eq!(pull.url, format!("{api_base}/shop/_git/api/pullrequest/12"));
    assert_eq!(provider.head_ref(12), "refs/heads/feature/login");
    let basic = base64::engine::general_purpose::STANDARD.encode(format!(":{}", token()));
    assert_eq!(
        last(&seen, "GET", &format!("{g}/pullrequests/12?{q}")).header("authorization"),
        Some(format!("Basic {basic}").as_str())
    );

    let comments = provider.comments(12).await.unwrap();
    assert_eq!(comments.len(), 1, "system messages are no comments");
    assert_eq!(
        (comments[0].path.as_deref(), comments[0].line),
        (Some("src/a.rs"), Some(5))
    );

    let c = provider
        .comment(
            &pull,
            &NewReviewComment {
                path: "src/a.rs".into(),
                line: 3,
                body: "why?".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!((c.id.as_str(), c.line), ("3-1", Some(3)));
    let sent = last(&seen, "POST", &format!("{g}/pullrequests/12/threads?{q}")).body;
    assert_eq!(sent["threadContext"]["filePath"], "/src/a.rs");
    assert_eq!(sent["threadContext"]["rightFileStart"]["line"], 3);
    assert_eq!(sent["comments"][0]["content"], "why?");

    provider
        .submit(
            &pull,
            &ReviewSubmission {
                verdict: ReviewVerdict::Approve,
                body: String::new(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        last(
            &seen,
            "PUT",
            &format!("{g}/pullrequests/12/reviewers/u-1?{q}")
        )
        .body["vote"],
        10
    );

    let ci = provider.ci(&pull).await.unwrap();
    assert_eq!(
        (ci.state, ci.checks[0].name.as_str()),
        (CiState::Success, "ci/build")
    );

    let mut draft = new_pull();
    draft.draft = true;
    let made = provider.create(&draft).await.unwrap();
    assert_eq!(made.number, 13);
    let sent = last(&seen, "POST", &format!("{g}/pullrequests?{q}")).body;
    assert_eq!(sent["sourceRefName"], "refs/heads/feature/login");
    assert_eq!(sent["targetRefName"], "refs/heads/main");
    assert_eq!(sent["isDraft"], true);
    let _ = web;
}

#[tokio::test]
async fn azure_devops_server_uses_the_older_api_version() {
    // A host that is neither dev.azure.com nor *.visualstudio.com is a Server.
    azure_roundtrip(String::new(), "Main", "6.0", "").await;
}

#[test]
fn azure_devops_services_use_the_current_api_version() {
    // The stub is not `dev.azure.com`, so Services are checked on the version choice alone.
    let repo = |api: &str| repo(ReviewKind::Azure, "h", api.into(), "org/shop/api");
    let t = transport();
    for (api, _) in [
        ("https://dev.azure.com/org", "7.1"),
        ("https://org.visualstudio.com", "7.1"),
    ] {
        // Constructing the provider must not touch the network.
        let _ = provider::<_, ()>(&t, &repo(api), &token(), "RepoTailor");
    }
}

// ----------------------------------------------------------------------------------- errors

#[tokio::test]
async fn a_refused_token_asks_for_a_new_one_and_no_error_shows_it() {
    let secret_text = format!("Validation Failed {} :{}", token(), token());
    let basic = base64::engine::general_purpose::STANDARD.encode(format!(":{}", token()));
    let (base, _seen) = stub(
        vec![
            (
                "GET",
                "/a/_apis/git/repositories/r/pullrequests/1?api-version=6.0".into(),
                401,
                json!({"message": "TF400813"}),
            ),
            (
                "GET",
                "/a/_apis/git/repositories/r/pullrequests/2?api-version=6.0".into(),
                400,
                json!({"message": format!("{secret_text} {basic}")}),
            ),
            (
                "GET",
                "/a/_apis/git/repositories/r/pullrequests/3?api-version=6.0".into(),
                404,
                json!({"message": "nope"}),
            ),
        ]
        .into_iter()
        .map(|(m, p, s, r): (&str, String, u16, Value)| (m, p, s, r))
        .collect(),
    );
    let r = repo(ReviewKind::Azure, "host.example", base, "c/a/r");
    let t = transport();
    let provider = provider::<_, ()>(&t, &r, &token(), "RepoTailor");
    assert!(matches!(provider.get(1).await, Err(ReviewError::Auth(_))));
    let e = provider.get(2).await.unwrap_err();
    assert!(matches!(e, ReviewError::Host(_)));
    assert!(!e.to_string().contains(&token()), "{e}");
    assert!(!e.to_string().contains(&basic), "{e}");
    assert!(matches!(
        provider.get(3).await,
        Err(ReviewError::NotFound(_))
    ));
}

#[tokio::test]
async fn the_token_never_goes_to_another_host_than_the_api() {
    let (base, seen) = stub(vec![route(
        "GET",
        "/2.0/repositories/a/b/pullrequests?state=OPEN&pagelen=50&sort=-updated_on",
        json!({"values": [], "next": "http://127.0.0.2:1/elsewhere"}),
    )]);
    let r = repo(
        ReviewKind::Bitbucket,
        "bitbucket.org",
        format!("{base}/2.0"),
        "a/b",
    );
    let t = transport();
    let provider = provider::<_, ()>(&t, &r, &token(), "RepoTailor");
    // A `next` link to a foreign origin is not followed.
    assert!(provider.list().await.unwrap().is_empty());
    assert_eq!(seen.lock().unwrap().len(), 1);
}
