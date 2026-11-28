// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand D (docs/wellen/welle-4.md, D-1 to D-6): team rules from `.repotailor.yml`.
//! The parser with its problems and lines (D-1), protected branches as a floor and direct commits
//! (D-2), the commit rules with `warn` and `block` (D-3), the templates (D-4), hooks only after
//! trust (D-5) and branch names (D-6), plus `team_init` as an operation with undo (W4-3). Real
//! `git` builds the fixtures and is the witness; the code under test never runs it.

mod sync_fixture;
mod undo_support;

use std::path::Path;
use std::sync::Once;

use rpt_app::lease::{self, ForcePushRequest};
use rpt_app::team::{self, FILE, RuleLevel, Team, TeamRulesService as _, parse};
use sync_fixture::*;
use tk_git_types::actions::{GitAction, GitBlockReason};

fn setup() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        rpt_app::undo::install_operation_log(rpt_app::timemachine::operation_log());
    });
}

fn with_file(f: &Fixture, yaml: &str) {
    write(&f.work, FILE, yaml);
}

fn commit(f: &Fixture, message: &str) -> Result<(), rpt_app::AppError> {
    write(&f.work, "x.txt", &format!("{message}\n"));
    writer()
        .commit(&f.work, message, &["/x.txt".to_owned()])
        .map(|_| ())
}

const FULL: &str = r#"
version: 1
protected:
  branches: [main, "release/*"]
  direct_commits: block
commits:
  convention: conventional
  level: block
  types: [feat, fix, docs]
  scopes: [ui, core]
  subject_max: 50
  issue: "[A-Z]+-[0-9]+"
  signoff: true
  signed: false
branches:
  pattern: "(feature|fix)/[a-z0-9._-]+"
  level: warn
templates:
  commit: .github/commit_template.txt
  pull_request: .github/pull_request_template.md
hooks:
  pre-commit: ["npm run lint", "npm test"]
  commit-msg: []
ai:
  enabled: false
"#;

// ---- D-1 ----------------------------------------------------------------------------------------

#[test]
fn d1_schema_one_is_read_in_full() {
    let p = parse(FULL);
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    let r = p.rules.unwrap();
    assert_eq!(r.protected.branches, ["main", "release/*"]);
    assert_eq!(r.protected.direct_commits, RuleLevel::Block);
    assert_eq!(r.commits.level, RuleLevel::Block);
    assert_eq!(r.commits.types, ["feat", "fix", "docs"]);
    assert_eq!(r.commits.scopes, ["ui", "core"]);
    assert_eq!(r.commits.subject_max, Some(50));
    assert_eq!(r.commits.issue.as_deref(), Some("[A-Z]+-[0-9]+"));
    assert!(r.commits.signoff && !r.commits.signed);
    assert_eq!(r.branches.level, RuleLevel::Warn);
    assert_eq!(
        r.templates.pull_request.as_deref(),
        Some(".github/pull_request_template.md")
    );
    // An empty list is no hook.
    assert_eq!(r.hooks.len(), 1);
    assert_eq!(r.hooks[0].run, ["npm run lint", "npm test"]);
    assert!(!r.ai.enabled);
}

#[test]
fn d1_unknown_keys_warn_with_their_line_and_the_rules_still_apply() {
    let p = parse("version: 1\ncommits:\n  level: block\n  colour: red\nlunch: noon\n");
    assert!(p.rules.is_some());
    let lines: Vec<(Option<u32>, String)> = p
        .problems
        .iter()
        .map(|x| (x.line, x.message.clone()))
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0].0, Some(4));
    assert!(lines[0].1.contains("commits.colour"));
    assert_eq!(lines[1].0, Some(5));
    assert!(lines[1].1.contains("lunch"));
    assert!(
        p.problems
            .iter()
            .all(|x| x.severity == team::ProblemSeverity::Warning)
    );
}

#[test]
fn d1_broken_yaml_is_a_problem_with_a_line_and_no_rule_applies() {
    let p = parse("version: 1\ncommits:\n  level: [block\n  types: x\n");
    assert!(p.rules.is_none());
    assert_eq!(p.problems.len(), 1);
    assert_eq!(p.problems[0].severity, team::ProblemSeverity::Error);
    assert!(p.problems[0].line.is_some());
}

#[test]
fn d1_wrong_values_are_errors_with_their_line() {
    for (text, line, word) in [
        (
            "version: 1\ncommits:\n  level: loud\n",
            3,
            "off, warn or block",
        ),
        (
            "version: 1\nbranches:\n  pattern: \"(\"\n",
            3,
            "not a valid pattern",
        ),
        ("version: 1\ncommits:\n  subject_max: many\n", 3, "number"),
        (
            "version: 1\ntemplates:\n  commit: ../outside\n",
            3,
            "inside the repository",
        ),
        ("version: 1\ncommits: 5\n", 2, "mapping"),
    ] {
        let p = parse(text);
        assert!(p.rules.is_none(), "{text}");
        let e = &p.problems[0];
        assert_eq!(e.line, Some(line), "{text}: {e:?}");
        assert!(e.message.contains(word), "{text}: {e:?}");
    }
    assert!(parse("commits:\n  level: warn\n").rules.is_none());
    assert!(parse("").rules.is_none());
}

#[test]
fn d1_a_newer_version_is_ignored_as_a_whole_with_a_notice() {
    let p = parse("version: 2\nprotected:\n  branches: [main]\nwhatever: 1\n");
    assert!(p.rules.is_none());
    assert_eq!(p.problems.len(), 1, "{:?}", p.problems);
    assert_eq!(p.problems[0].severity, team::ProblemSeverity::Error);
    assert_eq!(p.problems[0].line, Some(1));
    assert!(p.problems[0].message.contains("version 2"));
}

#[test]
fn d1_reading_changes_nothing_and_a_broken_file_is_shown_not_skipped() {
    setup();
    let f = fixture();
    with_file(&f, "version: 1\ncommits:\n  level: loud\n");
    let before = snapshot(&f.work);
    let git_dir = f.work.join(".git");
    let state = Team.rules(&f.work).unwrap();
    assert!(state.found && state.rules.is_none());
    assert_eq!(state.problems[0].line, Some(3));
    // The commit form hears of it.
    let v = Team.check_commit(&f.work, "anything", None).unwrap();
    assert_eq!(v.len(), 1);
    assert!(v[0].message.contains("line 3") && v[0].message.contains("do not apply"));
    // The plan says so too.
    let plan = writer()
        .plan(
            &f.work,
            &GitAction::CreateBranch {
                name: "x".into(),
                start: "HEAD".into(),
                switch: false,
            },
        )
        .unwrap();
    assert!(plan.warnings.iter().any(|w| w.contains("do not apply")));
    assert_eq!(snapshot(&f.work), before);
    assert!(!git_dir.join("repotailor").exists());
    // No file: nothing found, nothing to say.
    std::fs::remove_file(f.work.join(FILE)).unwrap();
    let state = Team.rules(&f.work).unwrap();
    assert!(!state.found && state.problems.is_empty() && state.rules.is_none());
}

// ---- D-2 ----------------------------------------------------------------------------------------

#[test]
fn d2_protected_branches_of_the_file_are_a_floor() {
    setup();
    let f = fixture();
    with_file(&f, "version: 1\nprotected:\n  branches: [develop]\n");
    let repo = rpt_app::git::open(&f.work).unwrap();
    let patterns = lease::patterns(&repo);
    assert!(patterns.contains(&"develop".to_owned()));
    assert!(patterns.contains(&"main".to_owned()));
    // `none = true` locally lifts the defaults, never the file's.
    lease::set_protected(
        &f.work,
        &lease::ProtectedBranches {
            patterns: vec![],
            source: lease::ProtectedSource::Repository,
        },
    )
    .unwrap();
    let repo = rpt_app::git::open(&f.work).unwrap();
    assert_eq!(lease::patterns(&repo), ["develop"]);
    // The local list the user edits does not show the file's branches (they cannot be edited away).
    assert!(lease::protected(&f.work).unwrap().patterns.is_empty());
}

#[test]
fn d2_force_push_of_a_branch_the_file_protects_is_blocked() {
    setup();
    let f = fixture();
    with_file(&f, "version: 1\nprotected:\n  branches: [develop]\n");
    git(&f.work, &["checkout", "-q", "-B", "develop"]);
    write(&f.work, "d.txt", "one\n");
    git(&f.work, &["add", "-A"]);
    git(&f.work, &["commit", "-q", "-m", "d: one"]);
    git(&f.work, &["push", "-q", "-u", "origin", "develop"]);
    git(
        &f.work,
        &["commit", "-q", "--amend", "-m", "d: one, better"],
    );
    let w = writer();
    let plan = lease::plan(
        &w,
        &f.work,
        &ForcePushRequest {
            branch: Some("develop".into()),
            expect: String::new(),
        },
    )
    .unwrap();
    assert_eq!(
        plan.plan.blocked.as_ref().map(|b| b.reason),
        Some(GitBlockReason::Protected)
    );
}

#[test]
fn d2_direct_commits_block_names_the_file_and_change_nothing() {
    setup();
    let f = fixture();
    with_file(
        &f,
        "version: 1\nprotected:\n  branches: [main]\n  direct_commits: block\n",
    );
    let before = snapshot(&f.work);
    let head = git(&f.work, &["rev-parse", "HEAD"]);
    write(&f.work, "x.txt", "x\n");
    let msg = writer()
        .commit(&f.work, "Add x", &["/x.txt".to_owned()])
        .unwrap_err()
        .to_string();
    assert!(msg.contains(".repotailor.yml"), "{msg}");
    assert_eq!(git(&f.work, &["rev-parse", "HEAD"]), head);
    std::fs::remove_file(f.work.join("x.txt")).unwrap();
    assert_eq!(snapshot(&f.work), before);
    // The plan shows it before.
    write(&f.work, "x.txt", "x\n");
    let plan = writer()
        .plan(
            &f.work,
            &GitAction::Commit {
                message: "Add x".into(),
                paths: vec!["/x.txt".into()],
                staged: false,
            },
        )
        .unwrap();
    let b = plan.blocked.unwrap();
    assert_eq!(b.reason, GitBlockReason::Protected);
    assert!(b.message.contains(".repotailor.yml"));
    // On another branch it is fine.
    git(&f.work, &["checkout", "-q", "-b", "feature/x"]);
    writer()
        .commit(&f.work, "Add x", &["/x.txt".to_owned()])
        .unwrap();
}

#[test]
fn d2_direct_commits_warn_is_a_warning_in_the_plan_only() {
    setup();
    let f = fixture();
    with_file(&f, "version: 1\nprotected:\n  branches: [main]\n");
    write(&f.work, "x.txt", "x\n");
    let plan = writer()
        .plan(
            &f.work,
            &GitAction::Commit {
                message: "Add x".into(),
                paths: vec!["/x.txt".into()],
                staged: false,
            },
        )
        .unwrap();
    assert!(plan.blocked.is_none());
    assert!(
        plan.warnings
            .iter()
            .any(|w| w.contains("main is protected"))
    );
    writer()
        .commit(&f.work, "Add x", &["/x.txt".to_owned()])
        .unwrap();
}

// ---- D-3 ----------------------------------------------------------------------------------------

fn rules_of(yaml: &str) -> team::TeamRules {
    parse(yaml).rules.expect("rules")
}

#[test]
fn d3_every_commit_rule_fires_with_its_level() {
    setup();
    let f = fixture();
    with_file(&f, FULL);
    git(&f.work, &["checkout", "-q", "-b", "feature/x"]);
    let check = |m: &str| Team.check_commit(&f.work, m, None).unwrap();
    let good = "feat(ui): add the button\n\nPROJ-12\n\nSigned-off-by: Ada <ada@example.org>";
    assert!(check(good).is_empty(), "{:?}", check(good));
    let rules_of_v = |m: &str| -> Vec<String> { check(m).into_iter().map(|v| v.rule).collect() };
    assert_eq!(
        rules_of_v("add the button\n\nPROJ-1\n\nSigned-off-by: A <a@b.c>"),
        ["commits.convention"]
    );
    assert_eq!(
        rules_of_v("wip(ui): x\n\nPROJ-1\n\nSigned-off-by: A <a@b.c>"),
        ["commits.types"]
    );
    assert_eq!(
        rules_of_v("feat(db): x\n\nPROJ-1\n\nSigned-off-by: A <a@b.c>"),
        ["commits.scopes"]
    );
    let long = format!(
        "feat(ui): {}\n\nPROJ-1\n\nSigned-off-by: A <a@b.c>",
        "x".repeat(60)
    );
    assert_eq!(rules_of_v(&long), ["commits.subject_max"]);
    assert_eq!(
        rules_of_v("feat(ui): x\n\nSigned-off-by: A <a@b.c>"),
        ["commits.issue"]
    );
    assert_eq!(rules_of_v("feat(ui): x\n\nPROJ-1"), ["commits.signoff"]);
    // Git's own messages are not held to the convention.
    assert!(
        !rules_of_v("Merge branch 'x'\n\nPROJ-1\n\nSigned-off-by: A <a@b.c>")
            .contains(&"commits.convention".to_owned())
    );
    // The level of the file rules: `warn` never blocks.
    let warn = rules_of("version: 1\ncommits:\n  convention: conventional\n  level: warn\n");
    let v = team_check(&warn, "nonsense");
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].level, RuleLevel::Warn);
    assert!(v[0].message.contains(".repotailor.yml"));
    // `off` says nothing.
    let off = rules_of("version: 1\ncommits:\n  convention: conventional\n  level: off\n");
    assert!(team_check(&off, "nonsense").is_empty());
}

fn team_check(rules: &team::TeamRules, message: &str) -> Vec<team::RuleViolation> {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "feature/x"]);
    write(dir.path(), FILE, &team_yaml(rules));
    Team.check_commit(dir.path(), message, None).unwrap()
}

/// The file text for `rules`, as `team_init` writes it.
fn team_yaml(rules: &team::TeamRules) -> String {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    setup();
    Team.init(dir.path(), rules).unwrap();
    std::fs::read_to_string(dir.path().join(FILE)).unwrap()
}

#[test]
fn d3_a_block_refuses_the_commit_and_the_check_says_the_same() {
    setup();
    let f = fixture();
    with_file(
        &f,
        "version: 1\ncommits:\n  convention: conventional\n  level: block\n  signoff: true\n",
    );
    git(&f.work, &["checkout", "-q", "-b", "feature/x"]);
    let head = git(&f.work, &["rev-parse", "HEAD"]);
    let said = Team.check_commit(&f.work, "oops", None).unwrap();
    assert!(said.iter().any(|v| v.level == RuleLevel::Block));
    let err = commit(&f, "oops").unwrap_err().to_string();
    assert!(err.contains(".repotailor.yml"), "{err}");
    for v in &said {
        assert!(err.contains(&v.message), "{err} lacks {}", v.message);
    }
    assert_eq!(git(&f.work, &["rev-parse", "HEAD"]), head);
    // A message that obeys goes through.
    commit(&f, "fix: obey\n\nSigned-off-by: Ada <ada@example.org>").unwrap();
    assert_ne!(git(&f.work, &["rev-parse", "HEAD"]), head);
    assert!(
        Team.check_commit(
            &f.work,
            "fix: obey\n\nSigned-off-by: Ada <ada@example.org>",
            None
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn d3_signed_wants_a_signature() {
    setup();
    let f = fixture();
    with_file(&f, "version: 1\ncommits:\n  level: block\n  signed: true\n");
    git(&f.work, &["checkout", "-q", "-b", "feature/x"]);
    let v = Team.check_commit(&f.work, "x", None).unwrap();
    assert_eq!(v[0].rule, "commits.signed");
    commit(&f, "x").unwrap_err();
    git(&f.work, &["config", "commit.gpgsign", "true"]);
    assert!(Team.check_commit(&f.work, "x", None).unwrap().is_empty());
}

// ---- D-4 ----------------------------------------------------------------------------------------

#[test]
fn d4_the_commit_template_of_the_file_wins_over_commit_template() {
    setup();
    let f = fixture();
    write(&f.work, "own.txt", "from git config\n");
    git(&f.work, &["config", "commit.template", "own.txt"]);
    let key = rpt_app::sync::COMMIT_TEMPLATE_TEXT;
    assert_eq!(
        rpt_app::sync::config(&f.work, key, None)
            .unwrap()
            .as_deref(),
        Some("from git config\n")
    );
    write(&f.work, ".github/commit_template.txt", "from the team\n");
    with_file(
        &f,
        "version: 1\ntemplates:\n  commit: .github/commit_template.txt\n",
    );
    assert_eq!(
        rpt_app::sync::config(&f.work, key, None)
            .unwrap()
            .as_deref(),
        Some("from the team\n")
    );
    // A template that is named but missing falls back, and the page says so.
    std::fs::remove_file(f.work.join(".github/commit_template.txt")).unwrap();
    assert_eq!(
        rpt_app::sync::config(&f.work, key, None)
            .unwrap()
            .as_deref(),
        Some("from git config\n")
    );
    let state = Team.rules(&f.work).unwrap();
    assert!(
        state
            .problems
            .iter()
            .any(|p| p.message.contains("not a file"))
    );
}

#[test]
fn d4_the_pull_request_template_fills_an_empty_description() {
    setup();
    let f = fixture();
    write(
        &f.work,
        ".github/pull_request_template.md",
        "## What\n\n## Why\n",
    );
    with_file(
        &f,
        "version: 1\ntemplates:\n  pull_request: .github/pull_request_template.md\n",
    );
    assert_eq!(
        team::pull_request_template(&f.work).unwrap().as_deref(),
        Some("## What\n\n## Why\n")
    );
    without_file_none(&f);
}

fn without_file_none(f: &Fixture) {
    std::fs::remove_file(f.work.join(FILE)).unwrap();
    assert_eq!(team::pull_request_template(&f.work).unwrap(), None);
    assert_eq!(team::commit_template(&f.work).unwrap(), None);
}

// ---- D-5 ----------------------------------------------------------------------------------------

fn hooks_file(log: &Path, cmd: &str) -> String {
    format!(
        "version: 1\nhooks:\n  pre-commit: [\"echo {cmd} >> {}\"]\n",
        log.display()
    )
}

fn ran(log: &Path) -> String {
    std::fs::read_to_string(log).unwrap_or_default()
}

#[cfg(unix)]
#[test]
fn d5_hooks_of_the_file_run_only_after_trust_and_a_change_needs_new_trust() {
    setup();
    let f = fixture();
    git(&f.work, &["checkout", "-q", "-b", "feature/x"]);
    let log = f.work.join("../hook.log");
    with_file(&f, &hooks_file(&log, "one"));
    // Open and read: nothing runs; the commands are named for the hint.
    let _ = rpt_app::git::open(&f.work).unwrap();
    let s = Team.rules(&f.work).unwrap();
    assert!(!s.hooks_trusted && s.hooks_hash.is_some());
    assert_eq!(team::untrusted_hooks(&f.work)[0].run.len(), 1);
    assert!(team::untrusted_hooks(&f.work)[0].run[0].contains("echo one"));
    assert!(team::hooks(&f.work, "pre-commit").is_empty());
    commit(&f, "first").unwrap();
    assert_eq!(ran(&log), "", "an untrusted hook ran");
    // Trust exactly this section.
    let hash = s.hooks_hash.clone().unwrap();
    let s = Team.trust_hooks(&f.work, &hash).unwrap();
    assert!(s.hooks_trusted);
    commit(&f, "second").unwrap();
    assert_eq!(ran(&log), "one\n");
    // The trust lives in .git/repotailor/config.
    let cfg = std::fs::read_to_string(f.work.join(".git/repotailor/config")).unwrap();
    assert!(cfg.contains("[team]") && cfg.contains(&hash), "{cfg}");
    // A changed section is untrusted again, and the old hash cannot be trusted any more.
    with_file(&f, &hooks_file(&log, "two"));
    let s = Team.rules(&f.work).unwrap();
    assert!(!s.hooks_trusted);
    assert!(Team.trust_hooks(&f.work, &hash).is_err());
    commit(&f, "third").unwrap();
    assert_eq!(ran(&log), "one\n", "a changed hook ran without trust");
    // Comments and other keys do not change the section.
    let new = s.hooks_hash.clone().unwrap();
    with_file(
        &f,
        &format!("# hello\n{}ai:\n  enabled: true\n", hooks_file(&log, "two")),
    );
    assert_eq!(Team.rules(&f.work).unwrap().hooks_hash, Some(new.clone()));
    Team.trust_hooks(&f.work, &new).unwrap();
    commit(&f, "fourth").unwrap();
    assert_eq!(ran(&log), "one\ntwo\n");
    // Revoking is the inverse.
    let s = Team.trust_hooks(&f.work, "").unwrap();
    assert!(!s.hooks_trusted);
    commit(&f, "fifth").unwrap();
    assert_eq!(ran(&log), "one\ntwo\n");
}

#[cfg(unix)]
#[test]
fn d5_a_failing_trusted_hook_stops_the_commit_and_runs_after_a_git_hook() {
    use std::os::unix::fs::PermissionsExt;
    setup();
    let f = fixture();
    git(&f.work, &["checkout", "-q", "-b", "feature/x"]);
    let log = f.work.join("../order.log");
    let hook = f.work.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, format!("#!/bin/sh\necho git >> {}\n", log.display())).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    with_file(
        &f,
        &format!(
            "version: 1\nhooks:\n  pre-commit: [\"echo team >> {0}\", \"echo broken >&2; exit 3\"]\n",
            log.display()
        ),
    );
    let hash = Team.rules(&f.work).unwrap().hooks_hash.unwrap();
    Team.trust_hooks(&f.work, &hash).unwrap();
    let head = git(&f.work, &["rev-parse", "HEAD"]);
    let err = commit(&f, "x").unwrap_err().to_string();
    assert!(
        err.contains("pre-commit") && err.contains("exit code 3"),
        "{err}"
    );
    assert!(err.contains("broken"), "{err}");
    assert_eq!(ran(&log), "git\nteam\n");
    assert_eq!(git(&f.work, &["rev-parse", "HEAD"]), head);
}

#[cfg(unix)]
#[test]
fn d5_cloning_a_repository_with_hooks_runs_nothing() {
    setup();
    let f = fixture();
    let log = f.work.join("../clone.log");
    write(
        &f.work,
        FILE,
        &format!(
            "version: 1\nhooks:\n  post-checkout: [\"echo c >> {0}\"]\n  pre-commit: [\"echo p >> {0}\"]\n",
            log.display()
        ),
    );
    git(&f.work, &["add", "-A"]);
    git(&f.work, &["commit", "-q", "-m", "team file"]);
    git(&f.work, &["push", "-q", "origin", "main"]);
    let parent = tempfile::tempdir().unwrap();
    let dir = rpt_app::workspace::clone_repository(
        &rpt_app::workspace::CloneRequest {
            url: f.remote.to_str().unwrap().into(),
            parent: None,
            name: Some("cloned".into()),
            branch: None,
        },
        parent.path(),
        &tk_git::NoCredentials,
    )
    .unwrap();
    let _ = rpt_app::git::open(&dir).unwrap();
    let s = Team.rules(&dir).unwrap();
    assert!(s.found && !s.hooks_trusted);
    assert_eq!(ran(&log), "");
}

// ---- D-6 ----------------------------------------------------------------------------------------

#[test]
fn d6_branch_names_follow_the_pattern_on_create() {
    setup();
    let f = fixture();
    with_file(
        &f,
        "version: 1\nbranches:\n  pattern: \"(feature|fix)/[a-z0-9._-]+\"\n  level: warn\n",
    );
    let create = |name: &str| {
        writer().apply(
            &f.work,
            &GitAction::CreateBranch {
                name: name.into(),
                start: "HEAD".into(),
                switch: false,
            },
        )
    };
    let plan = |name: &str| {
        writer()
            .plan(
                &f.work,
                &GitAction::CreateBranch {
                    name: name.into(),
                    start: "HEAD".into(),
                    switch: false,
                },
            )
            .unwrap()
    };
    // warn: a warning in the plan, the branch is made.
    assert!(plan("feature/login").warnings.is_empty());
    let p = plan("Login");
    assert!(p.blocked.is_none());
    assert!(p.warnings.iter().any(|w| w.contains("must match")));
    create("Login").unwrap();
    // block: refused, nothing changes.
    with_file(
        &f,
        "version: 1\nbranches:\n  pattern: \"(feature|fix)/[a-z0-9._-]+\"\n  level: block\n",
    );
    let before = snapshot(&f.work);
    let err = create("Other").unwrap_err().to_string();
    assert!(
        err.contains(".repotailor.yml") && err.contains("branches.pattern"),
        "{err}"
    );
    assert!(plan("Other").blocked.is_some());
    assert_eq!(snapshot(&f.work), before);
    create("feature/ok").unwrap();
    // Renaming into a bad name is held to it too.
    assert!(
        writer()
            .apply(
                &f.work,
                &GitAction::RenameBranch {
                    from: "feature/ok".into(),
                    to: "Bad".into()
                }
            )
            .is_err()
    );
}

// ---- team_init (W4-3) ---------------------------------------------------------------------------

#[test]
fn init_creates_the_file_once_as_an_operation_and_undo_removes_it() {
    setup();
    let f = fixture();
    let rules = rules_of(
        "version: 1\nprotected:\n  branches: [main]\n  direct_commits: block\ncommits:\n  convention: conventional\n  level: block\n  issue: \"[A-Z]+-[0-9]+\"\n  signoff: true\nai:\n  enabled: false\n",
    );
    let before = snapshot(&f.work);
    let done = Team.init(&f.work, &rules).unwrap();
    assert_eq!(done.operation.action, team::ACTION_INIT);
    assert!(done.operation.snapshot.is_some());
    // The file reads back as the rules it was made from.
    let text = std::fs::read_to_string(f.work.join(FILE)).unwrap();
    assert_eq!(parse(&text).rules.unwrap(), rules);
    assert!(text.contains("# "), "the sections are commented");
    // Never overwritten.
    let again = Team.init(&f.work, &rules).unwrap_err().to_string();
    assert!(again.contains("exists"), "{again}");
    // Undo brings the working tree back byte for byte.
    writer()
        .undo_operation(&f.work, &done.operation.id)
        .unwrap();
    assert!(!f.work.join(FILE).exists());
    assert_eq!(snapshot(&f.work), before);
}

#[test]
fn init_refuses_rules_the_file_could_not_hold() {
    setup();
    let f = fixture();
    let mut rules = rules_of("version: 1\n");
    rules.commits.issue = Some("(".into());
    assert!(Team.init(&f.work, &rules).is_err());
    assert!(!f.work.join(FILE).exists());
}

#[test]
fn ai_can_be_turned_off_by_the_file() {
    let f = fixture();
    assert!(team::ai_allowed(&f.work));
    with_file(&f, "version: 1\nai:\n  enabled: false\n");
    assert!(!team::ai_allowed(&f.work));
}
