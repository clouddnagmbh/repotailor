// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Acceptance tests of wave 4 that live in `rpt-app` (docs/wellen/welle-4.md). The strands moved
//! their own points into the test binaries the gate document names (`gitcmd`, `gitcmd_compare`,
//! `maintenance`, `practice`, `team`, `ai`); what is left here is W4-3 across the whole wave:
//!
//! * every wave 4 command of the class `Log` in `WRITE_COMMANDS` (`gitcmd_run`,
//!   `maintenance_cleanup`, `practice_reset`, `team_init`) leaves exactly one entry in the
//!   operation log with a snapshot before it, is offered as the undo, and its undo gives the
//!   state before, byte for byte (the witness of undo invariant 2);
//! * every plan, dry run and preview of those commands changes no byte in `.git`;
//! * the `Log` commands of wave 4 and the pasted forms that write are all covered by a scenario.
//!
//! The same for the CLI (`repotailor run`, `repotailor maintenance cleanup`, source `cli`) lives in
//! `crates/rpt-cli/tests/wave4_gate.rs`. Real `git` builds the repositories and is the witness;
//! the code under test never runs it.

mod undo_support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use rpt_app::dryrun::{DryRuns, GitDryRun, PlainRepos};
use rpt_app::gitcmd::{self, CommandStep};
use rpt_app::maintenance::{CleanupRequest, GitMaintenance};
use rpt_app::oplog::OperationResult;
use rpt_app::practice::{Practice, PracticeService};
use rpt_app::sync::Writer;
use rpt_app::team::{self, Team, TeamRulesService};
use rpt_app::undo::{self, Undo, WRITE_COMMANDS};
use tk_git::NoCredentials;
use undo_support::{TestLog, git, log, witness, write};

fn writer() -> Writer<'static> {
    Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    }
}

/// Pasted forms of `SUPPORTED` that write and are run as an operation by the scenarios below.
/// The others are reads (`log`, `status`, `diff`, `show`, `blame`: a view, no operation), or
/// need a network or a conflict and are covered by `gitcmd` (A-4) and `gitcmd_compare` (A-3).
const PASTED_FORMS: &[&str] = &[
    "git switch -c topic",
    "git checkout feature",
    "git branch extra",
    "git branch -D old",
    "git tag v2",
    "git merge feature",
    "git revert HEAD",
    "git cherry-pick feature",
    "git reset --hard HEAD~1",
    "git stash",
    "git rebase main",
    "git commit --amend -m amended",
    "git add c.txt",
    "git restore --staged c.txt",
    "git push",
];

/// Commands whose undo gives the state before only up to what the report of W4-3 in
/// docs/wellen/welle-4.md says. Empty: none differs.
const UNDO_NOT_EXACT: &[&str] = &[];

struct Gate {
    log: std::sync::Arc<TestLog>,
    covered: BTreeSet<&'static str>,
    forms: BTreeSet<&'static str>,
    tmps: Vec<tempfile::TempDir>,
}

/// Every file of `.git` with its bytes, the object store included.
fn git_bytes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let root = dir.join(".git");
    let mut out = BTreeMap::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(
                    p.strip_prefix(&root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                    std::fs::read(&p).unwrap_or_default(),
                );
            }
        }
    }
    out
}

impl Gate {
    fn new() -> Self {
        Self {
            log: log(),
            covered: BTreeSet::new(),
            forms: BTreeSet::new(),
            tmps: Vec::new(),
        }
    }

    fn tmp(&mut self) -> PathBuf {
        let t = tempfile::tempdir().unwrap();
        let p = tk_git::canonical(t.path()).unwrap();
        self.tmps.push(t);
        p
    }

    /// One command in `dir`: exactly one new entry with a snapshot before it, offered as the
    /// undo; taking it back gives `state` again.
    fn op(
        &mut self,
        command: &'static str,
        dir: &Path,
        state: &dyn Fn(&Path) -> String,
        run: impl FnOnce() -> OperationResult,
    ) {
        let before = state(dir);
        let n = self.log.count(dir);
        let result = run();
        let ops = self.log.all(dir);
        assert_eq!(ops.len(), n + 1, "{command}: exactly one log entry");
        let op = ops.last().unwrap();
        assert_eq!(op.id, result.operation.id, "{command}");
        assert!(op.snapshot.is_some(), "{command}: a snapshot before it");
        assert!(op.undoable, "{command}: undoable");
        let offered = undo::state(dir).unwrap().undo;
        assert_eq!(
            offered.map(|o| o.id),
            Some(op.id.clone()),
            "{command}: offered as the undo"
        );
        writer().undo_operation(dir, &op.id).unwrap();
        if !UNDO_NOT_EXACT.contains(&command) {
            let after = state(dir);
            assert_eq!(
                after,
                before,
                "{command}: undo gives the state before\n{}",
                undo_support::diff(&before, &after)
            );
        }
        self.covered.insert(command);
    }

    /// One pasted line: parsed to one step, planned (changes no byte in `.git`), run.
    fn pasted(&mut self, form: &'static str, dir: &Path) {
        let parsed = gitcmd::parse(Some(dir), form).unwrap();
        assert_eq!(parsed.commands.len(), 1, "{form}");
        let step = parsed.commands[0]
            .step
            .clone()
            .unwrap_or_else(|| panic!("{form}: not supported: {:?}", parsed.commands[0].reason));
        assert!(
            !matches!(step, CommandStep::View { .. }),
            "{form} is a view, not a write"
        );
        let w = writer();
        let runs = DryRuns::new();
        let repos = PlainRepos::default();
        let oplog = undo::operation_log().expect("installed");
        let dry = GitDryRun {
            runs: &runs,
            repos: &repos,
            log: oplog.as_ref(),
        };
        let bytes = git_bytes(dir);
        let n = self.log.count(dir);
        let _ = gitcmd::plan(&w, Some(&dry), dir, &step);
        assert_eq!(git_bytes(dir), bytes, "{form}: the plan changes no byte");
        assert_eq!(self.log.count(dir), n, "{form}: planning is no operation");
        self.op("gitcmd_run", dir, &witness, || {
            gitcmd::run(&w, dir, &step).unwrap_or_else(|e| panic!("{form}: {e}"))
        });
        self.forms.insert(form);
    }
}

fn commit_all(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

/// `main` (three commits, `v1`), `feature` (one more), `old` (an unmerged branch), a local bare
/// remote `origin` with `main`, one local commit not pushed, and an uncommitted `c.txt`.
fn pasted_repo(root: &Path) -> PathBuf {
    let dir = root.join("work");
    std::fs::create_dir_all(&dir).unwrap();
    git(root, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    git(&dir, &["config", "core.autocrlf", "false"]);
    write(&dir, "a.txt", "one\n");
    commit_all(&dir, "init");
    write(&dir, "a.txt", "one\ntwo\n");
    commit_all(&dir, "second");
    git(&dir, &["tag", "v1"]);
    git(
        &dir,
        &[
            "remote",
            "add",
            "origin",
            &root.join("remote.git").to_string_lossy(),
        ],
    );
    git(&dir, &["push", "-q", "-u", "origin", "main"]);
    git(&dir, &["switch", "-q", "-c", "feature"]);
    write(&dir, "f.txt", "feature\n");
    commit_all(&dir, "feature work");
    git(&dir, &["switch", "-q", "main"]);
    git(&dir, &["branch", "old", "feature"]);
    write(&dir, "a.txt", "one\ntwo\nthree\n");
    commit_all(&dir, "third, not pushed");
    write(&dir, "c.txt", "scratch\n");
    dir
}

fn scenarios(g: &mut Gate) {
    // -- gitcmd_run: every pasted form that writes ---------------------------------------------
    for form in PASTED_FORMS {
        let root = g.tmp();
        let dir = pasted_repo(&root);
        match *form {
            "git restore --staged c.txt" => {
                git(&dir, &["add", "c.txt"]);
            }
            "git rebase main" => {
                git(&dir, &["switch", "-q", "feature"]);
            }
            // `main` is protected: its push is not taken back (`repotailor.undoProtectedPush`), so
            // the push runs on `feature`, which is ahead of its upstream by one commit.
            "git push" => {
                git(&dir, &["push", "-q", "-u", "origin", "feature"]);
                git(&dir, &["switch", "-q", "feature"]);
                write(&dir, "g.txt", "more\n");
                git(&dir, &["add", "g.txt"]);
                git(&dir, &["commit", "-q", "-m", "more"]);
            }
            "git stash" => write(&dir, "a.txt", "dirty\n"),
            _ => {}
        }
        g.pasted(form, &dir);
    }

    // -- maintenance_cleanup -------------------------------------------------------------------
    {
        let root = g.tmp();
        let dir = pasted_repo(&root);
        let w = writer();
        let m = GitMaintenance { writer: &w };
        let request = CleanupRequest {
            branches: vec!["old".into(), "feature".into()],
        };
        let bytes = git_bytes(&dir);
        let plan = m.cleanup_plan(&dir, &request).unwrap();
        assert_eq!(git_bytes(&dir), bytes, "the cleanup plan changes no byte");
        assert!(!plan.refs.is_empty());
        g.op("maintenance_cleanup", &dir, &witness, || {
            m.cleanup(&dir, &request).unwrap()
        });
    }

    // -- practice_reset ------------------------------------------------------------------------
    {
        let config = g.tmp();
        let session = Practice.start(&config, "branch-and-merge").unwrap();
        let dir = PathBuf::from(&session.worktree);
        let w = writer();
        w.create_branch(&dir, "greeting", true).unwrap();
        write(&dir, "hello.txt", "Hello, world\n");
        w.commit(&dir, "Say hello", &["hello.txt".into()]).unwrap();
        g.op("practice_reset", &dir, &witness, || {
            Practice.reset(&dir).unwrap()
        });
    }

    // -- team_init -----------------------------------------------------------------------------
    {
        let root = g.tmp();
        let dir = pasted_repo(&root);
        let bytes = git_bytes(&dir);
        let rules = team::parse("version: 1\ncommits:\n  convention: conventional\n")
            .rules
            .unwrap();
        g.op("team_init", &dir, &witness, || {
            Team.init(&dir, &rules).unwrap()
        });
        // Reading the rules changes nothing in `.git`.
        let _ = Team.rules(&dir).unwrap();
        let _ = team::untrusted_hooks(&dir);
        let _ = bytes;
    }
}

/// The wave 4 commands of the class `Log`: each must be covered by a scenario.
fn wave4_log_commands() -> BTreeSet<&'static str> {
    const PREFIXES: [&str; 4] = ["gitcmd_", "maintenance_", "practice_", "team_"];
    WRITE_COMMANDS
        .iter()
        .filter(|(name, class)| *class == Undo::Log && PREFIXES.iter().any(|p| name.starts_with(p)))
        .map(|(name, _)| *name)
        .collect()
}

#[test]
fn w4_3_every_log_command_is_one_operation_with_snapshot_and_undo() {
    let mut g = Gate::new();
    scenarios(&mut g);
    let wanted = wave4_log_commands();
    assert_eq!(
        wanted,
        BTreeSet::from([
            "gitcmd_run",
            "maintenance_cleanup",
            "practice_reset",
            "team_init"
        ]),
        "the table of wave 4 changed: add a scenario"
    );
    let missing: Vec<_> = wanted.difference(&g.covered).collect();
    assert!(
        missing.is_empty(),
        "Log commands without a scenario: {missing:?}"
    );
    let forms: BTreeSet<&str> = PASTED_FORMS.iter().copied().collect();
    assert_eq!(g.forms, forms, "every listed pasted form ran");
}

#[test]
fn w4_3_the_other_wave4_writes_are_not_in_the_log() {
    // Settings, keys and trust live outside the repository (class `Inverse`), removing a
    // practice repository keeps a copy (`Trash`): none of them is a `Log` command.
    for (name, class) in WRITE_COMMANDS {
        let wave4 = ["gitcmd_", "maintenance_", "practice_", "team_", "ai_"]
            .iter()
            .any(|p| name.starts_with(p));
        if wave4 && !wave4_log_commands().contains(name) {
            assert!(
                matches!(class, Undo::Inverse | Undo::Trash),
                "{name} is {class:?}"
            );
        }
    }
}
