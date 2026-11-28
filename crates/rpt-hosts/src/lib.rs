// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! More Git hosts for pull requests (wave 3, strand H): Bitbucket (Cloud and Data Center),
//! Azure DevOps (Services and Server) and Gitea/Forgejo, behind the kit's
//! [`tk_review::ReviewProvider`]. GitHub and GitLab stay the kit's.
//!
//! - The kit only names the hosts (`ReviewKind::{Bitbucket, Azure, Gitea}`) and detects their
//!   remote URLs; the providers live here (licence boundary: further hosts are built in this
//!   repository).
//! - Calls go through the kit's `Transport` (the HTTP stack of the GitHub and GitLab providers).
//!   A token goes only into the `Authorization` header, only to the API's own origin, never
//!   follows a redirect, and is masked in every error. Keeping the token (keychain) is the
//!   caller's job.
//! - No dependency on `rpt-app`: `rpt_app::hosts::provider` calls [`provider`].

mod azure;
mod bitbucket;
mod client;
mod gitea;
mod time;

pub use azure::AzureProvider;
pub use bitbucket::{BitbucketCloud, BitbucketServer, is_cloud};
pub use gitea::GiteaProvider;

use tk_net::transport::Transport;
use tk_review::{ReviewKind, ReviewProvider, ReviewRepo};

/// Whether this crate (and not the kit) provides `kind`.
pub fn provides(kind: ReviewKind) -> bool {
    matches!(
        kind,
        ReviewKind::Bitbucket | ReviewKind::Azure | ReviewKind::Gitea
    )
}

/// The provider for `repo` with the user's `token`, over `transport`: this crate's for
/// Bitbucket, Azure DevOps and Gitea, the kit's for GitHub and GitLab.
pub fn provider<'t, T: Transport, A: 't>(
    transport: &'t T,
    repo: &ReviewRepo,
    token: &str,
    user_agent: &str,
) -> Box<dyn ReviewProvider<A> + 't> {
    match repo.kind {
        ReviewKind::Bitbucket if is_cloud(repo) => Box::new(BitbucketCloud::new(
            transport,
            repo.clone(),
            token,
            user_agent,
        )),
        ReviewKind::Bitbucket => Box::new(BitbucketServer::new(
            transport,
            repo.clone(),
            token,
            user_agent,
        )),
        ReviewKind::Azure => Box::new(AzureProvider::new(
            transport,
            repo.clone(),
            token,
            user_agent,
        )),
        ReviewKind::Gitea => Box::new(GiteaProvider::new(
            transport,
            repo.clone(),
            token,
            user_agent,
        )),
        _ => tk_review::provider(transport, repo, token, user_agent),
    }
}
