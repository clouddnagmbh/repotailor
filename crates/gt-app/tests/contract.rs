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

use gt_app::dryrun::DryRun;
use gt_app::git::types::actions::{GitRemote, GitStash, GitUndoEntry};
use gt_app::git::types::files::{GitBlob, GitTreeEntry, GitWorkingCopy};
use gt_app::git::types::graph::{GitChangedFile, GitGraphPage, GitGraphQuery, GitRef};
use gt_app::git::types::history::{GitBlame, GitHistoryPage, GitHistoryQuery, GitReflogEntry};
use gt_app::git::types::plumbing::GitCommitDetails;
use gt_app::git::types::{GitBranch, GitCommit, GitDiff, GitFileCommit, GitStatus};
use gt_app::oplog::{Operation, OperationResult, Recovery, RecoveryChoice};
use gt_app::parking::{ParkedChanges, ParkingSettings, SwitchOutcome};
use gt_app::profiles::{Profile, ProfileList, ResolvedProfile};
use gt_app::radar::ConflictRadar;
use gt_app::rescue::{OutgoingScan, RescueRequest};
use gt_app::signing::{AllowedSigner, GpgKey, SigningCapabilities};
use gt_app::ssh::{
    HostKeyDecision, HostKeyPrompt, KnownHost, SshAgentStatus, SshKey, SshKeyRequest,
};
use gt_app::timemachine::{
    RestorePoint, Snapshot, TimeMachineSettings, TimelinePage, TimelineQuery,
};
use gt_app::undo::UndoState;
use gt_app::workspace::{CloneRequest, FetchIssue, SyncSettings, WorktreeInfo};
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
    all.extend(wave1_fixtures());
    all.extend(wave2_fixtures());
    all
}

/// Wave 2 (interface commit): operation log, time machine, undo, dry run, radar, parking and
/// secret protection.
fn wave2_fixtures() -> Vec<(&'static str, &'static str, Value)> {
    let op = json!({
        "id": "1700000100-1", "action": "merge", "summary": "Merged feature into main",
        "time": 1_700_000_100, "source": "app", "worktree": "main",
        "refs": [{ "name": "refs/heads/main", "before": OID_B, "after": OID_C }],
        "files": ["/src/lib.rs"], "snapshot": "refs/gittailor/snapshots/main/1700000099-1",
        "kit_undo": ["1700000100-000000001-0"], "undoable": true, "interrupted": false
    });
    let undo = json!({
        "id": "1700000200-1", "action": "undo", "summary": "Took back: Merged feature into main",
        "time": 1_700_000_200, "source": "cli", "worktree": "wt-review",
        "refs": [{ "name": "refs/heads/main", "before": OID_C, "after": OID_B }],
        "undoes": "1700000100-1", "undoable": true, "interrupted": false,
        "stale": "main has moved since (a new commit); take that back first."
    });
    let snapshot = json!({
        "id": "1700000099-1", "reference": "refs/gittailor/snapshots/main/1700000099-1",
        "time": 1_700_000_099, "reason": "before-action", "worktree": "main", "commit": OID_A,
        "head": OID_B, "branch": "main", "files": ["/src/lib.rs", "/notes.txt"],
        "skipped": ["/video.mov"], "operation": "1700000100-1"
    });
    let timer = json!({
        "id": "1700000400-1", "reference": "refs/gittailor/snapshots/wt-review/1700000400-1",
        "time": 1_700_000_400, "reason": "timer", "worktree": "wt-review", "commit": OID_C, "files": []
    });
    let graph = json!({
        "commits": [
            { "oid": OID_C, "summary": "Merge feature", "author": "Ada", "time": 1_700_000_100,
              "parents": [OID_B, OID_A], "email": "ada@example.org", "refs": ["refs/heads/main"] }
        ],
        "refs": [{ "full": "refs/heads/main", "name": "main", "kind": "local", "target": OID_C, "current": true }],
        "head": OID_C, "detached": false, "more": false
    });
    let result = json!({
        "message": "Merged feature into main", "operation": op.clone(), "reload": true,
        "outcome": { "outcome": "merged", "oid": OID_C }
    });
    let parked = json!({
        "branch": "feature/login", "worktree": "main",
        "reference": "refs/gittailor/parked/main/feature%2Flogin", "commit": OID_A, "base": OID_B,
        "time": 1_700_000_300, "files": ["/src/login.rs"], "orphaned": false
    });
    let finding = json!({
        "commit": OID_B, "path": "config/app.env", "line": 3, "kind": "AWS access key",
        "snippet": "AWS_ACCESS_KEY_ID=***", "hint": "Revoke the key and read it from the environment."
    });
    vec![
        ("operation", "Operation", via::<Operation>(op.clone())),
        ("operationUndo", "Operation", via::<Operation>(undo.clone())),
        (
            "operationResult",
            "OperationResult",
            via::<OperationResult>(result.clone()),
        ),
        (
            "recovery",
            "Recovery",
            via::<Recovery>(json!({
                "id": "1700000500-1", "action": "switch", "summary": "Switch to main",
                "time": 1_700_000_500, "snapshot": "refs/gittailor/snapshots/main/1700000500-1",
                "steps_done": 0, "changed": true
            })),
        ),
        (
            "recoveryChoices",
            "RecoveryChoice[]",
            serde_json::to_value(vec![RecoveryChoice::Back, RecoveryChoice::Keep]).unwrap(),
        ),
        ("snapshot", "Snapshot", via::<Snapshot>(snapshot)),
        ("snapshotTimer", "Snapshot", via::<Snapshot>(timer)),
        (
            "timelinePage",
            "TimelinePage",
            via::<TimelinePage>(json!({
                "entries": [
                    { "kind": "snapshot", "id": "1700000400-1",
                      "reference": "refs/gittailor/snapshots/wt-review/1700000400-1",
                      "time": 1_700_000_400, "reason": "timer", "worktree": "wt-review", "commit": OID_C, "files": [] },
                    { "kind": "operation", "id": "1700000100-1", "action": "merge", "summary": "Merged feature into main",
                      "time": 1_700_000_100, "source": "app", "worktree": "main",
                      "refs": [{ "name": "refs/heads/main", "before": OID_B, "after": OID_C }],
                      "undoable": true, "interrupted": false },
                    { "kind": "snapshot", "id": "1700000099-1", "reference": "refs/gittailor/snapshots/main/1700000099-1",
                      "time": 1_700_000_099, "reason": "manual", "worktree": "main", "commit": OID_A, "files": ["/a.txt"] }
                ],
                "more": true
            })),
        ),
        (
            "timelineQueries",
            "TimelineQuery[]",
            via::<Vec<TimelineQuery>>(
                json!([{ "limit": 50 }, { "before": 1_700_000_099, "limit": 50 }]),
            ),
        ),
        (
            "restorePoints",
            "RestorePoint[]",
            via::<Vec<RestorePoint>>(json!([
                { "kind": "snapshot", "id": "1700000400-1" },
                { "kind": "operation", "id": "1700000100-1", "before": true },
                { "kind": "operation", "id": "1700000100-1" }
            ])),
        ),
        (
            "timeMachineSettings",
            "TimeMachineSettings",
            serde_json::to_value(TimeMachineSettings::default()).unwrap(),
        ),
        (
            "undoState",
            "UndoState",
            via::<UndoState>(json!({ "undo": op.clone(), "redo": undo })),
        ),
        ("undoStateEmpty", "UndoState", via::<UndoState>(json!({}))),
        (
            "dryRun",
            "DryRun",
            via::<DryRun>(json!({
                "id": "dry-1", "summary": "Merges feature into main",
                "plan": {
                    "action": { "action": "merge", "from": "feature" },
                    "steps": ["Merges feature into main with a merge commit."],
                    "refs": [{ "name": "refs/heads/main", "before": OID_B, "after": "" }],
                    "files": ["/src/lib.rs"], "network": false, "backup": true, "undoable": true, "destructive": false
                },
                "refs": [{ "name": "refs/heads/main", "before": OID_B, "after": OID_C }],
                "graph": graph.clone(),
                "files": [{ "path": "/src/lib.rs", "change": "modified" }],
                "warnings": ["feature is not pushed yet."],
                "exact": true
            })),
        ),
        (
            "dryRunBlocked",
            "DryRun",
            via::<DryRun>(json!({
                "id": "", "summary": "Restore the state of 14:05",
                "refs": [{ "name": "refs/heads/old", "before": null, "after": OID_A }],
                "graph": graph, "left_behind": [OID_C],
                "files": [{ "path": "/README.md", "change": "added" }],
                "conflicts": ["/README.md"],
                "blocked": { "reason": "local-changes", "message": "README.md changed since; save it as a snapshot first." },
                "exact": false
            })),
        ),
        (
            "conflictRadar",
            "ConflictRadar",
            via::<ConflictRadar>(json!({
                "branch": "feature",
                "forecasts": [
                    { "target": { "kind": "upstream" }, "reference": "refs/remotes/origin/feature",
                      "ours": OID_B, "theirs": OID_B, "base": OID_B, "up_to_date": true, "fast_forward": false,
                      "files": [], "conflicts": 0 },
                    { "target": { "kind": "default-branch" }, "reference": "refs/remotes/origin/main",
                      "ours": OID_B, "theirs": OID_C, "base": OID_A, "up_to_date": false, "fast_forward": false,
                      "files": [
                          { "path": "/src/lib.rs", "semantic": false, "clean": 2, "conflicts": ["lines 10-14"] },
                          { "path": "/README.md", "semantic": false, "clean": 1, "conflicts": [] }
                      ],
                      "conflicts": 1, "uncommitted": ["/README.md"] },
                    { "target": { "kind": "pull-request", "number": 42, "title": "Faster graph" },
                      "reference": "refs/gittailor/review/github/42", "ours": OID_B, "theirs": OID_A,
                      "up_to_date": false, "fast_forward": false, "files": [], "conflicts": 0 }
                ],
                "computed": 1_700_000_600, "pending": false,
                "problems": ["origin/HEAD is not set; compared with main."]
            })),
        ),
        (
            "conflictRadarEmpty",
            "ConflictRadar",
            via::<ConflictRadar>(json!({ "forecasts": [], "computed": 0, "pending": true })),
        ),
        (
            "parkedChanges",
            "ParkedChanges[]",
            via::<Vec<ParkedChanges>>(json!([parked.clone()])),
        ),
        (
            "parkingSettings",
            "ParkingSettings",
            serde_json::to_value(ParkingSettings::default()).unwrap(),
        ),
        (
            "switchOutcome",
            "SwitchOutcome",
            via::<SwitchOutcome>(json!({
                "result": result, "parked": parked.clone(), "restored": parked, "conflicts": ["/src/login.rs"]
            })),
        ),
        (
            "outgoingScan",
            "OutgoingScan",
            via::<OutgoingScan>(json!({
                "branch": "feature", "upstream": "refs/remotes/origin/feature",
                "commits": [commit(OID_B, "Add config", 1_700_000_010)], "findings": [finding.clone()]
            })),
        ),
        (
            "rescueRequest",
            "RescueRequest",
            via::<RescueRequest>(json!({ "findings": [finding], "replacement": "REDACTED" })),
        ),
    ]
}

/// Wave 1 (interface commit): the types of SSH, profiles, signing and the workspace.
fn wave1_fixtures() -> Vec<(&'static str, &'static str, Value)> {
    let key = json!({
        "id": "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s", "name": "id_ed25519",
        "path": "/Users/me/.ssh/id_ed25519", "kind": "ed25519", "comment": "me@laptop",
        "public_key": "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl me@laptop",
        "encrypted": true, "in_agent": false, "passphrase_saved": true
    });
    let profile = json!({
        "id": "work", "name": "Work", "identity": { "name": "Ada Lovelace", "email": "ada@acme.example" },
        "ssh_key": "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s",
        "signing": { "format": "ssh", "key": "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s", "sign_commits": true },
        "rules": [
            { "kind": "folder", "path": "~/src/acme" },
            { "kind": "remote", "host": "github.com", "owner": "acme" },
            { "kind": "remote", "host": "git.acme.example" }
        ]
    });
    let personal = json!({
        "id": "personal", "name": "Personal", "identity": { "name": "Ada", "email": "ada@home.example" }, "rules": []
    });
    vec![
        ("sshKey", "SshKey", via::<SshKey>(key.clone())),
        (
            "sshAgent",
            "SshAgentStatus",
            via::<SshAgentStatus>(
                json!({ "source": "openssh", "fingerprints": ["SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s"] }),
            ),
        ),
        (
            "sshKeyRequest",
            "SshKeyRequest",
            via::<SshKeyRequest>(
                json!({ "name": "id_ed25519_work", "kind": "ed25519", "comment": "work", "passphrase": "correct horse", "remember": true }),
            ),
        ),
        (
            "sshKeyRequestPlain",
            "SshKeyRequest",
            via::<SshKeyRequest>(
                json!({ "name": "id_rsa_old", "kind": "rsa", "comment": "", "remember": false }),
            ),
        ),
        (
            "knownHosts",
            "KnownHost[]",
            via::<Vec<KnownHost>>(json!([
                { "host": "github.com", "key_type": "ssh-ed25519", "fingerprint": "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU", "hashed": false },
                { "host": "|1|F1E1KeoE/eEWhi10WpGv4OdiO6Y=|3988QV0VE8wmZL7suNrYQLITLCg=", "key_type": "ecdsa-sha2-nistp256", "fingerprint": "SHA256:p2QAMXNIC1TJYWeIOttrVc98/R1BUFWu3/LiyKgUfQM", "hashed": true }
            ])),
        ),
        (
            "hostKeyPrompts",
            "HostKeyPrompt[]",
            via::<Vec<HostKeyPrompt>>(json!([
                { "id": "p1", "host": "git.acme.example", "key_type": "ssh-ed25519", "fingerprint": "SHA256:abc", "problem": "unknown" },
                { "id": "p2", "host": "github.com", "key_type": "ssh-ed25519", "fingerprint": "SHA256:new", "problem": "changed", "previous_fingerprint": "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU" }
            ])),
        ),
        (
            "hostKeyDecisions",
            "HostKeyDecision[]",
            serde_json::to_value(vec![
                HostKeyDecision::TrustOnce,
                HostKeyDecision::TrustAlways,
                HostKeyDecision::Reject,
            ])
            .unwrap(),
        ),
        ("profile", "Profile", via::<Profile>(profile.clone())),
        (
            "profileList",
            "ProfileList",
            via::<ProfileList>(
                json!({ "profiles": [profile.clone(), personal.clone()], "default_id": "personal" }),
            ),
        ),
        (
            "profileListEmpty",
            "ProfileList",
            via::<ProfileList>(json!({ "profiles": [] })),
        ),
        (
            "resolvedProfiles",
            "ResolvedProfile[]",
            via::<Vec<ResolvedProfile>>(json!([
                { "profile": profile, "reason": "remote" },
                { "profile": personal, "reason": "default" },
                { "reason": "none" }
            ])),
        ),
        (
            "signingCapabilities",
            "SigningCapabilities",
            via::<SigningCapabilities>(
                json!({ "gpg": { "program": "/opt/homebrew/bin/gpg", "version": "2.4.7" }, "allowed_signers_file": "/Users/me/.ssh/allowed_signers" }),
            ),
        ),
        (
            "signingCapabilitiesNoGpg",
            "SigningCapabilities",
            via::<SigningCapabilities>(
                json!({ "allowed_signers_file": "C:/Users/me/.ssh/allowed_signers" }),
            ),
        ),
        (
            "gpgKeys",
            "GpgKey[]",
            via::<Vec<GpgKey>>(json!([
                { "fingerprint": "AAAA1111BBBB2222CCCC3333DDDD4444EEEE5555", "user_ids": ["Ada Lovelace <ada@acme.example>"], "expires": 1_800_000_000 },
                { "fingerprint": "5555EEEE4444DDDD3333CCCC2222BBBB1111AAAA", "user_ids": ["Ada <ada@home.example>"] }
            ])),
        ),
        (
            "allowedSigners",
            "AllowedSigner[]",
            via::<Vec<AllowedSigner>>(json!([
                { "principal": "ada@acme.example", "public_key": "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl" }
            ])),
        ),
        (
            "worktrees",
            "WorktreeInfo[]",
            via::<Vec<WorktreeInfo>>(json!([
                { "path": "/Users/me/src/app", "branch": "main", "head": "1111111111111111111111111111111111111111", "main": true, "locked": false, "missing": false },
                { "path": "/Users/me/src/app-review", "head": "2222222222222222222222222222222222222222", "main": false, "locked": true, "missing": false }
            ])),
        ),
        (
            "fetchIssues",
            "FetchIssue[]",
            via::<Vec<FetchIssue>>(json!([
                { "id": "/Users/me/src/app", "message": "cannot fetch from github.com: could not resolve host" }
            ])),
        ),
        (
            "syncSettings",
            "SyncSettings",
            via::<SyncSettings>(json!({ "background_fetch": true, "interval_secs": 300 })),
        ),
        (
            "cloneRequest",
            "CloneRequest",
            via::<CloneRequest>(
                json!({ "url": "git@github.com:acme/app.git", "parent": "/Users/me/src", "name": "app", "branch": "main" }),
            ),
        ),
        (
            "cloneRequestMinimal",
            "CloneRequest",
            via::<CloneRequest>(json!({ "url": "https://github.com/acme/app.git" })),
        ),
    ]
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
