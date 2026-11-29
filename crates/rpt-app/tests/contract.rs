// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Contract between the Rust command layer and the TypeScript UI (pattern from RequestTailor).
//!
//! Serializes one value of every variant the UI receives or sends and writes them, annotated
//! with their TypeScript types, to `apps/ui/src/commands/contract.generated.ts`. The type check
//! of `apps/ui` then fails if `types.ts` no longer matches the JSON. This test fails if the
//! committed file is stale; regenerate with
//! `RPT_UPDATE_CONTRACT=1 cargo test -p rpt-app --test contract`.
//!
//! The Git part (wave 0, G-11) is the wire types of `tk-git-types` that the read commands return,
//! annotated with the kit's TypeScript types (`@tailor-kit/git-ui/types`), so the kit's views and
//! the Rust core cannot drift apart. Each fixture is read as its Rust type first (the JSON must be
//! a value of that type) and written back with serde, so optional fields appear as the core
//! really writes them.

use rpt_app::ai::{AiPolicy, AiPreview, AiSettings, AiTask, AiTaskEvent, AiTaskResult};
use rpt_app::branches_overview::BranchOverview;
use rpt_app::dryrun::DryRun;
use rpt_app::flow::{FlowConfig, FlowRequest};
use rpt_app::git::types::actions::{GitRemote, GitStash, GitUndoEntry};
use rpt_app::git::types::files::{GitBlob, GitTreeEntry, GitWorkingCopy};
use rpt_app::git::types::graph::{GitChangedFile, GitGraphPage, GitGraphQuery, GitRef};
use rpt_app::git::types::history::{GitBlame, GitHistoryPage, GitHistoryQuery, GitReflogEntry};
use rpt_app::git::types::plumbing::GitCommitDetails;
use rpt_app::git::types::{GitBranch, GitCommit, GitDiff, GitFileCommit, GitStatus};
use rpt_app::gitcmd::{CommandParse, CommandPlan, CommandStep};
use rpt_app::groups::RepoGroup;
use rpt_app::hooks::{ExternalTool, HookEnvironment, HookInfo, HookOutput, HookRun, OpenTarget};
use rpt_app::hosts::{DetectedHost, HostConfig};
use rpt_app::lease::{ForcePushPlan, ForcePushRequest, ProtectedBranches};
use rpt_app::lfs::{LfsProgress, LfsStatus};
use rpt_app::lockfile::{LockfileOutput, RegeneratePlan};
use rpt_app::maintenance::{
    BranchReport, CleanupRequest, HealthReport, LargeFileQuery, LargeFiles,
};
use rpt_app::open::DeepLink;
use rpt_app::oplog::{Operation, OperationResult, Recovery, RecoveryChoice};
use rpt_app::parking::{ParkedChanges, ParkingSettings, SwitchOutcome};
use rpt_app::plugins::{DifferChoice, PluginInfo, StructureDiff, StructureDiffRequest};
use rpt_app::practice::{LessonInfo, PracticeSession, PracticeStarted};
use rpt_app::profiles::{Profile, ProfileList, ResolvedProfile};
use rpt_app::radar::ConflictRadar;
use rpt_app::rebase::{RebaseOutcome, RebaseProgress, RebaseRequest, RebaseTodo};
use rpt_app::rescue::{OutgoingScan, RescueRequest};
use rpt_app::signing::{AllowedSigner, GpgKey, SigningCapabilities};
use rpt_app::ssh::{
    HostKeyDecision, HostKeyPrompt, KnownHost, SshAgentStatus, SshKey, SshKeyRequest,
};
use rpt_app::stacks::{StackList, StackPullRequest};
use rpt_app::stats::{ActivityStats, AuthorStats, ChurnStats, StatsQuery, TabActivity};
use rpt_app::submodules::{
    SparseCheckout, SubmoduleAdd, SubmoduleInfo, SubmoduleUpdate, WorktreeAdd,
};
use rpt_app::sync_overview::SyncOverview;
use rpt_app::team::{RuleViolation, TeamRules, TeamRulesState};
use rpt_app::timemachine::{
    RestorePoint, Snapshot, TimeMachineSettings, TimelinePage, TimelineQuery,
};
use rpt_app::undo::UndoState;
use rpt_app::workspace::{CloneRequest, FetchIssue, SyncSettings, TerminalSettings, WorktreeInfo};
use rpt_app::{AppError, RepoSet, RepoTab};
use rpt_terminal::{TerminalEvent, TerminalSession, TerminalSpawn};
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
    all.extend(wave3_fixtures());
    all.extend(wave4_fixtures());
    all.extend(wave7_fixtures());
    all.extend(wave8_fixtures());
    all.extend(wave8_back_fixtures());
    all
}

/// Wave 2 (interface commit): operation log, time machine, undo, dry run, radar, parking and
/// secret protection.
fn wave2_fixtures() -> Vec<(&'static str, &'static str, Value)> {
    let op = json!({
        "id": "1700000100-1", "action": "merge", "summary": "Merged feature into main",
        "time": 1_700_000_100, "source": "app", "worktree": "main",
        "refs": [{ "name": "refs/heads/main", "before": OID_B, "after": OID_C }],
        "files": ["/src/lib.rs"], "snapshot": "refs/repotailor/snapshots/main/1700000099-1",
        "kit_undo": ["1700000100-000000001-0"], "undoable": true, "interrupted": false
    });
    let undo = json!({
        "id": "1700000200-1", "action": "undo", "summary": "Took back: Merged feature into main",
        "time": 1_700_000_200, "source": "mcp", "actor": "agent:claude-code#3", "worktree": "wt-review",
        "refs": [{ "name": "refs/heads/main", "before": OID_C, "after": OID_B }],
        "undoes": "1700000100-1", "undoable": true, "interrupted": false,
        "stale": "main has moved since (a new commit); take that back first."
    });
    let snapshot = json!({
        "id": "1700000099-1", "reference": "refs/repotailor/snapshots/main/1700000099-1",
        "time": 1_700_000_099, "reason": "before-action", "worktree": "main", "commit": OID_A,
        "head": OID_B, "branch": "main", "files": ["/src/lib.rs", "/notes.txt"],
        "skipped": ["/video.mov"], "operation": "1700000100-1"
    });
    let timer = json!({
        "id": "1700000400-1", "reference": "refs/repotailor/snapshots/wt-review/1700000400-1",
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
        "reference": "refs/repotailor/parked/main/feature%2Flogin", "commit": OID_A, "base": OID_B,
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
                "time": 1_700_000_500, "snapshot": "refs/repotailor/snapshots/main/1700000500-1",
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
                      "reference": "refs/repotailor/snapshots/wt-review/1700000400-1",
                      "time": 1_700_000_400, "reason": "timer", "worktree": "wt-review", "commit": OID_C, "files": [] },
                    { "kind": "operation", "id": "1700000100-1", "action": "merge", "summary": "Merged feature into main",
                      "time": 1_700_000_100, "source": "app", "worktree": "main",
                      "refs": [{ "name": "refs/heads/main", "before": OID_B, "after": OID_C }],
                      "undoable": true, "interrupted": false },
                    { "kind": "snapshot", "id": "1700000099-1", "reference": "refs/repotailor/snapshots/main/1700000099-1",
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
                      "reference": "refs/repotailor/review/github/42", "ours": OID_B, "theirs": OID_A,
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
        ],
        "extensions": { "assistant": { "mode": "review", "limits": [1, 2.5] }, "x-1": null }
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
                "backups": ["refs/repotailor/backup/1700000060/main"]
            })),
        ),
    ]
}

/// Wave 3 (interface commit): rebase, force push with lease, stacks and git-flow, submodules,
/// LFS, hooks and tools, plugins and structure diff, more hosts.
fn wave3_fixtures() -> Vec<(&'static str, &'static str, Value)> {
    let op = json!({
        "id": "1700001000-1", "action": "rebase", "summary": "Rebased feature onto main",
        "time": 1_700_001_000, "source": "app", "worktree": "main",
        "refs": [{ "name": "refs/heads/feature", "before": OID_A, "after": OID_C }],
        "snapshot": "refs/repotailor/snapshots/main/1700000999-1",
        "undoable": true, "interrupted": false
    });
    let result = json!({ "message": "Rebased feature onto main", "operation": op, "reload": true });
    let progress = json!({
        "branch": "feature", "onto": OID_B, "orig_head": OID_A,
        "done": [{ "kind": "pick", "commit": OID_A }],
        "todo": [{ "kind": "squash", "commit": OID_C, "message": "Parser, squashed" }],
        "stopped_at": OID_C, "stop": "conflict", "conflicts": ["/src/parse.rs"],
        "message": "Parser, squashed"
    });
    let pr = json!({ "number": 7, "url": "https://github.com/acme/app/pull/7", "state": "open", "base": "feature/api" });
    let submodule = json!({
        "name": "kit", "path": "/kit", "url": "https://github.com/acme/kit.git", "branch": "main",
        "recorded": OID_A, "checked_out": OID_B, "state": "other-commit",
        "nested": [{ "name": "vendor", "path": "/vendor", "url": "../vendor.git", "state": "uninitialized" }]
    });
    let node = json!({
        "change": "changed", "label": "dependencies.serde", "address": "/dependencies/serde",
        "old": { "start": 12, "end": 12 }, "new": { "start": 12, "end": 12 },
        "before": "\"1.0.200\"", "after": "\"1.0.210\""
    });
    let choice = json!({ "plugin": "structure", "differ": "json", "title": "JSON structure" });
    let host = json!({ "host": "git.example.com:3000", "kind": "gitea", "api": "https://git.example.com:3000/api/v1" });
    vec![
        (
            "rebaseRequest",
            "RebaseRequest",
            via::<RebaseRequest>(json!({
                "branch": "feature", "onto": "main", "upstream": OID_B,
                "steps": [
                    { "kind": "pick", "commit": OID_A },
                    { "kind": "reword", "commit": OID_B, "message": "Better name" },
                    { "kind": "fixup", "commit": OID_C },
                    { "kind": "drop", "commit": OID_A }
                ],
                "autosquash": true, "allow_published": true
            })),
        ),
        (
            "rebaseRequestPlain",
            "RebaseRequest",
            via::<RebaseRequest>(json!({ "onto": "origin/main" })),
        ),
        (
            "rebaseTodo",
            "RebaseTodo",
            via::<RebaseTodo>(json!({
                "branch": "feature", "onto": OID_B, "base": OID_C,
                "items": [
                    { "step": { "kind": "pick", "commit": OID_A }, "subject": "Add parser",
                      "author": "Ada", "time": 1_700_000_010, "published": true },
                    { "step": { "kind": "fixup", "commit": OID_C }, "subject": "fixup! Add parser",
                      "author": "Ada", "time": 1_700_000_020, "fixup_of": OID_A, "published": false }
                ],
                "protected": "main is protected; its published commits are not rewritten."
            })),
        ),
        (
            "rebaseProgress",
            "RebaseProgress",
            via::<RebaseProgress>(progress.clone()),
        ),
        (
            "rebaseOutcome",
            "RebaseOutcome",
            via::<RebaseOutcome>(json!({ "result": result.clone(), "stopped": progress })),
        ),
        (
            "protectedBranches",
            "ProtectedBranches",
            serde_json::to_value(rpt_app::lease::ProtectedBranches::default_set()).unwrap(),
        ),
        (
            "protectedBranchesOwn",
            "ProtectedBranches",
            via::<ProtectedBranches>(json!({ "patterns": ["prod-*"], "source": "repository" })),
        ),
        (
            "forcePushRequest",
            "ForcePushRequest",
            via::<ForcePushRequest>(json!({ "branch": "feature", "expect": OID_A })),
        ),
        (
            "forcePushPlan",
            "ForcePushPlan",
            via::<ForcePushPlan>(json!({
                "branch": "feature", "remote": "origin", "remote_ref": "refs/heads/feature",
                "expect": OID_A, "local": OID_C,
                "overwritten": [commit(OID_A, "Add parser", 1_700_000_010)], "integrated": true,
                "plan": {
                    "action": { "action": "push" },
                    "steps": ["Replaces feature on origin (expected at 1111111)."],
                    "refs": [{ "name": "refs/remotes/origin/feature", "before": OID_A, "after": OID_C }],
                    "network": true, "backup": true, "undoable": true, "destructive": true
                }
            })),
        ),
        (
            "stackList",
            "StackList",
            via::<StackList>(json!({
                "stacks": [{
                    "trunk": "main",
                    "branches": [
                        { "name": "feature/api", "base": OID_A, "tip": OID_B, "commits": 2,
                          "needs_restack": false, "published": true, "behind_remote": 0, "pull_request": pr.clone() },
                        { "name": "feature/ui", "parent": "feature/api", "base": OID_A, "tip": OID_C, "commits": 1,
                          "needs_restack": true, "published": false, "behind_remote": 0 }
                    ]
                }],
                "problems": ["feature/old: its parent feature/gone no longer exists."]
            })),
        ),
        (
            "stackPullRequests",
            "StackPullRequest[]",
            via::<Vec<StackPullRequest>>(json!([pr])),
        ),
        (
            "flowConfig",
            "FlowConfig",
            serde_json::to_value(FlowConfig::default()).unwrap(),
        ),
        (
            "flowRequest",
            "FlowRequest",
            via::<FlowRequest>(
                json!({ "kind": "release", "name": "1.2.0", "message": "Release 1.2.0" }),
            ),
        ),
        (
            "submodules",
            "SubmoduleInfo[]",
            via::<Vec<SubmoduleInfo>>(json!([submodule])),
        ),
        (
            "submoduleUpdate",
            "SubmoduleUpdate",
            via::<SubmoduleUpdate>(json!({ "paths": ["/kit"], "init": true, "recursive": true })),
        ),
        (
            "submoduleAdd",
            "SubmoduleAdd",
            via::<SubmoduleAdd>(
                json!({ "url": "git@github.com:acme/kit.git", "path": "/kit", "branch": "main" }),
            ),
        ),
        (
            "sparseCheckout",
            "SparseCheckout",
            via::<SparseCheckout>(
                json!({ "enabled": true, "cone": true, "patterns": ["apps/ui", "crates"] }),
            ),
        ),
        (
            "worktreeAdd",
            "WorktreeAdd",
            via::<WorktreeAdd>(
                json!({ "path": "/work/app-review", "branch": "main", "new_branch": "review" }),
            ),
        ),
        (
            "lfsStatus",
            "LfsStatus",
            via::<LfsStatus>(json!({
                "enabled": true, "patterns": ["*.psd", "assets/**"],
                "files": [{ "path": "/assets/logo.psd",
                            "pointer": { "oid": "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393", "size": 12_345 },
                            "downloaded": true, "checked_out": false }],
                "endpoint": "https://github.com/acme/app.git/info/lfs"
            })),
        ),
        (
            "lfsProgress",
            "LfsProgress",
            via::<LfsProgress>(json!({
                "direction": "download", "files_done": 1, "files": 3, "bytes_done": 1024,
                "bytes": 4096, "current": "/assets/logo.psd"
            })),
        ),
        (
            "hookEnvironment",
            "HookEnvironment",
            via::<HookEnvironment>(json!({
                "hooks_path": "C:\\work\\app\\.husky", "shell": "C:\\Program Files\\Git\\bin\\sh.exe"
            })),
        ),
        (
            "hookEnvironmentNoShell",
            "HookEnvironment",
            via::<HookEnvironment>(json!({
                "hooks_path": "C:\\work\\app\\.git\\hooks",
                "problem": "pre-commit and pre-push need sh from Git for Windows, which is not installed."
            })),
        ),
        (
            "hooks",
            "HookInfo[]",
            via::<Vec<HookInfo>>(
                json!([{ "name": "pre-commit", "path": "/work/app/.git/hooks/pre-commit", "runnable": true }]),
            ),
        ),
        (
            "hookRuns",
            "HookRun[]",
            via::<Vec<HookRun>>(json!([
                { "id": "r1", "name": "commit-msg", "started": 1_700_000_000_000_i64, "duration_ms": 120,
                  "exit_code": 1, "output": "subject too long\n", "action": "commit", "cancelled": false },
                { "id": "r2", "name": "pre-push", "started": 1_700_000_100_000_i64, "duration_ms": 30_000,
                  "output": "running tests…\n", "action": "push", "cancelled": true }
            ])),
        ),
        (
            "hookOutput",
            "HookOutput",
            via::<HookOutput>(json!({ "run": "r1", "line": "subject too long", "stderr": true })),
        ),
        (
            "externalTools",
            "ExternalTool[]",
            via::<Vec<ExternalTool>>(json!([
                { "kind": "diff", "name": "ksdiff", "command": "ksdiff \"$LOCAL\" \"$REMOTE\"", "configured": true },
                { "kind": "merge", "name": "vscode", "command": "code --wait --merge \"$REMOTE\" \"$LOCAL\" \"$BASE\" \"$MERGED\"", "configured": false }
            ])),
        ),
        (
            "openTarget",
            "OpenTarget",
            via::<OpenTarget>(json!("folder")),
        ),
        (
            "plugins",
            "PluginInfo[]",
            via::<Vec<PluginInfo>>(json!([
                { "id": "structure", "name": "Structure diff", "version": "1.0.0", "api": 1,
                  "description": "JSON, YAML, XML, CSV, TOML and code as structure.", "license": "Apache-2.0",
                  "enabled": true, "bundled": true,
                  "contributes": { "differ": [{ "id": "json", "title": "JSON structure", "patterns": ["*.json"] }] } },
                { "id": "lockfile", "name": "Lockfile merge", "version": "1.0.0", "api": 1,
                  "description": "Merges lockfiles entry by entry.", "license": "Apache-2.0",
                  "enabled": false, "bundled": true,
                  "contributes": { "merger": [{ "id": "npm", "title": "package-lock.json", "patterns": ["**/package-lock.json"] }] },
                  "problem": "Needs plugin API 2; this RepoTailor has 1." }
            ])),
        ),
        (
            "differChoices",
            "DifferChoice[]",
            via::<Vec<DifferChoice>>(json!([choice.clone()])),
        ),
        (
            "structureDiffRequest",
            "StructureDiffRequest",
            via::<StructureDiffRequest>(
                json!({ "from": "HEAD", "path": "/package.json", "differ": choice }),
            ),
        ),
        (
            "structureDiff",
            "StructureDiff",
            via::<StructureDiff>(json!({
                "path": "/package.json", "plugin": "structure", "differ": "json",
                "nodes": [
                    { "change": "changed", "label": "dependencies", "address": "/dependencies", "children": [node] },
                    { "change": "reformatted", "label": "scripts", "address": "/scripts" },
                    { "change": "moved", "label": "name", "address": "/name",
                      "old": { "start": 2, "end": 2 }, "new": { "start": 5, "end": 5 } }
                ]
            })),
        ),
        (
            "structureDiffFallback",
            "StructureDiff",
            via::<StructureDiff>(json!({
                "path": "/big.json", "plugin": "structure", "differ": "json", "nodes": [],
                "fallback": "The structure plugin ran out of time; showing lines."
            })),
        ),
        (
            "hostConfigs",
            "HostConfig[]",
            via::<Vec<HostConfig>>(json!([host])),
        ),
        (
            "detectedHost",
            "DetectedHost",
            via::<DetectedHost>(json!({
                "kind": "azure", "host": "dev.azure.com", "api": "https://dev.azure.com/acme",
                "project": "acme/app/app", "has_token": false
            })),
        ),
    ]
}

/// Wave 8, "back": the previous branch.
fn wave8_back_fixtures() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        (
            "previousBranch",
            "PreviousBranch",
            via::<rpt_app::back::PreviousBranch>(json!({
                "name": "feature/login", "detached": false, "target": "feature/login", "exists": true
            })),
        ),
        (
            "previousDetached",
            "PreviousBranch",
            via::<rpt_app::back::PreviousBranch>(json!({
                "name": "1a2b3c4", "detached": true, "target": OID_A, "exists": false
            })),
        ),
    ]
}

/// Wave 7 (interface commit): the built-in terminal, repository groups, "open in RepoTailor" links
/// and regenerating lockfiles.
fn wave7_fixtures() -> Vec<(&'static str, &'static str, Value)> {
    let session = json!({
        "id": "t-1700003000-1", "worktree": "/Users/me/src/app", "shell": "/bin/zsh",
        "size": { "rows": 24, "cols": 80 }, "started": 1_700_003_000
    });
    vec![
        (
            "repoSetWithGroups",
            "RepoSet",
            via::<RepoSet>(json!({
                "tabs": [
                    { "id": "/Users/me/src/app", "name": "app", "location": "~/src/app", "linked": false }
                ],
                "active": "/Users/me/src/app",
                "groups": [
                    { "id": "g-1700003000000", "name": "Client work",
                      "repos": ["/Users/me/src/app", "/Users/me/src/closed"], "collapsed": true },
                    { "id": "g-1700003000001", "name": "Libraries", "repos": [] }
                ]
            })),
        ),
        (
            "repoGroup",
            "RepoGroup",
            via::<RepoGroup>(json!({
                "id": "g-1700003000000", "name": "Client work", "repos": ["/Users/me/src/app"], "collapsed": false
            })),
        ),
        (
            "terminalSettings",
            "TerminalSettings",
            via::<TerminalSettings>(json!({ "enabled": true, "shell": "/bin/zsh", "font_size": 14 })),
        ),
        (
            "terminalSpawn",
            "TerminalSpawn",
            via::<TerminalSpawn>(json!({
                "worktree": "/Users/me/src/app", "shell": "/bin/fish", "size": { "rows": 30, "cols": 120 }
            })),
        ),
        (
            "terminalSpawnDefault",
            "TerminalSpawn",
            via::<TerminalSpawn>(json!({ "worktree": "/Users/me/src/app", "size": { "rows": 24, "cols": 80 } })),
        ),
        ("terminalSession", "TerminalSession", via::<TerminalSession>(session.clone())),
        (
            "terminalSessionExited",
            "TerminalSession",
            via::<TerminalSession>({
                let mut v = session;
                v["exited"] = json!(0);
                v
            }),
        ),
        (
            "terminalEvents",
            "TerminalEvent[]",
            serde_json::to_value(vec![
                via::<TerminalEvent>(json!({ "kind": "output", "session": "t-1700003000-1", "data": "aGVsbG8K" })),
                via::<TerminalEvent>(json!({ "kind": "exit", "session": "t-1700003000-1", "code": 0 })),
                via::<TerminalEvent>(json!({ "kind": "changed", "session": "t-1700003000-1" })),
            ])
            .unwrap(),
        ),
        (
            "deepLinks",
            "DeepLink[]",
            serde_json::to_value(vec![
                via::<DeepLink>(json!({ "kind": "open", "path": "/Users/me/src/app" })),
                via::<DeepLink>(json!({ "kind": "clone", "url": "https://github.com/clouddnagmbh/repotailor-sample.git" })),
            ])
            .unwrap(),
        ),
        (
            "regeneratePlan",
            "RegeneratePlan",
            via::<RegeneratePlan>(json!({
                "path": "/web/package-lock.json", "kind": "npm",
                "command": ["npm", "install", "--package-lock-only"], "cwd": "/Users/me/src/app/web"
            })),
        ),
        (
            "regeneratePlanOverridden",
            "RegeneratePlan",
            via::<RegeneratePlan>(json!({
                "path": "/Cargo.lock", "kind": "cargo",
                "command": ["cargo", "generate-lockfile", "--offline"], "cwd": "/Users/me/src/app",
                "overridden": true
            })),
        ),
        (
            "lockfileOutput",
            "LockfileOutput",
            via::<LockfileOutput>(json!({ "path": "/package-lock.json", "data": "added 2 packages\n" })),
        ),
    ]
}

/// Wave 8 (interface commit): the branch switcher, remote versus local and local statistics.
fn wave8_fixtures() -> Vec<(&'static str, &'static str, Value)> {
    let commit = |id: &str, summary: &str, author: &str, unix: i64| json!({ "id": id, "summary": summary, "author": author, "unix": unix });
    vec![
        (
            "branchOverviews",
            "BranchOverview[]",
            serde_json::to_value(vec![
                via::<BranchOverview>(json!({
                    "name": "main", "kind": "local", "upstream": "origin/main", "ahead": 0, "behind": 0,
                    "last_used": 1_700_000_000, "last_commit": { "unix": 1_699_990_000, "author": "Ada Lovelace" },
                    "current": true
                })),
                via::<BranchOverview>(json!({
                    "name": "feature/login", "kind": "local", "upstream": "origin/feature/login", "ahead": 2, "behind": 1,
                    "parked": 3, "last_commit": { "unix": 1_699_900_000, "author": "Grace Hopper" }, "current": false, "previous": true
                })),
                via::<BranchOverview>(json!({
                    "name": "origin/feature/search", "kind": "remote", "ahead": 0, "behind": 0,
                    "last_commit": { "unix": 1_699_800_000, "author": "Grace Hopper" }, "current": false
                })),
            ])
            .unwrap(),
        ),
        (
            "syncOverview",
            "SyncOverview",
            via::<SyncOverview>(json!({
                "branch": "main", "upstream": "origin/main", "ahead": 2, "behind": 3,
                "incoming": [commit(OID_C, "Fix the login redirect", "Grace Hopper", 1_699_999_000)],
                "outgoing": [commit(OID_B, "Rename the config key", "Ada Lovelace", 1_699_999_500)],
                "base": OID_A, "touched_both": ["/src/login.rs"], "fetched_at": 1_699_999_988
            })),
        ),
        (
            "syncOverviewNoUpstream",
            "SyncOverview",
            via::<SyncOverview>(json!({
                "branch": "feature/x", "ahead": 0, "behind": 0, "incoming": [], "outgoing": [], "touched_both": []
            })),
        ),
        (
            "statsQuery",
            "StatsQuery",
            via::<StatsQuery>(json!({ "path": "/src", "since": 1_690_000_000, "until": 1_700_000_000 })),
        ),
        ("statsQueryAll", "StatsQuery", via::<StatsQuery>(json!({}))),
        (
            "activityStats",
            "ActivityStats",
            via::<ActivityStats>(json!({
                "total": 9, "days": [{ "day": "2023-11-13", "commits": 4 }, { "day": "2023-11-14", "commits": 5 }],
                "weekdays": [4, 5, 0, 0, 0, 0, 0],
                "hours": [0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                "first": 1_699_900_000, "last": 1_700_000_000
            })),
        ),
        (
            "tabActivity",
            "TabActivity",
            via::<TabActivity>(json!({ "total": 3, "days": [0, 1, 0, 2] })),
        ),
        (
            "authorStats",
            "AuthorStats",
            via::<AuthorStats>(json!({
                "total": 9, "authors": [
                    { "name": "Ada Lovelace", "email": "ada@example.org", "commits": 6 },
                    { "name": "Grace Hopper", "email": "grace@example.org", "commits": 3 }
                ]
            })),
        ),
        (
            "churnStats",
            "ChurnStats",
            via::<ChurnStats>(json!({
                "files": [{ "path": "/src/lib.rs", "commits": 6, "added": 140, "removed": 52, "last_change": 1_699_999_000 }],
                "truncated": true
            })),
        ),
    ]
}

/// Wave 4 (interface commit): paste a Git command, repository maintenance, the practice ground,
/// team rules, the AI basics.
fn wave4_fixtures() -> Vec<(&'static str, &'static str, Value)> {
    let op = json!({
        "id": "1700002000-1", "action": "delete-branch", "summary": "Deleted 2 merged branches",
        "time": 1_700_002_000, "source": "cli", "worktree": "main",
        "refs": [{ "name": "refs/heads/old", "before": OID_A, "after": null }],
        "snapshot": "refs/repotailor/snapshots/main/1700001999-1",
        "undoable": true, "interrupted": false
    });
    let result = json!({ "message": "Deleted 2 merged branches", "operation": op, "reload": true });
    let session = json!({
        "lesson": "merge-conflict", "title": "Resolve a merge conflict",
        "worktree": "/Users/me/Library/Application Support/com.repotailor.desktop/practice/merge-conflict-1700002000/repository",
        "started": 1_700_002_000,
        "tasks": [
            { "id": "merge", "title": "Merge feature into main", "instructions": "Merge **feature** into **main**.",
              "hint": "Use the branch menu.", "command": ["git merge feature"], "done": true },
            { "id": "resolve", "title": "Resolve the conflict", "instructions": "Keep both lines.", "done": false }
        ],
        "finished": false
    });
    let rules = json!({
        "version": 1,
        "protected": { "branches": ["main", "release/*"], "direct_commits": "block" },
        "commits": {
            "convention": "conventional", "level": "block", "types": ["feat", "fix"], "scopes": ["ui"],
            "subject_max": 72, "issue": "[A-Z]+-[0-9]+", "signoff": true, "signed": false
        },
        "branches": { "pattern": "(feature|fix)/[a-z0-9-]+", "level": "warn" },
        "templates": { "commit": ".github/commit_template.txt", "pull_request": ".github/pull_request_template.md" },
        "hooks": [{ "hook": "pre-commit", "run": ["npm run lint"] }],
        "ai": { "enabled": false }
    });
    vec![
        (
            "commandParse",
            "CommandParse",
            via::<CommandParse>(json!({
                "input": "git switch -c feature && git log --oneline | head",
                "commands": [
                    {
                        "argv": ["git", "switch", "-c", "feature"], "kind": "write",
                        "step": { "step": "action", "action": { "action": "create-branch", "name": "feature", "start": "HEAD", "switch": true } },
                        "summary": "Creates the branch feature here and switches to it.",
                        "flags": [{ "flag": "-c", "meaning": "Create the branch first." }],
                        "exact": true
                    },
                    {
                        "argv": ["git", "log", "--oneline"], "kind": "unsupported",
                        "summary": "Lists commits, piped into another program.", "exact": false,
                        "difference": "RepoTailor shows the graph instead.",
                        "reason": "Pipes are not run; run this in a terminal."
                    },
                    { "argv": ["npm", "install"], "kind": "not-git", "summary": "Not a Git command.", "exact": false, "reason": "Only git commands are understood." }
                ]
            })),
        ),
        (
            "commandSteps",
            "CommandStep[]",
            via::<Vec<CommandStep>>(json!([
                { "step": "action", "action": { "action": "merge", "from": "feature" } },
                { "step": "stage", "paths": ["/src/lib.rs"] },
                { "step": "unstage", "paths": ["/src/lib.rs"] },
                { "step": "untrack", "paths": ["/build"] },
                { "step": "clone", "request": { "url": "https://github.com/acme/app.git" } },
                { "step": "view", "view": { "view": "graph", "rev": "main" } },
                { "step": "view", "view": { "view": "changes" } },
                { "step": "view", "view": { "view": "commit", "rev": "HEAD~1" } },
                { "step": "view", "view": { "view": "diff", "from": "main", "to": "feature", "path": "/README.md" } },
                { "step": "view", "view": { "view": "blame", "path": "/README.md" } },
                { "step": "view", "view": { "view": "rebase-editor", "onto": "main" } }
            ])),
        ),
        (
            "commandPlan",
            "CommandPlan",
            via::<CommandPlan>(json!({
                "plan": {
                    "action": { "action": "delete-branch", "name": "old", "force": true },
                    "steps": ["Deletes the branch old."],
                    "refs": [{ "name": "refs/heads/old", "before": OID_A, "after": "" }],
                    "network": false, "backup": true, "undoable": true, "destructive": false
                }
            })),
        ),
        (
            "branchReport",
            "BranchReport",
            via::<BranchReport>(json!({
                "default_branch": "main",
                "candidates": [
                    { "name": "feature/old", "tip": OID_A, "time": 1_690_000_000,
                      "reasons": [{ "reason": "merged", "into": "main" }, { "reason": "stale", "days": 120 }],
                      "upstream": "origin/feature/old", "unique_commits": 0 },
                    { "name": "spike", "tip": OID_B, "time": 1_699_000_000,
                      "reasons": [{ "reason": "gone", "upstream": "origin/spike" }], "unique_commits": 3 }
                ],
                "kept": [
                    { "name": "main", "why": "current" },
                    { "name": "release/1.0", "why": "protected" },
                    { "name": "review", "why": "checked-out" }
                ]
            })),
        ),
        (
            "largeFileQuery",
            "LargeFileQuery",
            via::<LargeFileQuery>(json!({ "min_bytes": 1_048_576, "limit": 20 })),
        ),
        (
            "largeFiles",
            "LargeFiles",
            via::<LargeFiles>(json!({
                "blobs": [{ "oid": OID_C, "path": "/assets/video.mov", "size": 52_428_800,
                            "commit": OID_B, "time": 1_695_000_000, "in_head": false, "lfs": false }],
                "scanned_commits": 1200, "truncated": false
            })),
        ),
        (
            "healthReport",
            "HealthReport",
            via::<HealthReport>(json!({
                "findings": [
                    { "id": "operation-in-progress", "severity": "warning", "title": "A merge is half done",
                      "detail": "Finish or abort it before switching branches.", "fix": { "fix": "finish-operation" } },
                    { "id": "no-upstream", "severity": "info", "title": "feature is not published",
                      "detail": "Nobody else can see it yet.", "fix": { "fix": "set-upstream", "branch": "feature" } },
                    { "id": "loose-objects", "severity": "info", "title": "Many loose objects",
                      "detail": "Git packs them on its next gc." }
                ],
                "objects": { "loose": 8200, "packs": 3, "bytes": 104_857_600 },
                "own": { "snapshots": 40, "operations": 120, "bytes": 2_097_152 }
            })),
        ),
        (
            "cleanupRequest",
            "CleanupRequest",
            via::<CleanupRequest>(json!({ "branches": ["feature/old", "spike"] })),
        ),
        (
            "cleanupResult",
            "OperationResult",
            via::<OperationResult>(result),
        ),
        (
            "lessons",
            "LessonInfo[]",
            via::<Vec<LessonInfo>>(json!([
                { "id": "first-commit", "title": "Your first commit", "summary": "Change a file and commit it.",
                  "level": "beginner", "minutes": 5, "tasks": 3 },
                { "id": "interactive-rebase", "title": "Tidy up a branch", "summary": "Squash, reword and drop commits.",
                  "level": "advanced", "minutes": 10, "tasks": 4 }
            ])),
        ),
        (
            "practiceSession",
            "PracticeSession",
            via::<PracticeSession>(session.clone()),
        ),
        (
            "practiceStarted",
            "PracticeStarted",
            via::<PracticeStarted>(json!({
                "session": session,
                "tabs": {
                    "tabs": [{ "id": "/p/merge-conflict-1700002000/repository", "name": "repository",
                               "location": "~/Library/…/practice/merge-conflict-1700002000/repository", "linked": false }],
                    "active": "/p/merge-conflict-1700002000/repository"
                }
            })),
        ),
        ("teamRules", "TeamRules", via::<TeamRules>(rules.clone())),
        (
            "teamRulesMinimal",
            "TeamRules",
            via::<TeamRules>(json!({ "version": 1 })),
        ),
        (
            "teamRulesState",
            "TeamRulesState",
            via::<TeamRulesState>(json!({
                "found": true, "rules": rules,
                "problems": [{ "line": 14, "severity": "warning", "message": "unknown key `reviewers`" }],
                "hooks_hash": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
                "hooks_trusted": false
            })),
        ),
        (
            "ruleViolations",
            "RuleViolation[]",
            via::<Vec<RuleViolation>>(json!([
                { "rule": "commits.types", "level": "block", "message": "`feature` is not a commit type of .repotailor.yml (feat, fix)." },
                { "rule": "protected.direct_commits", "level": "warn", "message": "main is protected by .repotailor.yml." }
            ])),
        ),
        (
            "aiTasks",
            "AiTask[]",
            via::<Vec<AiTask>>(json!([
                { "task": "commit-message", "paths": ["/src/lib.rs"], "staged": false },
                { "task": "commit-message", "staged": true },
                { "task": "explain", "target": { "what": "commit", "rev": "HEAD" } },
                { "task": "explain", "target": { "what": "diff", "from": "main", "to": "feature", "path": "/src/lib.rs" } },
                { "task": "explain", "target": { "what": "working-copy" } }
            ])),
        ),
        (
            "aiPolicy",
            "AiPolicy",
            via::<AiPolicy>(json!({ "file_off": true, "device_off": false })),
        ),
        (
            "aiSettings",
            "AiSettings",
            via::<AiSettings>(json!({
                "profiles": [
                    { "id": "claude", "label": "Claude", "provider": "anthropic", "model": "claude-opus-5-5", "base_url": null },
                    { "id": "local", "label": "Ollama", "provider": "openai-compatible", "model": "llama3.1", "base_url": "http://localhost:11434/v1" }
                ],
                "default_profile": "claude",
                "roles": { "fast": "local" },
                "preview": "first-use",
                "previewed": ["local"]
            })),
        ),
        (
            "aiPreview",
            "AiPreview",
            via::<AiPreview>(json!({
                "profile": "claude", "provider": "anthropic", "model": "claude-opus-5-5",
                "endpoint": "https://api.anthropic.com/v1/messages",
                "call": {
                    "system": "You write Git commit messages.",
                    "messages": [{ "role": "user", "content": "diff --git a/src/lib.rs b/src/lib.rs\n+let token = \"***\";" }],
                    "max_tokens": 1024
                },
                "masked": 1, "bytes": 2048, "required": true
            })),
        ),
        (
            "aiTaskResult",
            "AiTaskResult",
            via::<AiTaskResult>(json!({
                "prompt": { "id": "commit-message", "version": 1 },
                "text": "Parse the config lazily\n\nThe parser now runs on first use.",
                "commit_message": { "subject": "Parse the config lazily", "body": "The parser now runs on first use." },
                "usage": { "input_tokens": 900, "output_tokens": 40 }
            })),
        ),
        (
            "aiTaskEvents",
            "AiTaskEvent[]",
            via::<Vec<AiTaskEvent>>(json!([
                { "id": "ai-1", "event": { "kind": "delta", "delta": { "kind": "text", "text": "Parse" } } },
                { "id": "ai-1", "event": { "kind": "error", "error": { "kind": "cancelled" } } }
            ])),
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
         // Copyright 2026 The RepoTailor Authors\n\n\
         // GENERATED by `RPT_UPDATE_CONTRACT=1 cargo test -p rpt-app --test contract`. Do not edit.\n\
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
    if std::env::var_os("RPT_UPDATE_CONTRACT").is_some() {
        std::fs::write(path, &expected).unwrap();
        return;
    }
    let actual = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        actual == expected,
        "{path} is stale; run `RPT_UPDATE_CONTRACT=1 cargo test -p rpt-app --test contract`"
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
