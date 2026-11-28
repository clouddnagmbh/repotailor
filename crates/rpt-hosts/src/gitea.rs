// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Gitea and Forgejo (Codeberg included): pull requests, reviews, commit statuses.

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

const PAGE: usize = 50;
const MAX_PAGES: usize = 5;

pub struct GiteaProvider<'t, T: Transport> {
    client: Client<'t, T>,
    repo: ReviewRepo,
}

impl<'t, T: Transport> GiteaProvider<'t, T> {
    pub fn new(transport: &'t T, repo: ReviewRepo, token: &str, user_agent: &str) -> Self {
        let client = Client::new(transport, token, Auth::Token, &repo.api, user_agent);
        Self { client, repo }
    }

    fn url(&self, path: &str) -> String {
        let project: Vec<String> = self.repo.project.split('/').map(segment).collect();
        format!("{}/repos/{}{path}", self.client.api, project.join("/"))
    }
}

fn pull(v: &Value) -> PullRequest {
    let merged = v.get("merged").and_then(Value::as_bool).unwrap_or(false);
    let state = match v.get("state").and_then(Value::as_str) {
        _ if merged => PullState::Merged,
        Some("closed") => PullState::Closed,
        _ => PullState::Open,
    };
    let title = text(v, "/title");
    let wip = title.starts_with("WIP:") || title.starts_with("[WIP]");
    PullRequest {
        number: v.get("number").and_then(Value::as_u64).unwrap_or(0),
        title,
        author: text(v, "/user/login"),
        state,
        draft: v.get("draft").and_then(Value::as_bool).unwrap_or(wip),
        source: text(v, "/head/ref"),
        target: text(v, "/base/ref"),
        head: text(v, "/head/sha"),
        base: text(v, "/base/sha"),
        url: text(v, "/html_url"),
        updated: iso(&text(v, "/updated_at")),
    }
}

fn general<A>(v: &Value) -> ReviewComment<A> {
    ReviewComment {
        id: format!(
            "issue-{}",
            v.get("id").map(|i| i.to_string()).unwrap_or_default()
        ),
        author: text(v, "/user/login"),
        body: text(v, "/body"),
        created: iso(&text(v, "/created_at")),
        path: None,
        line: None,
        field: None,
        outdated: false,
    }
}

fn line_comment<A>(v: &Value) -> ReviewComment<A> {
    let line = v.get("position").and_then(Value::as_u64).filter(|l| *l > 0);
    let original = v
        .get("original_position")
        .and_then(Value::as_u64)
        .filter(|l| *l > 0);
    ReviewComment {
        id: v.get("id").map(|i| i.to_string()).unwrap_or_default(),
        author: text(v, "/user/login"),
        body: text(v, "/body"),
        created: iso(&text(v, "/created_at")),
        path: Some(text(v, "/path")).filter(|p| !p.is_empty()),
        line: line.or(original).map(|l| l as u32),
        field: None,
        outdated: line.is_none() && original.is_some(),
    }
}

fn status_state(state: &str) -> CiState {
    match state {
        "success" => CiState::Success,
        "failure" | "error" => CiState::Failure,
        "pending" => CiState::Pending,
        _ => CiState::Neutral,
    }
}

impl<T: Transport, A> ReviewProvider<A> for GiteaProvider<'_, T> {
    fn repo(&self) -> &ReviewRepo {
        &self.repo
    }

    fn list(&self) -> LocalBoxFuture<'_, Result<Vec<PullRequest>, ReviewError>> {
        Box::pin(async move {
            let mut out: Vec<PullRequest> = Vec::new();
            for page in 1..=MAX_PAGES {
                let body = self
                    .client
                    .get(&self.url(&format!(
                        "/pulls?state=open&sort=recentupdate&limit={PAGE}&page={page}"
                    )))
                    .await?;
                let items = body.as_array().map(Vec::as_slice).unwrap_or_default();
                out.extend(items.iter().map(pull));
                if items.len() < PAGE {
                    break;
                }
            }
            out.sort_by_key(|p| std::cmp::Reverse(p.updated));
            Ok(out)
        })
    }

    fn get(&self, number: u64) -> LocalBoxFuture<'_, Result<PullRequest, ReviewError>> {
        Box::pin(async move {
            Ok(pull(
                &self
                    .client
                    .get(&self.url(&format!("/pulls/{number}")))
                    .await?,
            ))
        })
    }

    fn head_ref(&self, number: u64) -> String {
        format!("refs/pull/{number}/head")
    }

    fn comments(
        &self,
        number: u64,
    ) -> LocalBoxFuture<'_, Result<Vec<ReviewComment<A>>, ReviewError>> {
        Box::pin(async move {
            let issue = self
                .client
                .get(&self.url(&format!("/issues/{number}/comments")))
                .await?;
            let mut out: Vec<ReviewComment<A>> = issue
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .map(general)
                .collect();
            let reviews = self
                .client
                .get(&self.url(&format!("/pulls/{number}/reviews")))
                .await?;
            for review in reviews.as_array().map(Vec::as_slice).unwrap_or_default() {
                let Some(id) = review.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                let lines = self
                    .client
                    .get(&self.url(&format!("/pulls/{number}/reviews/{id}/comments")))
                    .await?;
                out.extend(
                    lines
                        .as_array()
                        .map(Vec::as_slice)
                        .unwrap_or_default()
                        .iter()
                        .map(line_comment),
                );
                // The text of the review itself (an approval or a request for changes).
                let body = text(review, "/body");
                if !body.trim().is_empty() {
                    out.push(ReviewComment {
                        id: format!("review-{id}"),
                        author: text(review, "/user/login"),
                        body,
                        created: iso(&text(review, "/submitted_at")),
                        path: None,
                        line: None,
                        field: None,
                        outdated: false,
                    });
                }
            }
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
                "commit_id": pull.head,
                "event": "COMMENT",
                "body": "",
                "comments": [{
                    "path": comment.path,
                    "body": comment.body,
                    "new_position": comment.line,
                }],
            });
            let review = self
                .client
                .post(&self.url(&format!("/pulls/{}/reviews", pull.number)), &body)
                .await?;
            Ok(ReviewComment {
                id: format!(
                    "review-{}",
                    review.get("id").map(|i| i.to_string()).unwrap_or_default()
                ),
                author: text(&review, "/user/login"),
                body: comment.body.clone(),
                created: iso(&text(&review, "/submitted_at")),
                path: Some(comment.path.clone()),
                line: Some(comment.line),
                field: None,
                outdated: false,
            })
        })
    }

    fn submit<'a>(
        &'a self,
        pull: &'a PullRequest,
        review: &'a ReviewSubmission,
    ) -> LocalBoxFuture<'a, Result<(), ReviewError>> {
        Box::pin(async move {
            let event = match review.verdict {
                ReviewVerdict::Approve => "APPROVED",
                ReviewVerdict::RequestChanges => "REQUEST_CHANGES",
                ReviewVerdict::Comment => "COMMENT",
            };
            let body = json!({ "commit_id": pull.head, "body": review.body, "event": event });
            self.client
                .post(&self.url(&format!("/pulls/{}/reviews", pull.number)), &body)
                .await?;
            Ok(())
        })
    }

    fn ci<'a>(
        &'a self,
        pull: &'a PullRequest,
    ) -> LocalBoxFuture<'a, Result<CiStatus, ReviewError>> {
        Box::pin(async move {
            let body = self
                .client
                .get(&self.url(&format!("/commits/{}/status", component(&pull.head))))
                .await?;
            let checks: Vec<CiCheck> = array(&body, "/statuses")
                .iter()
                .map(|s| CiCheck {
                    name: text(s, "/context"),
                    state: status_state(&text(s, "/status")),
                    url: s
                        .get("target_url")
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
            // Gitea has no draft flag on creation: its "work in progress" is a title prefix.
            let title = if pull.draft && !pull.title.starts_with("WIP:") {
                format!("WIP: {}", pull.title)
            } else {
                pull.title.clone()
            };
            let body = json!({
                "title": title,
                "body": pull.body,
                "head": pull.head,
                "base": pull.base,
            });
            let reply = self.client.post(&self.url("/pulls"), &body).await?;
            Ok(self::pull(&reply))
        })
    }
}
