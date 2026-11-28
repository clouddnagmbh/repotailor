// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Azure DevOps Services (`dev.azure.com`, `*.visualstudio.com`) and Server: pull requests,
//! threads, votes, policy and build statuses. `ReviewRepo::project` is
//! `<organisation or collection>/<project>/<repository>`; the API base already holds the
//! organisation or collection.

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

use crate::client::{Auth, Client, array, segment, text};
use crate::time::iso;

const TOP: usize = 100;

pub struct AzureProvider<'t, T: Transport> {
    client: Client<'t, T>,
    repo: ReviewRepo,
    project: String,
    name: String,
    api_version: &'static str,
    /// Source branch of the pull requests seen, for `head_ref`.
    sources: RefCell<HashMap<u64, String>>,
}

impl<'t, T: Transport> AzureProvider<'t, T> {
    pub fn new(transport: &'t T, repo: ReviewRepo, token: &str, user_agent: &str) -> Self {
        let client = Client::new(transport, token, Auth::BasicPat, &repo.api, user_agent);
        let mut parts = repo.project.rsplit('/');
        let name = parts.next().unwrap_or_default().to_owned();
        let project = parts.next().unwrap_or_default().to_owned();
        let services =
            repo.api.contains("://dev.azure.com") || repo.api.contains(".visualstudio.com");
        Self {
            client,
            repo,
            project,
            name,
            api_version: if services { "7.1" } else { "6.0" },
            sources: RefCell::new(HashMap::new()),
        }
    }

    fn git(&self, path: &str) -> String {
        let sep = if path.contains('?') { '&' } else { '?' };
        format!(
            "{}/{}/_apis/git/repositories/{}{path}{sep}api-version={}",
            self.client.api,
            segment(&self.project),
            segment(&self.name),
            self.api_version
        )
    }

    fn web(&self, number: u64) -> String {
        format!(
            "{}/{}/_git/{}/pullrequest/{number}",
            self.client.api,
            segment(&self.project),
            segment(&self.name)
        )
    }

    fn pull(&self, v: &Value) -> PullRequest {
        let state = match v.get("status").and_then(Value::as_str) {
            Some("completed") => PullState::Merged,
            Some("abandoned") => PullState::Closed,
            _ => PullState::Open,
        };
        let number = v.get("pullRequestId").and_then(Value::as_u64).unwrap_or(0);
        let source = branch(&text(v, "/sourceRefName"));
        self.sources.borrow_mut().insert(number, source.clone());
        PullRequest {
            number,
            title: text(v, "/title"),
            author: text(v, "/createdBy/displayName"),
            state,
            draft: v.get("isDraft").and_then(Value::as_bool).unwrap_or(false),
            source,
            target: branch(&text(v, "/targetRefName")),
            head: text(v, "/lastMergeSourceCommit/commitId"),
            base: text(v, "/lastMergeTargetCommit/commitId"),
            url: self.web(number),
            updated: iso(&Some(text(v, "/closedDate"))
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| text(v, "/creationDate"))),
        }
    }
}

fn branch(reference: &str) -> String {
    reference
        .strip_prefix("refs/heads/")
        .unwrap_or(reference)
        .to_owned()
}

fn status_state(state: &str) -> CiState {
    match state {
        "succeeded" => CiState::Success,
        "failed" | "error" => CiState::Failure,
        "pending" => CiState::Pending,
        _ => CiState::Neutral,
    }
}

impl<T: Transport, A> ReviewProvider<A> for AzureProvider<'_, T> {
    fn repo(&self) -> &ReviewRepo {
        &self.repo
    }

    fn list(&self) -> LocalBoxFuture<'_, Result<Vec<PullRequest>, ReviewError>> {
        Box::pin(async move {
            let body = self
                .client
                .get(&self.git(&format!(
                    "/pullrequests?searchCriteria.status=active&$top={TOP}"
                )))
                .await?;
            let mut pulls: Vec<PullRequest> = array(&body, "/value")
                .iter()
                .map(|v| self.pull(v))
                .collect();
            pulls.sort_by_key(|p| std::cmp::Reverse(p.updated));
            Ok(pulls)
        })
    }

    fn get(&self, number: u64) -> LocalBoxFuture<'_, Result<PullRequest, ReviewError>> {
        Box::pin(async move {
            Ok(self.pull(
                &self
                    .client
                    .get(&self.git(&format!("/pullrequests/{number}")))
                    .await?,
            ))
        })
    }

    fn head_ref(&self, number: u64) -> String {
        match self.sources.borrow().get(&number) {
            Some(branch) => format!("refs/heads/{branch}"),
            None => format!("refs/pull/{number}/merge"),
        }
    }

    fn comments(
        &self,
        number: u64,
    ) -> LocalBoxFuture<'_, Result<Vec<ReviewComment<A>>, ReviewError>> {
        Box::pin(async move {
            let body = self
                .client
                .get(&self.git(&format!("/pullrequests/{number}/threads")))
                .await?;
            let mut out = Vec::new();
            for thread in array(&body, "/value") {
                if thread
                    .get("isDeleted")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    continue;
                }
                let tid = thread.get("id").and_then(Value::as_u64).unwrap_or(0);
                let path = Some(text(thread, "/threadContext/filePath"))
                    .filter(|p| !p.is_empty())
                    .map(|p| p.trim_start_matches('/').to_owned());
                let right = thread
                    .pointer("/threadContext/rightFileStart/line")
                    .and_then(Value::as_u64);
                let left = thread
                    .pointer("/threadContext/leftFileStart/line")
                    .and_then(Value::as_u64);
                for c in array(thread, "/comments") {
                    // System messages ("voted", "updated the source branch") are no comments.
                    if text(c, "/commentType") == "system"
                        || c.get("isDeleted").and_then(Value::as_bool).unwrap_or(false)
                    {
                        continue;
                    }
                    out.push(ReviewComment {
                        id: format!(
                            "{tid}-{}",
                            c.get("id").map(|i| i.to_string()).unwrap_or_default()
                        ),
                        author: text(c, "/author/displayName"),
                        body: text(c, "/content"),
                        created: iso(&text(c, "/publishedDate")),
                        path: path.clone(),
                        line: right.or(left).map(|l| l as u32),
                        field: None,
                        outdated: path.is_some() && right.is_none() && left.is_some(),
                    });
                }
            }
            out.sort_by_key(|c: &ReviewComment<A>| c.created);
            Ok(out)
        })
    }

    fn comment<'a>(
        &'a self,
        pull: &'a PullRequest,
        comment: &'a NewReviewComment,
    ) -> LocalBoxFuture<'a, Result<ReviewComment<A>, ReviewError>> {
        Box::pin(async move {
            let at = json!({ "line": comment.line, "offset": 1 });
            let body = json!({
                "comments": [{ "parentCommentId": 0, "content": comment.body, "commentType": 1 }],
                "status": 1,
                "threadContext": {
                    "filePath": format!("/{}", comment.path.trim_start_matches('/')),
                    "rightFileStart": at,
                    "rightFileEnd": at,
                },
            });
            let thread = self
                .client
                .post(
                    &self.git(&format!("/pullrequests/{}/threads", pull.number)),
                    &body,
                )
                .await?;
            let first = array(&thread, "/comments")
                .first()
                .cloned()
                .unwrap_or_default();
            Ok(ReviewComment {
                id: format!(
                    "{}-{}",
                    thread.get("id").map(|i| i.to_string()).unwrap_or_default(),
                    first.get("id").map(|i| i.to_string()).unwrap_or_default()
                ),
                author: text(&first, "/author/displayName"),
                body: comment.body.clone(),
                created: iso(&text(&first, "/publishedDate")),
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
            let vote = match review.verdict {
                ReviewVerdict::Approve => Some(10),
                // "Waiting for the author"
                ReviewVerdict::RequestChanges => Some(-5),
                ReviewVerdict::Comment => None,
            };
            if let Some(vote) = vote {
                let me = self
                    .client
                    .get(&format!(
                        "{}/_apis/connectionData?api-version={}",
                        self.client.api, self.api_version
                    ))
                    .await?;
                let id = text(&me, "/authenticatedUser/id");
                if id.is_empty() {
                    return Err(ReviewError::Host(
                        "the host did not say who the token is".into(),
                    ));
                }
                self.client
                    .put(
                        &self.git(&format!(
                            "/pullrequests/{}/reviewers/{}",
                            pull.number,
                            segment(&id)
                        )),
                        &json!({ "vote": vote }),
                    )
                    .await?;
            }
            if !review.body.trim().is_empty() {
                let body = json!({
                    "comments": [{ "parentCommentId": 0, "content": review.body, "commentType": 1 }],
                    "status": 1,
                });
                self.client
                    .post(
                        &self.git(&format!("/pullrequests/{}/threads", pull.number)),
                        &body,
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
            let body = self
                .client
                .get(&self.git(&format!("/pullrequests/{}/statuses", pull.number)))
                .await?;
            let checks: Vec<CiCheck> = array(&body, "/value")
                .iter()
                .map(|s| {
                    let genre = text(s, "/context/genre");
                    let name = text(s, "/context/name");
                    CiCheck {
                        name: if genre.is_empty() {
                            name
                        } else {
                            format!("{genre}/{name}")
                        },
                        state: status_state(&text(s, "/state")),
                        url: s
                            .get("targetUrl")
                            .and_then(Value::as_str)
                            .filter(|u| !u.is_empty())
                            .map(str::to_owned),
                    }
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
                "sourceRefName": format!("refs/heads/{}", pull.head),
                "targetRefName": format!("refs/heads/{}", pull.base),
                "title": pull.title,
                "description": pull.body,
                "isDraft": pull.draft,
            });
            let reply = self.client.post(&self.git("/pullrequests"), &body).await?;
            Ok(self.pull(&reply))
        })
    }
}
