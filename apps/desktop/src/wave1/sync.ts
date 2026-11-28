// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand F: the commit, push, pull, conflict, identity, credentials, scan and config methods of
// `GitApi`, `plan`/`apply`/`undo`, and the review token and pull request methods of `ReviewApi`, on
// the Tauri commands of apps/desktop/src-tauri/src/sync.rs. Argument names are those of the Rust
// handlers. Every write runs as a kit action (plan, backup ref, journal, undo); credentials and
// tokens go into the OS keychain and never come back to the webview.

import type { GitApi, ReviewApi } from "@tailor-kit/git-ui/api";

import type { Call } from "../backend";

export function syncGit(call: Call): Partial<GitApi> {
  return {
    plan: (action) => call("git_plan", { action }),
    apply: (action) => call("git_apply", { action }),
    undo: (id) => call("git_undo", { id }),
    commit: (message, paths) => call("git_commit", { message, paths }),
    commitStaged: (commit) => call("git_commit_staged", { commit }),
    checkout: (branch) => call("git_checkout", { branch }),
    createBranch: (name, checkout) => call("git_create_branch", { name, checkout }),
    push: () => call("git_push"),
    pull: () => call("git_pull"),
    conflict: (path) => call("git_conflict", { path }),
    resolve: (path, resolution) => call("git_resolve", { path, resolution }),
    resolveText: (path, text) => call("git_resolve_text", { path, text }),
    identity: () => call("git_identity"),
    setIdentity: (identity) => call("git_set_identity", { identity }),
    hasCredentials: (host) => call("git_has_credentials", { host }),
    setCredentials: (host, username, password) => call("git_set_credentials", { host, username, password }),
    deleteCredentials: (host) => call("git_delete_credentials", { host }),
    scan: (paths) => call("git_scan", { paths }),
    config: (key) => call("git_config", { key }),
  };
}

export function syncReview(call: Call): Partial<ReviewApi> {
  return {
    repo: () => call("review_repo"),
    hasToken: (host) => call("review_has_token", { host }),
    setToken: (host, token) => call("review_set_token", { host, token }),
    deleteToken: (host) => call("review_delete_token", { host }),
    create: (pull) => call("review_create", { pull }),
    // The review view of the kit (wave 7 follow-up). `comment` is outward-facing: only that view's own action calls it.
    list: () => call("review_list"),
    open: (number) => call("review_open", { number }),
    comments: (number) => call("review_comments", { number }),
    ci: (number) => call("review_ci", { number }),
    comment: (number, comment) => call("review_comment", { number, comment }),
  };
}
