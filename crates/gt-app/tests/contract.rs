// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Contract between the Rust command layer and the TypeScript UI (pattern from RequestTailor).
//!
//! Serializes one value of every variant the UI receives or sends and writes them, annotated
//! with their TypeScript types, to `apps/ui/src/commands/contract.generated.ts`. The type check
//! of `apps/ui` then fails if `types.ts` no longer matches the JSON. This test fails if the
//! committed file is stale; regenerate with
//! `GT_UPDATE_CONTRACT=1 cargo test -p gt-app --test contract`.
//!
//! The Git part (wave 0, G-11) is the wire types of `tk-git-types` that the read commands return,
//! annotated with the kit's TypeScript types (`@tailor-kit/git-ui/types`), so the kit's views and
//! the Rust core cannot drift apart. Each fixture is read as its Rust type first (the JSON must be
//! a value of that type) and written back with serde, so optional fields appear as the core
//! really writes them.

use gt_app::git::types::actions::{GitRemote, GitStash, GitUndoEntry};
use gt_app::git::types::files::{GitBlob, GitTreeEntry, GitWorkingCopy};
use gt_app::git::types::graph::{GitChangedFile, GitGraphPage, GitGraphQuery, GitRef};
use gt_app::git::types::history::{GitBlame, GitHistoryPage, GitHistoryQuery, GitReflogEntry};
use gt_app::git::types::plumbing::GitCommitDetails;
use gt_app::git::types::{GitBranch, GitCommit, GitDiff, GitFileCommit, GitStatus};
use gt_app::{AppError, RepoSet, RepoTab};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

/// Reads `v` as `T` and writes it back: the fixture is what serde really produces.
fn via<T: Serialize + DeserializeOwned>(v: Value) -> Value {
    let typed: T = serde_json::from_value(v).expect("the fixture reads as its Rust type");
    serde_json::to_value(typed).unwrap()
}

fn fixtures() -> Vec<(&'static str, &'static str, Value)> {
    let mut all = vec![
        (
            "repoTab",
            "RepoTab",
            via::<RepoTab>(
                json!({ "id": "/Users/me/src/app", "name": "app", "location": "~/src/app", "linked": false }),
            ),
        ),
        (
            "repoSet",
            "RepoSet",
            via::<RepoSet>(json!({
                "tabs": [
                    { "id": "/Users/me/src/app", "name": "app", "location": "~/src/app", "linked": false },
                    { "id": "/Users/me/src/app-review", "name": "app-review", "location": "~/src/app-review", "linked": true }
                ],
                "active": "/Users/me/src/app"
            })),
        ),
        (
            "repoSetEmpty",
            "RepoSet",
            via::<RepoSet>(json!({ "tabs": [], "active": null })),
        ),
        (
            "appErrors",
            "AppError[]",
            serde_json::to_value(vec![
                AppError::not_found("repository tab /x"),
                AppError::invalid("repositories.json: expected value"),
                AppError::Io {
                    message: "permission denied".into(),
                },
                AppError::from(tk_git_types::GitError::failed("not a commit: nope")),
                AppError::from(tk_git_types::GitError::Auth("github.com".into())),
                AppError::from(tk_git_types::GitError::Unsupported("ssh remotes".into())),
            ])
            .unwrap(),
        ),
    ];
    all.extend(git_fixtures());
    all
}

const OID_A: &str = "1111111111111111111111111111111111111111";
const OID_B: &str = "2222222222222222222222222222222222222222";
const OID_C: &str = "3333333333333333333333333333333333333333";

fn commit(oid: &str, summary: &str, time: i64) -> Value {
    json!({ "oid": oid, "summary": summary, "author": "Ada", "time": time })
}

/// The kit's wire types as the Git read commands return them. The first element of each
/// tuple is the export name, the second the TypeScript type (imported from the kit).
fn git_fixtures() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        (
            "gitStatus",
            "GitStatus",
            via::<GitStatus>(json!({
                "repo": true, "branch": "main", "upstream": "origin/main", "ahead": 1, "behind": 0,
                "files": [
                    { "path": "README.md", "state": "modified" },
                    { "path": "docs/old.txt", "state": "deleted" },
                    { "path": "notes/todo.md", "state": "untracked" },
                    { "path": "src/lib.rs", "state": "conflicted" }
                ],
                "merging": false
            })),
        ),
        (
            "gitStatusDetached",
            "GitStatus",
            via::<GitStatus>(json!({
                "repo": true, "branch": null, "upstream": null, "ahead": 0, "behind": 0,
                "files": [], "merging": true
            })),
        ),
        (
            "gitBranches",
            "GitBranch[]",
            via::<Vec<GitBranch>>(json!([
                { "name": "main", "current": true, "remote": false },
                { "name": "origin/main", "current": false, "remote": true }
            ])),
        ),
        (
            "gitLog",
            "GitCommit[]",
            via::<Vec<GitCommit>>(json!([
                commit(OID_B, "Describe the app", 1_700_000_010),
                commit(OID_A, "Initial commit", 1_700_000_000)
            ])),
        ),
        (
            "gitGraphQuery",
            "GitGraphQuery",
            via::<GitGraphQuery>(json!({ "skip": 40, "limit": 40, "refs": ["refs/heads/main"] })),
        ),
        (
            "gitGraphPage",
            "GitGraphPage",
            via::<GitGraphPage>(json!({
                "commits": [
                    { "oid": OID_C, "summary": "Merge feature", "author": "Ada", "time": 1_700_000_040,
                      "parents": [OID_B, OID_A], "email": "ada@example.org",
                      "refs": ["refs/heads/main", "refs/remotes/origin/main"], "signed": false },
                    { "oid": OID_B, "summary": "Describe the app", "author": "Ada", "time": 1_700_000_010,
                      "parents": [OID_A], "email": "ada@example.org", "signed": true },
                    { "oid": OID_A, "summary": "Initial commit", "author": "Ada", "time": 1_700_000_000,
                      "parents": [], "email": "ada@example.org", "refs": ["refs/tags/v1"] }
                ],
                "refs": [
                    { "full": "refs/heads/main", "name": "main", "kind": "local", "target": OID_C,
                      "current": true, "upstream": "origin/main", "ahead": 1, "behind": 0 },
                    { "full": "refs/remotes/origin/main", "name": "origin/main", "kind": "remote", "target": OID_B },
                    { "full": "refs/tags/v1", "name": "v1", "kind": "tag", "target": OID_A, "message": "First release" }
                ],
                "head": OID_C, "detached": false, "more": true
            })),
        ),
        (
            "gitRefDetached",
            "GitRef",
            via::<GitRef>(
                json!({ "full": "HEAD", "name": "HEAD", "kind": "head", "target": OID_B, "current": true }),
            ),
        ),
        (
            "gitChangedFiles",
            "GitChangedFile[]",
            via::<Vec<GitChangedFile>>(json!([
                { "path": "/src/lib.rs", "change": "modified" },
                { "path": "/src/app.rs", "change": "renamed", "from": "/src/main.rs" },
                { "path": "/logo.png", "change": "added", "binary": true },
                { "path": "/docs/old.txt", "change": "deleted" }
            ])),
        ),
        (
            "gitDiff",
            "GitDiff",
            via::<GitDiff>(json!({
                "path": "README.md", "binary": false,
                "hunks": [{ "old_start": 1, "old_lines": 2, "new_start": 1, "new_lines": 3, "lines": [
                    { "kind": "context", "text": "# App" },
                    { "kind": "removed", "text": "first" },
                    { "kind": "added", "text": "first, better" },
                    { "kind": "added", "text": "second" }
                ] }]
            })),
        ),
        (
            "gitWorkingCopy",
            "GitWorkingCopy",
            via::<GitWorkingCopy>(json!({
                "repository": "/Users/me/src/app", "branch": "main", "upstream": "origin/main",
                "ahead": 0, "behind": 2, "head": OID_C, "detached": false, "operation": "merge",
                "files": [
                    { "path": "/README.md", "state": "modified", "staged": "modified", "unstaged": true },
                    { "path": "/src/app.rs", "state": "modified", "from": "/src/main.rs" },
                    { "path": "/vendor/lib", "state": "modified", "kind": "submodule" },
                    { "path": "/notes/todo.md", "state": "untracked" }
                ],
                "truncated": false
            })),
        ),
        (
            "gitTree",
            "GitTreeEntry[]",
            via::<Vec<GitTreeEntry>>(json!([
                { "name": "docs", "path": "/docs", "kind": "dir" },
                { "name": "README.md", "path": "/README.md", "kind": "file", "size": 120, "state": "modified" },
                { "name": "target", "path": "/target", "kind": "dir", "ignored": true },
                { "name": "link", "path": "/link", "kind": "symlink" }
            ])),
        ),
        (
            "gitBlobText",
            "GitBlob",
            via::<GitBlob>(json!({
                "path": "/README.md", "rev": OID_C, "oid": OID_A, "size": 12, "binary": false,
                "media_type": "text/markdown", "text": "# App\nfirst\n", "truncated": false, "lfs_pointer": false
            })),
        ),
        (
            "gitBlobImage",
            "GitBlob",
            via::<GitBlob>(json!({
                "path": "/logo.png", "size": 4, "binary": true, "media_type": "image/png",
                "base64": "iVBORw==", "truncated": false, "lfs_pointer": false
            })),
        ),
        (
            "gitBlame",
            "GitBlame",
            via::<GitBlame>(json!({
                "path": "/README.md", "rev": OID_C, "lines": 3, "binary": false,
                "hunks": [
                    { "start": 1, "lines": 2, "commit": commit(OID_A, "Initial commit", 1_700_000_000), "path": "/README.md", "orig_start": 1 },
                    { "start": 3, "lines": 1, "commit": commit(OID_B, "Describe the app", 1_700_000_010), "path": "/README.md", "orig_start": 3 }
                ]
            })),
        ),
        (
            "gitHistoryQuery",
            "GitHistoryQuery",
            via::<GitHistoryQuery>(
                json!({ "message": "fix", "author": "ada", "path": "/src", "since": 1_700_000_000, "skip": 0, "limit": 50 }),
            ),
        ),
        (
            "gitHistoryPage",
            "GitHistoryPage",
            via::<GitHistoryPage>(json!({
                "hits": [{
                    "commit": { "oid": OID_B, "summary": "Fix the parser", "author": "Ada", "time": 1_700_000_010,
                                "parents": [OID_A], "email": "ada@example.org" },
                    "matched": ["message", "path"], "paths": ["/src/parser.rs"]
                }],
                "more": false, "scanned": 2
            })),
        ),
        (
            "gitReflog",
            "GitReflogEntry[]",
            via::<Vec<GitReflogEntry>>(json!([
                { "name": "HEAD", "index": 0, "old": OID_A, "new": OID_B, "message": "commit: Describe the app",
                  "time": 1_700_000_010, "commit": commit(OID_B, "Describe the app", 1_700_000_010) },
                { "name": "HEAD", "index": 1, "old": null, "new": OID_A, "message": "commit (initial): Initial commit", "time": 1_700_000_000 }
            ])),
        ),
        (
            "gitFileLog",
            "GitFileCommit[]",
            via::<Vec<GitFileCommit>>(json!([
                { "commit": commit(OID_B, "Rename it", 1_700_000_010), "path": "/src/app.rs", "change": "renamed", "from": "/src/main.rs" },
                { "commit": commit(OID_A, "Initial commit", 1_700_000_000), "path": "/src/main.rs", "change": "added" }
            ])),
        ),
        (
            "gitCommitDetails",
            "GitCommitDetails",
            via::<GitCommitDetails>(json!({
                "oid": OID_C, "tree": OID_A, "parents": [OID_B, OID_A], "message": "Merge feature\n",
                "author": { "name": "Ada", "email": "ada@example.org", "time": 1_700_000_040, "offset": 60 },
                "committer": { "name": "Ada", "email": "ada@example.org", "time": 1_700_000_040, "offset": 60 },
                "signed": false
            })),
        ),
        (
            "gitRemotes",
            "GitRemote[]",
            via::<Vec<GitRemote>>(json!([
                { "name": "origin", "url": "https://example.org/app.git" },
                { "name": "backup", "url": "https://example.org/app.git", "push_url": "https://example.org/backup.git" }
            ])),
        ),
        (
            "gitStashes",
            "GitStash[]",
            via::<Vec<GitStash>>(json!([
                { "index": 0, "oid": OID_C, "message": "On main: parked", "time": 1_700_000_050, "branch": "main", "files": ["/stashed.txt"] }
            ])),
        ),
        (
            "gitUndoEntry",
            "GitUndoEntry",
            via::<GitUndoEntry>(json!({
                "id": "1700000060-1", "action": "merge", "summary": "Merged feature into main", "time": 1_700_000_060,
                "refs": [{ "name": "refs/heads/main", "before": OID_B, "after": OID_C }],
                "backups": ["refs/gittailor/backup/1700000060/main"]
            })),
        ),
    ]
}

fn render() -> String {
    let fixtures = fixtures();
    let mut types: Vec<&str> = fixtures
        .iter()
        .map(|(_, t, _)| t.trim_end_matches("[]"))
        .collect();
    types.sort_unstable();
    types.dedup();
    let mut out = String::from(
        "// SPDX-License-Identifier: Apache-2.0\n\
         // Copyright 2026 The GitTailor Authors\n\n\
         // GENERATED by `GT_UPDATE_CONTRACT=1 cargo test -p gt-app --test contract`. Do not edit.\n\
         // Real serde JSON from the Rust types, annotated with the TypeScript types in ./types.ts and\n\
         // those of the kit (@tailor-kit/git-ui/types): the type check of apps/ui fails if they drift apart.\n\n",
    );
    let (kit, own): (Vec<&str>, Vec<&str>) = types.into_iter().partition(|t| t.starts_with("Git"));
    out.push_str(&format!(
        "import type {{ {} }} from \"@tailor-kit/git-ui/types\";\nimport type {{ {} }} from \"./types\";\n",
        kit.join(", "),
        own.join(", ")
    ));
    for (name, ty, value) in fixtures {
        out.push_str(&format!(
            "\nexport const {name}: {ty} = {};\n",
            serde_json::to_string_pretty(&value).unwrap()
        ));
    }
    out
}

#[test]
fn typescript_contract_is_up_to_date() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../apps/ui/src/commands/contract.generated.ts"
    );
    let expected = render();
    if std::env::var_os("GT_UPDATE_CONTRACT").is_some() {
        std::fs::write(path, &expected).unwrap();
        return;
    }
    let actual = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        actual == expected,
        "{path} is stale; run `GT_UPDATE_CONTRACT=1 cargo test -p gt-app --test contract`"
    );
}

/// What the UI sends back must read as the same value.
#[test]
fn values_round_trip_through_json() {
    for (name, _, value) in fixtures() {
        let text = serde_json::to_string(&value).unwrap();
        let back: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(back, value, "{name}");
    }
}
