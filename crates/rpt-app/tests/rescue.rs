// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 2, gate points F-1 to F-4: the scan before a push, the secret rescue with its preview
//! and undo, the refusal for published commits, and the promise that the secret reaches no log
//! and no message. Real `git` builds the fixtures and is the witness; the secret is built at run
//! time so no scanner finds it in this file.

mod sync_fixture;

use std::path::Path;
use std::sync::Mutex;

use rpt_app::AppError;
use rpt_app::oplog::{
    Operation, OperationLog, OperationResult, OperationSource, OperationStart, PendingOperation,
    Recovery, RecoveryChoice,
};
use rpt_app::rescue::{
    CommitFinding, RescueRequest, SecretProtection, SecretProtectionService, check_push,
};
use sync_fixture::*;
use tk_git_types::actions::{GitAction, GitBlockReason};

fn secret() -> String {
    ["hunter2", "-very-", "secret-value"].concat()
}

fn token() -> String {
    ["ghp", "_", &"a1B2c3D4e".repeat(4)].concat()
}

/// The operation log of strand A, faked: it remembers what it was told.
#[derive(Default)]
struct MemoryLog {
    started: Mutex<Vec<OperationStart>>,
    finished: Mutex<Vec<String>>,
    steps: Mutex<u32>,
}

impl OperationLog for MemoryLog {
    fn begin(&self, worktree: &Path, start: OperationStart) -> Result<PendingOperation, AppError> {
        self.started.lock().unwrap().push(start.clone());
        Ok(PendingOperation {
            id: "1-1".into(),
            start,
            time: 1,
            worktree: worktree.display().to_string(),
            snapshot: None,
            kit_undo: Vec::new(),
        })
    }
    fn step(
        &self,
        _pending: &mut PendingOperation,
        _undo: Option<&tk_git_types::actions::GitUndoEntry>,
    ) -> Result<(), AppError> {
        *self.steps.lock().unwrap() += 1;
        Ok(())
    }
    fn finish(&self, pending: PendingOperation, summary: &str) -> Result<Operation, AppError> {
        self.finished.lock().unwrap().push(summary.to_owned());
        Ok(Operation {
            id: pending.id,
            action: pending.start.action,
            summary: summary.to_owned(),
            time: 1,
            source: pending.start.source,
            worktree: "main".into(),
            refs: Vec::new(),
            files: Vec::new(),
            snapshot: None,
            kit_undo: Vec::new(),
            actor: None,
            undoes: None,
            undoable: true,
            interrupted: false,
            stale: None,
        })
    }
    fn list(&self, _: &Path, _: Option<&str>, _: u32) -> Result<Vec<Operation>, AppError> {
        Ok(Vec::new())
    }
    fn get(&self, _: &Path, _: &str) -> Result<Option<Operation>, AppError> {
        Ok(None)
    }
    fn recovery(&self, _: &Path) -> Result<Option<Recovery>, AppError> {
        Ok(None)
    }
    fn resolve_recovery(
        &self,
        _: &Path,
        _: RecoveryChoice,
    ) -> Result<Option<OperationResult>, AppError> {
        Ok(None)
    }
}

fn service(log: &MemoryLog) -> SecretProtection<'_> {
    SecretProtection {
        log: Some(log),
        source: OperationSource::App,
    }
}

fn commit_all(dir: &Path, message: &str) -> String {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
    git(dir, &["rev-parse", "HEAD"])
}

/// A local commit with the secret, one that removes it again, and a harmless one.
fn local_secret_history(f: &Fixture) -> (String, String, String) {
    write(
        &f.work,
        "config/app.yml",
        &format!("name: app\npassword: {}\n", secret()),
    );
    let added = commit_all(&f.work, "Add the config");
    write(&f.work, "config/app.yml", "name: app\n");
    let removed = commit_all(&f.work, "Remove the password again");
    write(&f.work, "docs.md", "# docs\n");
    let harmless = commit_all(&f.work, "Docs");
    (added, removed, harmless)
}

#[test]
fn f1_a_secret_in_an_outgoing_commit_stops_the_push() {
    let f = fixture();
    let (added, _, _) = local_secret_history(&f);
    let before = snapshot(&f.work);
    let remote_before = f.remote_ref("refs/heads/main");

    // The secret is in the oldest of three commits and gone from the last one.
    let e = writer().push(&f.work).unwrap_err();
    let AppError::Git { message } = &e else {
        panic!("{e:?}")
    };
    assert!(message.contains(&added[..7]), "{message}");
    assert!(message.contains("config/app.yml:2"), "{message}");
    assert!(message.contains("password"), "{message}");
    assert!(message.contains("***"), "masked value: {message}");
    assert!(!message.contains(&secret()), "{message}");
    assert_eq!(snapshot(&f.work), before);
    assert_eq!(f.remote_ref("refs/heads/main"), remote_before);

    // The structured scan names the same place, once, at the commit that introduced it.
    let log = MemoryLog::default();
    let scan = service(&log).scan_outgoing(&f.work).unwrap();
    assert_eq!(scan.branch.as_deref(), Some("main"));
    assert_eq!(scan.commits.len(), 3);
    assert_eq!(scan.findings.len(), 1);
    assert_eq!(scan.findings[0].commit, added);
    assert_eq!(scan.findings[0].finding.line, 2);

    // `apply` of a push is stopped the same way.
    assert!(writer().apply(&f.work, &GitAction::Push).is_err());
    assert_eq!(f.remote_ref("refs/heads/main"), remote_before);

    // A new branch is stopped on publish.
    git(&f.work, &["switch", "-q", "-c", "feature"]);
    let e = writer()
        .push(&f.work)
        .expect_err("publish is stopped too")
        .to_string();
    assert!(e.contains("config/app.yml:2"), "{e}");
    assert!(f.remote_ref("refs/heads/feature").is_none());
    let called = check_push(
        &rpt_app::git::open(&f.work).unwrap(),
        &f.work,
        &GitAction::Publish {
            branch: "feature".into(),
            remote: "origin".into(),
        },
    );
    assert!(called.is_err());
}

#[test]
fn f1_markers_clean_pushes_and_published_secrets_are_not_blocked() {
    let f = fixture();
    // The allow marker.
    write(
        &f.work,
        "config/app.yml",
        &format!("password: {} # repotailor-scan:allow\n", secret()),
    );
    write(
        &f.work,
        "config/other.yml",
        &format!("# repotailor-scan:allow-next-line\ntoken: {}\n", token()),
    );
    commit_all(&f.work, "Marked");
    let head = f.head();
    writer().push(&f.work).unwrap();
    assert_eq!(f.remote_ref("refs/heads/main"), Some(head));

    // Without any finding the push is what it was in wave 1.
    write(&f.work, "README.md", "# App\nmore\n");
    let head = commit_all(&f.work, "Docs");
    writer().push(&f.work).unwrap();
    assert_eq!(f.remote_ref("refs/heads/main"), Some(head));

    // A secret that is on the server already is not what this push sends.
    write(&f.work, "old.yml", &format!("password: {}\n", secret()));
    git(&f.work, &["add", "-A"]);
    git(&f.work, &["commit", "-q", "-m", "Oops"]);
    git(&f.work, &["push", "-q", "origin", "main"]);
    write(&f.work, "README.md", "# App\nmore still\n");
    let head = commit_all(&f.work, "Docs again");
    writer().push(&f.work).unwrap();
    assert_eq!(f.remote_ref("refs/heads/main"), Some(head));
}

#[test]
fn f1_a_token_format_is_found_too() {
    let f = fixture();
    write(&f.work, "deploy.sh", &format!("export GH={}\n", token()));
    commit_all(&f.work, "Deploy");
    let e = writer().push(&f.work).unwrap_err().to_string();
    assert!(e.contains("deploy.sh:1"), "{e}");
    assert!(!e.contains(&token()), "{e}");
}

fn request(findings: Vec<CommitFinding>) -> RescueRequest {
    RescueRequest {
        findings,
        replacement: "{{removed}}".into(),
    }
}

#[test]
fn f2_the_rescue_removes_the_secret_from_the_local_history_with_undo() {
    let f = fixture();
    // A branch next to ours that does not hold the secret keeps its commits.
    git(&f.work, &["branch", "other"]);
    git(&f.work, &["switch", "-q", "other"]);
    write(&f.work, "other.txt", "other\n");
    let other_tip = commit_all(&f.work, "Other");
    git(&f.work, &["switch", "-q", "main"]);
    let base = f.head();
    let (added, _removed, _harmless) = local_secret_history(&f);
    let old_tip = f.head();

    let log = MemoryLog::default();
    let svc = service(&log);
    let findings = svc.scan_history(&f.work).unwrap();
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].commit, added);

    // The preview names the rewritten commits and the branch, and changes nothing.
    let before = snapshot(&f.work);
    let plan = svc
        .rescue_plan(&f.work, &request(findings.clone()))
        .unwrap();
    assert_eq!(snapshot(&f.work), before);
    assert_eq!(git(&f.work, &["for-each-ref", "refs/repotailor"]), "");
    assert!(plan.blocked.is_none(), "{:?}", plan.blocked);
    assert_eq!(plan.left_behind.len(), 3);
    assert!(plan.left_behind.contains(&added));
    assert!(plan.left_behind.contains(&old_tip));
    assert!(!plan.left_behind.contains(&base));
    assert_eq!(plan.refs.len(), 1);
    assert_eq!(plan.refs[0].name, "refs/heads/main");
    assert_eq!(plan.refs[0].before.as_deref(), Some(old_tip.as_str()));
    assert!(plan.files.iter().any(|p| p.path == "/config/app.yml"));
    assert!(!plan.exact);
    assert!(!serde_json::to_string(&plan).unwrap().contains(&secret()));

    // Run it.
    let done = svc.rescue(&f.work, &request(findings)).unwrap();
    assert!(done.reload);
    assert_eq!(done.operation.action, "rescue-secret");
    assert_eq!(log.started.lock().unwrap().len(), 1);
    assert_eq!(*log.steps.lock().unwrap(), 1);
    let history = git(&f.work, &["log", "-p", "--branches"]);
    assert!(!history.contains(&secret()), "git log -p still shows it");
    assert!(history.contains("{{removed}}"));
    // Untouched commits keep their ids.
    assert_eq!(git(&f.work, &["rev-parse", "other"]), other_tip);
    assert_ne!(f.head(), old_tip);
    git(&f.work, &["merge-base", "--is-ancestor", &base, "HEAD"]);
    // The backup ref holds the old tip.
    let backups = git(&f.work, &["for-each-ref", "refs/repotailor/backup"]);
    assert!(backups.contains(&old_tip), "{backups}");
    // The message says where copies remain.
    assert!(
        done.message.contains("refs/repotailor/backup/"),
        "{}",
        done.message
    );
    // The working tree followed.
    assert_eq!(read(&f.work, "docs.md"), "# docs\n");
    assert_eq!(git(&f.work, &["status", "--porcelain"]), "");

    // Undo: the refs go back to what the operation record says, the files follow.
    let backup_ref = backups
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(2)
        .unwrap();
    git(&f.work, &["update-ref", "refs/heads/main", &old_tip]);
    git(&f.work, &["reset", "-q", "--hard"]);
    assert_eq!(
        git(&f.work, &["rev-parse", backup_ref]),
        old_tip,
        "the backup still names the old tip"
    );
    assert_eq!(snapshot(&f.work), before);
}

#[test]
fn f2_unpublished_commits_on_a_branch_with_published_parents_are_rewritten_alone() {
    let f = fixture();
    let base = f.head();
    write(&f.work, "a.yml", &format!("password: {}\n", secret()));
    commit_all(&f.work, "Secret");
    let log = MemoryLog::default();
    let svc = service(&log);
    let findings = svc.scan_outgoing(&f.work).unwrap().findings;
    assert_eq!(findings.len(), 1);
    svc.rescue(&f.work, &request(findings)).unwrap();
    // The published parent stays; the branch is now ahead of the server by the one commit.
    assert_eq!(git(&f.work, &["rev-parse", "HEAD~1"]), base);
    assert_eq!(read(&f.work, "a.yml"), "password: {{removed}}\n");
    // And nothing is stopped any more.
    writer().push(&f.work).unwrap();
    assert!(!git(&f.remote, &["log", "-p", "main"]).contains(&secret()));
}

#[test]
fn f3_the_rescue_refuses_published_commits_with_advice() {
    let f = fixture();
    write(&f.work, "old.yml", &format!("password: {}\n", secret()));
    git(&f.work, &["add", "-A"]);
    git(&f.work, &["commit", "-q", "-m", "Oops"]);
    git(&f.work, &["push", "-q", "origin", "main"]);
    write(&f.work, "README.md", "# App\nlocal\n");
    commit_all(&f.work, "Local work");
    let log = MemoryLog::default();
    let svc = service(&log);
    // The history scan still sees it; the push scan does not (it is published).
    let findings = svc.scan_history(&f.work).unwrap();
    assert_eq!(findings.len(), 1);
    assert!(svc.scan_outgoing(&f.work).unwrap().findings.is_empty());

    let before = snapshot(&f.work);
    let plan = svc
        .rescue_plan(&f.work, &request(findings.clone()))
        .unwrap();
    let blocked = plan.blocked.expect("blocked");
    assert_eq!(blocked.reason, GitBlockReason::Published);
    assert!(
        blocked.message.contains("Revoke the secret"),
        "{}",
        blocked.message
    );
    assert!(
        blocked.message.contains("origin/main"),
        "{}",
        blocked.message
    );
    let e = svc.rescue(&f.work, &request(findings)).unwrap_err();
    assert!(e.to_string().contains("Revoke the secret"), "{e}");
    assert_eq!(snapshot(&f.work), before);
    assert_eq!(git(&f.work, &["for-each-ref", "refs/repotailor"]), "");
    assert!(log.started.lock().unwrap().is_empty());
}

#[test]
fn f2_a_dirty_tree_or_a_changed_finding_is_refused_without_changes() {
    let f = fixture();
    local_secret_history(&f);
    let log = MemoryLog::default();
    let svc = service(&log);
    let findings = svc.scan_history(&f.work).unwrap();
    write(&f.work, "README.md", "# App\nunsaved\n");
    let before = snapshot(&f.work);
    let plan = svc
        .rescue_plan(&f.work, &request(findings.clone()))
        .unwrap();
    assert_eq!(plan.blocked.unwrap().reason, GitBlockReason::LocalChanges);
    assert!(svc.rescue(&f.work, &request(findings.clone())).is_err());
    assert_eq!(snapshot(&f.work), before);
    git(&f.work, &["checkout", "--", "README.md"]);

    // A finding that does not exist, a replacement with the secret, an empty request.
    let mut wrong = findings.clone();
    wrong[0].finding.line = 9;
    assert!(svc.rescue(&f.work, &request(wrong)).is_err());
    let leaky = RescueRequest {
        findings: findings.clone(),
        replacement: secret(),
    };
    let e = svc.rescue(&f.work, &leaky).unwrap_err().to_string();
    assert!(!e.contains(&secret()), "{e}");
    assert!(svc.rescue(&f.work, &request(Vec::new())).is_err());
    assert_eq!(git(&f.work, &["for-each-ref", "refs/repotailor"]), "");

    // Without a log nothing is written.
    let none = SecretProtection {
        log: None,
        source: OperationSource::App,
    };
    assert!(none.rescue(&f.work, &request(findings)).is_err());
    assert_eq!(git(&f.work, &["for-each-ref", "refs/repotailor"]), "");
}

fn contains_secret(dir: &Path, needle: &str, hits: &mut Vec<String>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for e in read.flatten() {
        let p = e.path();
        if p.is_dir() {
            contains_secret(&p, needle, hits);
        } else if std::fs::read(&p)
            .unwrap_or_default()
            .windows(needle.len())
            .any(|w| w == needle.as_bytes())
        {
            hits.push(p.display().to_string());
        }
    }
}

#[test]
fn f4_the_secret_reaches_no_log_and_no_message() {
    let f = fixture();
    let (added, _, _) = local_secret_history(&f);
    let log = MemoryLog::default();
    let svc = service(&log);
    let s = secret();
    let mut seen: Vec<String> = Vec::new();

    seen.push(writer().push(&f.work).unwrap_err().to_string());
    let scan = svc.scan_outgoing(&f.work).unwrap();
    seen.push(serde_json::to_string(&scan).unwrap());
    let findings = svc.scan_history(&f.work).unwrap();
    seen.push(serde_json::to_string(&findings).unwrap());
    seen.push(rpt_app::rescue::refusal(&findings));
    let plan = svc
        .rescue_plan(&f.work, &request(findings.clone()))
        .unwrap();
    seen.push(serde_json::to_string(&plan).unwrap());
    // Errors of the rescue.
    let mut wrong = findings.clone();
    wrong[0].commit = added.clone();
    wrong[0].finding.line = 7;
    seen.push(
        svc.rescue(&f.work, &request(wrong))
            .unwrap_err()
            .to_string(),
    );
    seen.push(
        svc.rescue(
            &f.work,
            &RescueRequest {
                findings: findings.clone(),
                replacement: format!("x{s}"),
            },
        )
        .unwrap_err()
        .to_string(),
    );
    // The rescue itself, and what it handed to the log.
    let done = svc.rescue(&f.work, &request(findings)).unwrap();
    seen.push(serde_json::to_string(&done).unwrap());
    seen.push(format!("{:?}", log.started.lock().unwrap()));
    seen.push(format!("{:?}", log.finished.lock().unwrap()));
    // And a second rescue of the same finding: nothing is left to find.
    seen.push(
        svc.rescue(&f.work, &request(scan.findings))
            .unwrap_err()
            .to_string(),
    );
    for (i, text) in seen.iter().enumerate() {
        assert!(!text.contains(&s), "output {i} carries the secret: {text}");
    }
    let mut hits = Vec::new();
    contains_secret(&f.work.join(".git/repotailor"), &s, &mut hits);
    assert!(hits.is_empty(), "{hits:?}");
    // The replacement is not a secret either way.
    assert!(!git(&f.work, &["log", "-p", "--branches"]).contains(&s));
}
