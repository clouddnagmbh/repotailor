// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Bitbucket Cloud (`api.bitbucket.org/2.0`) and Bitbucket Data Center / Server
//! (`<host>/rest/api/1.0`): pull requests, comments, approvals, build statuses.

use std::cell::RefCell;
use std::collections::HashMap;

use serde_json::{Value, json};
use tk_net::services::LocalBoxFuture;
use tk_net::transport::Transport;
use tk_review::{
    CiCheck, CiState, CiStatus, NewPullRequest, NewReviewComment, PullRequest, PullState,
    ReviewComment, ReviewError, ReviewProvider, ReviewRepo, ReviewSubmission, ReviewVerdict,
    combine,
};

use crate::client::{Auth, Client, array, component, segment, text};
use crate::time::iso;

const MAX_PAGES: usize = 5;

/// Whether `repo` is on Bitbucket Cloud (else Data Center).
pub fn is_cloud(repo: &ReviewRepo) -> bool {
    repo.api.contains("api.bitbucket.org") || repo.host == "bitbucket.org"
}

fn build_state(state: &str) -> CiState {
    match state {
        "SUCCESSFUL" => CiState::Success,
        "FAILED" => CiState::Failure,
        "INPROGRESS" => CiState::Pending,
        _ => CiState::Neutral,
    }
}

// ---------------------------------------------------------------------------------------------
// Cloud

pub struct BitbucketCloud<'t, T: Transport> {
    client: Client<'t, T>,
    repo: ReviewRepo,
    /// Source branch of the pull requests seen, for [`ReviewProvider::head_ref`]: Cloud keeps no
    /// ref of a pull request on the remote, the review fetches the source branch.
    sources: RefCell<HashMap<u64, String>>,
}

impl<'t, T: Transport> BitbucketCloud<'t, T> {
    pub fn new(transport: &'t T, repo: ReviewRepo, token: &str, user_agent: &str) -> Self {
        let client = Client::new(transport, token, Auth::Bearer, &repo.api, user_agent);
        Self {
            client,
            repo,
            sources: RefCell::new(HashMap::new()),
        }
    }

    fn url(&self, path: &str) -> String {
        let project: Vec<String> = self.repo.project.split('/').map(segment).collect();
        format!(
            "{}/repositories/{}{path}",
            self.client.api,
            project.join("/")
        )
    }

    fn remember(&self, p: PullRequest) -> PullRequest {
        self.sources.borrow_mut().insert(p.number, p.source.clone());
        p
    }

    /// The pull request lists carry abbreviated commit ids: ask for the full one.
    async fn full_commit(&self, id: &str) -> String {
        if id.len() >= 40 || id.is_empty() {
            return id.to_owned();
        }
        match self.client.get(&self.url(&format!("/commit/{id}"))).await {
            Ok(v) => Some(text(&v, "/hash")).filter(|h| !h.is_empty()),
            Err(_) => None,
        }
        .unwrap_or_else(|| id.to_owned())
    }

    async fn pages(&self, first: String) -> Result<Vec<Value>, ReviewError> {
        let mut out = Vec::new();
        let mut url = first;
        for _ in 0..MAX_PAGES {
            let body = self.client.get(&url).await?;
            out.extend(array(&body, "/values").iter().cloned());
            match body.get("next").and_then(Value::as_str) {
                Some(next) if self.client.same_origin(next) => url = next.to_owned(),
                _ => break,
            }
        }
        Ok(out)
    }
}

fn cloud_pull(v: &Value) -> PullRequest {
    let state = match v.get("state").and_then(Value::as_str) {
        Some("MERGED") => PullState::Merged,
        Some("DECLINED" | "SUPERSEDED") => PullState::Closed,
        _ => PullState::Open,
    };
    PullRequest {
        number: v.get("id").and_then(Value::as_u64).unwrap_or(0),
        title: text(v, "/title"),
        author: text(v, "/author/display_name"),
        state,
        draft: v.get("draft").and_then(Value::as_bool).unwrap_or(false),
        source: text(v, "/source/branch/name"),
        target: text(v, "/destination/branch/name"),
        head: text(v, "/source/commit/hash"),
        base: text(v, "/destination/commit/hash"),
        url: text(v, "/links/html/href"),
        updated: iso(&text(v, "/updated_on")),
    }
}

fn cloud_comment<A>(v: &Value) -> ReviewComment<A> {
    let to = v.pointer("/inline/to").and_then(Value::as_u64);
    let from = v.pointer("/inline/from").and_then(Value::as_u64);
    ReviewComment {
        id: v.get("id").map(|i| i.to_string()).unwrap_or_default(),
        author: text(v, "/user/display_name"),
        body: text(v, "/content/raw"),
        created: iso(&text(v, "/created_on")),
        path: v
            .pointer("/inline/path")
            .and_then(Value::as_str)
            .map(str::to_owned),
        line: to.or(from).map(|l| l as u32),
        field: None,
        outdated: to.is_none() && from.is_some(),
    }
}

impl<T: Transport, A> ReviewProvider<A> for BitbucketCloud<'_, T> {
    fn repo(&self) -> &ReviewRepo {
        &self.repo
    }

    fn list(&self) -> LocalBoxFuture<'_, Result<Vec<PullRequest>, ReviewError>> {
        Box::pin(async move {
            let all = self
                .pages(self.url("/pullrequests?state=OPEN&pagelen=50&sort=-updated_on"))
                .await?;
            let mut pulls: Vec<PullRequest> = all.iter().map(cloud_pull).collect();
            pulls = pulls.into_iter().map(|p| self.remember(p)).collect();
            pulls.sort_by_key(|p| std::cmp::Reverse(p.updated));
            Ok(pulls)
        })
    }

    fn get(&self, number: u64) -> LocalBoxFuture<'_, Result<PullRequest, ReviewError>> {
        Box::pin(async move {
            let v = self
                .client
                .get(&self.url(&format!("/pullrequests/{number}")))
                .await?;
            let mut p = cloud_pull(&v);
            p.head = self.full_commit(&p.head).await;
            p.base = self.full_commit(&p.base).await;
            Ok(self.remember(p))
        })
    }

    fn head_ref(&self, number: u64) -> String {
        match self.sources.borrow().get(&number) {
            Some(branch) => format!("refs/heads/{branch}"),
            None => format!("refs/pull-requests/{number}/from"),
        }
    }

    fn comments(
        &self,
        number: u64,
    ) -> LocalBoxFuture<'_, Result<Vec<ReviewComment<A>>, ReviewError>> {
        Box::pin(async move {
            let all = self
                .pages(self.url(&format!("/pullrequests/{number}/comments?pagelen=100")))
                .await?;
            let mut out: Vec<ReviewComment<A>> = all
                .iter()
                .filter(|c| !c.get("deleted").and_then(Value::as_bool).unwrap_or(false))
                .map(cloud_comment)
                .collect();
            out.sort_by_key(|c| c.created);
            Ok(out)
        })
    }

    fn comment<'a>(
        &'a self,
        pull: &'a PullRequest,
        comment: &'a NewReviewComment,
    ) -> LocalBoxFuture<'a, Result<ReviewComment<A>, ReviewError>> {
        Box::pin(async move {
            let body = json!({
                "content": { "raw": comment.body },
                "inline": { "path": comment.path, "to": comment.line },
            });
            let reply = self
                .client
                .post(
                    &self.url(&format!("/pullrequests/{}/comments", pull.number)),
                    &body,
                )
                .await?;
            Ok(cloud_comment(&reply))
        })
    }

    fn submit<'a>(
        &'a self,
        pull: &'a PullRequest,
        review: &'a ReviewSubmission,
    ) -> LocalBoxFuture<'a, Result<(), ReviewError>> {
        Box::pin(async move {
            let n = pull.number;
            match review.verdict {
                ReviewVerdict::Approve => {
                    self.client
                        .post(&self.url(&format!("/pullrequests/{n}/approve")), &json!({}))
                        .await?;
                }
                ReviewVerdict::RequestChanges => {
                    self.client
                        .post(
                            &self.url(&format!("/pullrequests/{n}/request-changes")),
                            &json!({}),
                        )
                        .await?;
                }
                ReviewVerdict::Comment => {}
            }
            // The words of the review are a general comment.
            if !review.body.trim().is_empty() {
                self.client
                    .post(
                        &self.url(&format!("/pullrequests/{n}/comments")),
                        &json!({ "content": { "raw": review.body } }),
                    )
                    .await?;
            }
            Ok(())
        })
    }

    fn ci<'a>(
        &'a self,
        pull: &'a PullRequest,
    ) -> LocalBoxFuture<'a, Result<CiStatus, ReviewError>> {
        Box::pin(async move {
            let all = self
                .pages(self.url(&format!(
                    "/pullrequests/{}/statuses?pagelen=100",
                    pull.number
                )))
                .await?;
            let checks: Vec<CiCheck> = all
                .iter()
                .map(|s| CiCheck {
                    name: Some(text(s, "/name"))
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| text(s, "/key")),
                    state: build_state(&text(s, "/state")),
                    url: s
                        .get("url")
                        .and_then(Value::as_str)
                        .filter(|u| !u.is_empty())
                        .map(str::to_owned),
                })
                .collect();
            Ok(CiStatus {
                state: combine(&checks),
                checks,
            })
        })
    }

    fn create<'a>(
        &'a self,
        pull: &'a NewPullRequest,
    ) -> LocalBoxFuture<'a, Result<PullRequest, ReviewError>> {
        Box::pin(async move {
            let body = json!({
                "title": pull.title,
                "description": pull.body,
                "source": { "branch": { "name": pull.head } },
                "destination": { "branch": { "name": pull.base } },
                "draft": pull.draft,
            });
            let reply = self.client.post(&self.url("/pullrequests"), &body).await?;
            let mut p = cloud_pull(&reply);
            p.head = self.full_commit(&p.head).await;
            p.base = self.full_commit(&p.base).await;
            Ok(self.remember(p))
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Data Center

pub struct BitbucketServer<'t, T: Transport> {
    client: Client<'t, T>,
    repo: ReviewRepo,
    /// `https://host[/context]` the API hangs below (`…/rest/api/1.0`).
    web: String,
}

impl<'t, T: Transport> BitbucketServer<'t, T> {
    pub fn new(transport: &'t T, repo: ReviewRepo, token: &str, user_agent: &str) -> Self {
        let client = Client::new(transport, token, Auth::Bearer, &repo.api, user_agent);
        let web = client
            .api
            .split("/rest/")
            .next()
            .unwrap_or(&client.api)
            .to_owned();
        Self { client, repo, web }
    }

    fn key_and_slug(&self) -> (String, String) {
        let (key, slug) = self
            .repo
            .project
            .split_once('/')
            .unwrap_or((&self.repo.project, ""));
        (segment(key), segment(slug))
    }

    fn url(&self, path: &str) -> String {
        let (key, slug) = self.key_and_slug();
        format!(
            "{}/projects/{key}/repos/{slug}/pull-requests{path}",
            self.client.api
        )
    }

    /// Every item of a paged list (`values`, `isLastPage`, `nextPageStart`).
    async fn pages(&self, path: &str) -> Result<Vec<Value>, ReviewError> {
        let mut out = Vec::new();
        let mut start = 0u64;
        for _ in 0..MAX_PAGES {
            let sep = if path.contains('?') { '&' } else { '?' };
            let body = self
                .client
                .get(&self.url(&format!("{path}{sep}limit=50&start={start}")))
                .await?;
            out.extend(array(&body, "/values").iter().cloned());
            if body
                .get("isLastPage")
                .and_then(Value::as_bool)
                .unwrap_or(true)
            {
                break;
            }
            match body.get("nextPageStart").and_then(Value::as_u64) {
                Some(next) => start = next,
                None => break,
            }
        }
        Ok(out)
    }

    fn reference(&self, branch: &str) -> Value {
        let (key, slug) = self
            .repo
            .project
            .split_once('/')
            .unwrap_or((&self.repo.project, ""));
        json!({
            "id": format!("refs/heads/{branch}"),
            "repository": { "slug": slug, "project": { "key": key } },
        })
    }

    /// The name of the user the token belongs to.
    async fn whoami(&self) -> Result<String, ReviewError> {
        let reply = self
            .client
            .call(
                "GET",
                &format!("{}/plugins/servlet/applinks/whoami", self.web),
                None,
            )
            .await?;
        let name = reply
            .header("x-ausername")
            .map(str::to_owned)
            .unwrap_or_else(|| reply.text.trim().to_owned());
        if name.is_empty() {
            Err(ReviewError::Host(
                "the host did not say who the token is".into(),
            ))
        } else {
            Ok(name)
        }
    }
}

fn server_pull(v: &Value) -> PullRequest {
    let state = match v.get("state").and_then(Value::as_str) {
        Some("MERGED") => PullState::Merged,
        Some("DECLINED") => PullState::Closed,
        _ => PullState::Open,
    };
    PullRequest {
        number: v.get("id").and_then(Value::as_u64).unwrap_or(0),
        title: text(v, "/title"),
        author: Some(text(v, "/author/user/displayName"))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| text(v, "/author/user/name")),
        state,
        draft: v.get("draft").and_then(Value::as_bool).unwrap_or(false),
        source: text(v, "/fromRef/displayId"),
        target: text(v, "/toRef/displayId"),
        head: text(v, "/fromRef/latestCommit"),
        base: text(v, "/toRef/latestCommit"),
        url: text(v, "/links/self/0/href"),
        updated: v.get("updatedDate").and_then(Value::as_i64).unwrap_or(0) / 1000,
    }
}

fn server_comment<A>(activity: &Value) -> ReviewComment<A> {
    let c = activity.get("comment").unwrap_or(&Value::Null);
    let anchor = activity.get("commentAnchor");
    ReviewComment {
        id: c.get("id").map(|i| i.to_string()).unwrap_or_default(),
        author: Some(text(c, "/author/displayName"))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| text(c, "/author/name")),
        body: text(c, "/text"),
        created: c.get("createdDate").and_then(Value::as_i64).unwrap_or(0) / 1000,
        path: anchor
            .and_then(|a| a.get("path"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        line: anchor
            .and_then(|a| a.get("line"))
            .and_then(Value::as_u64)
            .map(|l| l as u32),
        field: None,
        outdated: anchor
            .and_then(|a| a.get("orphaned"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

impl<T: Transport, A> ReviewProvider<A> for BitbucketServer<'_, T> {
    fn repo(&self) -> &ReviewRepo {
        &self.repo
    }

    fn list(&self) -> LocalBoxFuture<'_, Result<Vec<PullRequest>, ReviewError>> {
        Box::pin(async move {
            let all = self.pages("?state=OPEN&order=NEWEST").await?;
            let mut pulls: Vec<PullRequest> = all.iter().map(server_pull).collect();
            pulls.sort_by_key(|p| std::cmp::Reverse(p.updated));
            Ok(pulls)
        })
    }

    fn get(&self, number: u64) -> LocalBoxFuture<'_, Result<PullRequest, ReviewError>> {
        Box::pin(async move {
            Ok(server_pull(
                &self.client.get(&self.url(&format!("/{number}"))).await?,
            ))
        })
    }

    fn head_ref(&self, number: u64) -> String {
        format!("refs/pull-requests/{number}/from")
    }

    fn comments(
        &self,
        number: u64,
    ) -> LocalBoxFuture<'_, Result<Vec<ReviewComment<A>>, ReviewError>> {
        Box::pin(async move {
            let all = self.pages(&format!("/{number}/activities")).await?;
            let mut out: Vec<ReviewComment<A>> = all
                .iter()
                .filter(|a| a.get("action").and_then(Value::as_str) == Some("COMMENTED"))
                .map(server_comment)
                .collect();
            out.sort_by_key(|c| c.created);
            Ok(out)
        })
    }

    fn comment<'a>(
        &'a self,
        pull: &'a PullRequest,
        comment: &'a NewReviewComment,
    ) -> LocalBoxFuture<'a, Result<ReviewComment<A>, ReviewError>> {
        Box::pin(async move {
            let body = json!({
                "text": comment.body,
                "anchor": {
                    "line": comment.line,
                    "lineType": "ADDED",
                    "fileType": "TO",
                    "path": comment.path,
                    "diffType": "EFFECTIVE",
                },
            });
            let c = self
                .client
                .post(&self.url(&format!("/{}/comments", pull.number)), &body)
                .await?;
            let mut made = server_comment(&json!({ "comment": c }));
            made.path = Some(comment.path.clone());
            made.line = Some(comment.line);
            Ok(made)
        })
    }

    fn submit<'a>(
        &'a self,
        pull: &'a PullRequest,
        review: &'a ReviewSubmission,
    ) -> LocalBoxFuture<'a, Result<(), ReviewError>> {
        Box::pin(async move {
            let n = pull.number;
            match review.verdict {
                ReviewVerdict::Approve => {
                    self.client
                        .post(&self.url(&format!("/{n}/approve")), &json!({}))
                        .await?;
                }
                ReviewVerdict::RequestChanges => {
                    let user = self.whoami().await?;
                    self.client
                        .put(
                            &self.url(&format!("/{n}/participants/{}", segment(&user))),
                            &json!({ "user": { "name": user }, "status": "NEEDS_WORK" }),
                        )
                        .await?;
                }
                ReviewVerdict::Comment => {}
            }
            if !review.body.trim().is_empty() {
                self.client
                    .post(
                        &self.url(&format!("/{n}/comments")),
                        &json!({ "text": review.body }),
                    )
                    .await?;
            }
            Ok(())
        })
    }

    fn ci<'a>(
        &'a self,
        pull: &'a PullRequest,
    ) -> LocalBoxFuture<'a, Result<CiStatus, ReviewError>> {
        Box::pin(async move {
            let url = format!(
                "{}/rest/build-status/1.0/commits/{}",
                self.web,
                component(&pull.head)
            );
            let body = self.client.get(&url).await?;
            let checks: Vec<CiCheck> = array(&body, "/values")
                .iter()
                .map(|s| CiCheck {
                    name: Some(text(s, "/name"))
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| text(s, "/key")),
                    state: build_state(&text(s, "/state")),
                    url: s
                        .get("url")
                        .and_then(Value::as_str)
                        .filter(|u| !u.is_empty())
                        .map(str::to_owned),
                })
                .collect();
            Ok(CiStatus {
                state: combine(&checks),
                checks,
            })
        })
    }

    fn create<'a>(
        &'a self,
        pull: &'a NewPullRequest,
    ) -> LocalBoxFuture<'a, Result<PullRequest, ReviewError>> {
        Box::pin(async move {
            let mut body = json!({
                "title": pull.title,
                "description": pull.body,
                "state": "OPEN",
                "fromRef": self.reference(&pull.head),
                "toRef": self.reference(&pull.base),
            });
            if pull.draft {
                body["draft"] = Value::Bool(true);
            }
            let reply = self.client.post(&self.url(""), &body).await?;
            Ok(server_pull(&reply))
        })
    }
}
