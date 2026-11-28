// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand C, gate points C-1 to C-3: the practice ground builds its repositories without
//! `git` and without a network, every task is decided by the state of the repository (solved
//! with `git` on the command line or with RepoTailor's actions), progress lives in the
//! repository, a reset is an operation with undo, a removal goes to the trash. Real `git` is
//! only the witness and the "command line" solver.

mod undo_support;

use std::path::{Path, PathBuf};
use std::process::Command;

use rpt_app::git::types::actions::GitAction;
use rpt_app::practice::{
    LESSONS, PRACTICE_DIR, Practice, PracticeService, PracticeSession, STATE_FILE,
};
use rpt_app::rebase::{GitRebase, RebaseRequest, RebaseService, RebaseStepKind};
use rpt_app::rescue::{SecretProtection, SecretProtectionService};
use rpt_app::sync::Writer;
use tk_git::NoCredentials;
use undo_support::{git, log, write};

fn writer() -> Writer<'static> {
    log();
    Writer {
        profiles: None,
        committed: None,
        signer: None,
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    }
}

struct Ground {
    config: tempfile::TempDir,
}

impl Ground {
    fn new() -> Self {
        log();
        Self {
            config: tempfile::tempdir().unwrap(),
        }
    }

    fn start(&self, lesson: &str) -> (PracticeSession, PathBuf) {
        let s = Practice.start(self.config.path(), lesson).unwrap();
        let dir = PathBuf::from(&s.worktree);
        (s, dir)
    }
}

fn progress(dir: &Path) -> Vec<bool> {
    Practice
        .progress(dir)
        .unwrap()
        .expect("a practice repository")
        .tasks
        .iter()
        .map(|t| t.done)
        .collect()
}

/// `git` with an editor script that rewrites the rebase todo and messages.
fn git_with(dir: &Path, args: &[&str], env: &[(&str, &str)]) {
    let mut c = Command::new("git");
    c.args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_EDITOR", "true");
    for (k, v) in env {
        c.env(k, v);
    }
    let out = c.output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The graph of every branch (RepoTailor's own `refs/repotailor/…` are not shown), as `<subject><decorations>` lines (ids left out).
fn graph(dir: &Path) -> Vec<String> {
    git(
        dir,
        &["log", "--graph", "--branches", "--remotes", "--format=%s%d"],
    )
    .lines()
    .map(|l| l.trim_end().to_owned())
    .collect()
}

// ---- C-1 ----------------------------------------------------------------------------------------

#[test]
fn c1_every_lesson_builds_without_git_and_network_in_the_described_state() {
    // The builder never starts a process and never opens a socket.
    for file in ["practice.rs", "practice/builder.rs", "practice/check.rs"] {
        let src =
            std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file))
                .unwrap();
        for forbidden in [
            "Command::new",
            "std::net",
            "TcpStream",
            "http://",
            "https://",
        ] {
            assert!(!src.contains(forbidden), "{file} uses {forbidden}");
        }
    }

    let ground = Ground::new();
    let expected: &[(&str, &str, &[&str])] = &[
        (
            "first-commit",
            "?? shopping-list.txt\n",
            &["* Start the practice project (HEAD -> main, origin/main)"],
        ),
        (
            "branch-and-merge",
            "",
            &[
                "* Add a greeting (HEAD -> main, origin/main)",
                "* Start the practice project",
            ],
        ),
        (
            "merge-conflict",
            "",
            &[
                "* Cook tomato soup for the main course (HEAD -> main)",
                "| * Cook curry for the main course (curry-night)",
                "|/  ",
                "* Start the menu (origin/main)",
            ],
        ),
        (
            "interactive-rebase",
            "",
            &[
                "* Fixup typo in chapter two (HEAD -> main)",
                "* Add chapter two",
                "* Fix typo",
                "* Add chapter one",
                "* wip",
                "* Start the book (origin/main)",
            ],
        ),
        (
            "undo-anything",
            "?? scratch.txt\n",
            &[
                "* Try a new idea (experiment)",
                "| * Add a to-do list (HEAD -> main, origin/main)",
                "|/  ",
                "* Start the practice project",
            ],
        ),
        (
            "rescue-a-secret",
            "",
            &[
                "* Explain the settings (HEAD -> main)",
                "* Add settings",
                "* Start the practice project (origin/main)",
            ],
        ),
    ];
    for (lesson, status, wanted) in expected {
        let (session, dir) = ground.start(lesson);
        assert_eq!(session.lesson, *lesson);
        assert!(dir.starts_with(ground.config.path().join(PRACTICE_DIR)) || dir.exists());
        assert!(!session.tasks.is_empty());
        assert!(session.tasks.iter().all(|t| !t.done), "{lesson}: open");
        assert!(!session.finished);
        // Every task says how to do it on the command line.
        for t in &session.tasks {
            assert!(!t.command.is_empty(), "{lesson}/{}", t.id);
            assert!(!t.instructions.is_empty() && !t.title.is_empty());
        }
        let remote = dir.parent().unwrap().join("remote.git");
        for repo in [&dir, &remote] {
            let out = Command::new("git")
                .args(["fsck", "--strict", "--no-dangling"])
                .current_dir(repo)
                .output()
                .unwrap();
            assert!(
                out.status.success() && out.stderr.is_empty(),
                "{lesson}: fsck {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        assert_eq!(
            git(&dir, &["status", "--porcelain", "--untracked-files=all"]),
            *status,
            "{lesson}: status"
        );
        // `main` tracks origin/main, the remote is the folder next to the repository.
        assert_eq!(
            git(&dir, &["config", "branch.main.remote"]).trim(),
            "origin"
        );
        assert!(
            git(&dir, &["config", "remote.origin.url"])
                .trim()
                .ends_with("remote.git")
        );
        // Commits of one second have no fixed order in a branching graph: compare the lines.
        let norm = |lines: Vec<String>| {
            let mut v: Vec<String> = lines
                .iter()
                .map(|l| l.trim_matches(|c| "*| /".contains(c)).to_owned())
                .filter(|l| !l.is_empty() && !l.starts_with('\\'))
                .collect();
            v.sort();
            v
        };
        let wanted: Vec<String> = wanted.iter().map(|s| s.to_string()).collect();
        assert_eq!(norm(graph(&dir)), norm(wanted), "{lesson}: graph");
    }
    // Starting twice in a second makes two folders.
    let a = ground.start("first-commit").1;
    let b = ground.start("first-commit").1;
    assert_ne!(a, b);
    assert!(
        Practice
            .start(ground.config.path(), "no-such-lesson")
            .is_err()
    );
    let list = Practice.lessons().unwrap();
    assert_eq!(
        list.iter().map(|l| l.id.as_str()).collect::<Vec<_>>(),
        LESSONS
    );
    for l in &list {
        assert!(l.minutes <= 10, "{}: C-5 budget", l.id);
    }
}

// ---- C-2 ----------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum How {
    CommandLine,
    Tailor,
}

const HOWS: [How; 2] = [How::CommandLine, How::Tailor];

fn expect(dir: &Path, want: &[bool], what: &str) {
    assert_eq!(progress(dir), want, "{what}");
}

#[test]
fn c2_first_commit() {
    for how in HOWS {
        let (_g, dir) = {
            let g = Ground::new();
            let d = g.start("first-commit").1;
            (g, d)
        };
        let w = writer();
        expect(&dir, &[false, false, false], "start");
        if how == How::CommandLine {
            git(&dir, &["add", "shopping-list.txt"]);
        } else {
            rpt_app::staging::stage(&dir, &["shopping-list.txt".into()]).unwrap();
        }
        expect(&dir, &[true, false, false], "staged");
        if how == How::CommandLine {
            git(&dir, &["commit", "-q", "-m", "Add a shopping list"]);
        } else {
            w.commit(&dir, "Add a shopping list", &["shopping-list.txt".into()])
                .unwrap();
        }
        expect(&dir, &[true, true, false], "committed");
        if how == How::CommandLine {
            git(&dir, &["push", "-q"]);
        } else {
            w.push(&dir).unwrap();
        }
        expect(&dir, &[true, true, true], "pushed");
        assert!(Practice.progress(&dir).unwrap().unwrap().finished);
    }
}

#[test]
fn c2_branch_and_merge() {
    for how in HOWS {
        let g = Ground::new();
        let dir = g.start("branch-and-merge").1;
        let w = writer();
        expect(&dir, &[false; 4], "start");
        if how == How::CommandLine {
            git(&dir, &["switch", "-q", "-c", "greeting"]);
        } else {
            w.create_branch(&dir, "greeting", true).unwrap();
        }
        expect(&dir, &[true, false, false, false], "branch");
        write(&dir, "hello.txt", "Hello, world\n");
        if how == How::CommandLine {
            git(&dir, &["commit", "-q", "-am", "Say hello to the world"]);
        } else {
            w.commit(&dir, "Say hello to the world", &["hello.txt".into()])
                .unwrap();
        }
        expect(&dir, &[true, true, false, false], "commit on the branch");
        if how == How::CommandLine {
            git(&dir, &["switch", "-q", "main"]);
            git(&dir, &["merge", "-q", "greeting"]);
        } else {
            w.checkout(&dir, "main").unwrap();
            w.apply(
                &dir,
                &GitAction::Merge {
                    from: "greeting".into(),
                },
            )
            .unwrap();
        }
        expect(&dir, &[true, true, true, false], "merged");
        if how == How::CommandLine {
            git(&dir, &["branch", "-q", "-d", "greeting"]);
        } else {
            w.apply(
                &dir,
                &GitAction::DeleteBranch {
                    name: "greeting".into(),
                    force: false,
                },
            )
            .unwrap();
        }
        // The deleted branch is not looked at any more; what was done stays done.
        expect(&dir, &[true, true, true, true], "deleted");
    }
}

const BOTH: &str =
    "Menu\n----\nStarter: bread\nMain course: tomato soup\nMain course: curry\nDessert: cake\n";

#[test]
fn c2_merge_conflict() {
    for how in HOWS {
        let g = Ground::new();
        let dir = g.start("merge-conflict").1;
        let w = writer();
        expect(&dir, &[false; 4], "start");
        if how == How::CommandLine {
            let out = Command::new("git")
                .args(["merge", "curry-night"])
                .current_dir(&dir)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_COMMITTER_NAME", "x")
                .env("GIT_COMMITTER_EMAIL", "x@example.org")
                .output()
                .unwrap();
            assert!(!out.status.success(), "the merge must conflict");
        } else {
            w.apply(
                &dir,
                &GitAction::Merge {
                    from: "curry-night".into(),
                },
            )
            .unwrap();
        }
        expect(
            &dir,
            &[true, false, false, false],
            "stopped on the conflict",
        );
        // Markers in the file: not resolved, not both-ways.
        if how == How::CommandLine {
            write(&dir, "menu.txt", BOTH);
            git(&dir, &["add", "menu.txt"]);
        } else {
            w.resolve_text(&dir, "menu.txt", BOTH).unwrap();
        }
        expect(&dir, &[true, true, false, false], "resolved");
        if how == How::CommandLine {
            git_with(
                &dir,
                &["commit", "-q", "--no-edit"],
                &[
                    ("GIT_COMMITTER_NAME", "x"),
                    ("GIT_COMMITTER_EMAIL", "x@example.org"),
                    ("GIT_AUTHOR_NAME", "x"),
                    ("GIT_AUTHOR_EMAIL", "x@example.org"),
                ],
            );
        } else {
            w.commit(&dir, "Merge branch 'curry-night'", &[]).unwrap();
        }
        expect(&dir, &[true, true, true, true], "finished");
    }
    // Any way of deciding counts, here one side taken by Git itself; the file has no markers.
    let g = Ground::new();
    let dir = g.start("merge-conflict").1;
    // Committing the conflict markers is not a result.
    let g2 = Ground::new();
    let marked = g2.start("merge-conflict").1;
    let _ = Command::new("git")
        .args(["merge", "curry-night"])
        .current_dir(&marked)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    git(&marked, &["add", "menu.txt"]);
    git_with(
        &marked,
        &["commit", "-q", "--no-edit"],
        &[
            ("GIT_COMMITTER_NAME", "x"),
            ("GIT_COMMITTER_EMAIL", "x@example.org"),
        ],
    );
    expect(&marked, &[true, true, true, false], "markers committed");
    git_with(
        &dir,
        &["merge", "-q", "-X", "theirs", "curry-night"],
        &[
            ("GIT_COMMITTER_NAME", "x"),
            ("GIT_COMMITTER_EMAIL", "x@example.org"),
        ],
    );
    expect(&dir, &[true; 4], "one side only");
}

fn rewrite_script(dir: &Path) -> (String, String) {
    // Rebase todo: fixup the two fix commits. Message editor: a new message for `wip`.
    let seq = dir.join("seq.sh");
    std::fs::write(
        &seq,
        "#!/bin/sh\nsed -e 's/^pick \\(.*\\) Fix typo/fixup \\1 Fix typo/' -e 's/^pick \\(.*\\) Fixup typo in chapter two/fixup \\1 Fixup typo in chapter two/' -e 's/^pick \\(.*\\) wip/reword \\1 wip/' \"$1\" > \"$1.new\" && mv \"$1.new\" \"$1\"\n",
    )
    .unwrap();
    let ed = dir.join("ed.sh");
    std::fs::write(&ed, "#!/bin/sh\necho 'Add an introduction' > \"$1\"\n").unwrap();
    (
        format!("sh {}", seq.display()),
        format!("sh {}", ed.display()),
    )
}

#[test]
fn c2_interactive_rebase() {
    for how in HOWS {
        let g = Ground::new();
        let dir = g.start("interactive-rebase").1;
        let w = writer();
        expect(&dir, &[false; 3], "start");
        if how == How::CommandLine {
            let side = tempfile::tempdir().unwrap();
            // One rebase does both tasks; the Tailor run below shows them one by one.
            let (seq, ed) = rewrite_script(side.path());
            git_with(
                &dir,
                &["rebase", "-i", "origin/main"],
                &[
                    ("GIT_SEQUENCE_EDITOR", seq.as_str()),
                    ("GIT_EDITOR", ed.as_str()),
                ],
            );
        } else {
            let svc = GitRebase {
                writer: &w,
                dry: None,
            };
            let mut req = RebaseRequest {
                branch: None,
                onto: "origin/main".into(),
                upstream: None,
                steps: Vec::new(),
                autosquash: false,
                allow_published: false,
            };
            let todo = svc.todo(&dir, &req).unwrap();
            assert_eq!(todo.items.len(), 5);
            req.steps = todo
                .items
                .iter()
                .map(|i| {
                    let mut s = i.step.clone();
                    if i.subject == "Fix typo" || i.subject.starts_with("Fixup typo") {
                        s.kind = RebaseStepKind::Fixup;
                    }
                    s
                })
                .collect();
            svc.start(&dir, &req).unwrap();
            // Three commits, the files are as before, but `wip` is still there.
            expect(&dir, &[true, false, false], "fixups folded");
            let mut req2 = req.clone();
            let todo = svc
                .todo(
                    &dir,
                    &RebaseRequest {
                        steps: Vec::new(),
                        ..req.clone()
                    },
                )
                .unwrap();
            assert_eq!(todo.items.len(), 3);
            req2.steps = todo
                .items
                .iter()
                .map(|i| {
                    let mut s = i.step.clone();
                    if i.subject == "wip" {
                        s.kind = RebaseStepKind::Reword;
                        s.message = Some("Add an introduction".into());
                    }
                    s
                })
                .collect();
            svc.start(&dir, &req2).unwrap();
        }
        expect(&dir, &[true, true, false], "tidy");
        if how == How::CommandLine {
            git(&dir, &["push", "-q"]);
        } else {
            w.push(&dir).unwrap();
        }
        expect(&dir, &[true, true, true], "pushed");
    }
}

#[test]
fn c2_undo_anything() {
    for how in HOWS {
        let g = Ground::new();
        let dir = g.start("undo-anything").1;
        let w = writer();
        expect(&dir, &[false; 4], "start");
        let tip = git(&dir, &["rev-parse", "experiment"]).trim().to_owned();
        let main = git(&dir, &["rev-parse", "main"]).trim().to_owned();
        if how == How::CommandLine {
            git(&dir, &["branch", "-q", "-D", "experiment"]);
        } else {
            w.apply(
                &dir,
                &GitAction::DeleteBranch {
                    name: "experiment".into(),
                    force: true,
                },
            )
            .unwrap();
        }
        expect(&dir, &[true, false, false, false], "deleted");
        if how == How::CommandLine {
            git(&dir, &["branch", "-q", "experiment", &tip]);
        } else {
            let op = rpt_app::undo::state(&dir)
                .unwrap()
                .undo
                .expect("an operation to undo");
            w.undo_operation(&dir, &op.id).unwrap();
        }
        expect(&dir, &[true, true, false, false], "brought back");
        if how == How::CommandLine {
            git(&dir, &["add", "scratch.txt"]);
            git(&dir, &["commit", "-q", "-m", "Add scratch notes"]);
        } else {
            w.commit(&dir, "Add scratch notes", &["scratch.txt".into()])
                .unwrap();
        }
        expect(&dir, &[true, true, true, false], "committed");
        if how == How::CommandLine {
            git(&dir, &["reset", "-q", "--soft", &main]);
        } else {
            let op = rpt_app::undo::state(&dir)
                .unwrap()
                .undo
                .expect("an operation to undo");
            w.undo_operation(&dir, &op.id).unwrap();
        }
        expect(&dir, &[true, true, true, true], "undone");
    }
    // A branch that was never deleted does not count as "brought back".
    let g = Ground::new();
    let dir = g.start("undo-anything").1;
    git(&dir, &["add", "scratch.txt"]);
    git(&dir, &["commit", "-q", "-m", "Add scratch notes"]);
    expect(&dir, &[false, false, true, false], "committing alone");
}

#[test]
fn c2_rescue_a_secret() {
    for how in HOWS {
        let g = Ground::new();
        let dir = g.start("rescue-a-secret").1;
        let w = writer();
        expect(&dir, &[false; 2], "start");
        if how == How::CommandLine {
            let side = tempfile::tempdir().unwrap();
            let ed = side.path().join("ed.sh");
            // Stops at `Add settings`, replaces the token, amends, continues.
            std::fs::write(
                &ed,
                "#!/bin/sh\nsed -e 's/^pick \\(.*\\) Add settings/edit \\1 Add settings/' \"$1\" > \"$1.new\" && mv \"$1.new\" \"$1\"\n",
            )
            .unwrap();
            let seq = format!("sh {}", ed.display());
            git_with(
                &dir,
                &["rebase", "-i", "origin/main"],
                &[("GIT_SEQUENCE_EDITOR", seq.as_str())],
            );
            write(
                &dir,
                "settings.env",
                "API_TOKEN={{removed}}\nMODE=practice\n",
            );
            git(&dir, &["add", "settings.env"]);
            git_with(
                &dir,
                &["commit", "-q", "--amend", "--no-edit"],
                &[
                    ("GIT_COMMITTER_NAME", "x"),
                    ("GIT_COMMITTER_EMAIL", "x@example.org"),
                ],
            );
            git_with(
                &dir,
                &["rebase", "--continue"],
                &[
                    ("GIT_COMMITTER_NAME", "x"),
                    ("GIT_COMMITTER_EMAIL", "x@example.org"),
                ],
            );
        } else {
            // The push is stopped first, naming the commit.
            let stopped = w.push(&dir).unwrap_err().to_string();
            assert!(stopped.contains("Push stopped"), "{stopped}");
            let l = log();
            let svc = SecretProtection {
                log: Some(&*l),
                source: rpt_app::oplog::OperationSource::App,
            };
            let findings = svc.scan_history(&dir).unwrap();
            assert!(!findings.is_empty());
            svc.rescue(
                &dir,
                &rpt_app::rescue::RescueRequest {
                    findings,
                    replacement: "{{removed}}".into(),
                },
            )
            .unwrap();
        }
        expect(&dir, &[true, false], "rescued");
        if how == How::CommandLine {
            git(&dir, &["push", "-q"]);
        } else {
            w.push(&dir).unwrap();
        }
        expect(&dir, &[true, true], "pushed");
    }
}

// ---- C-3 ----------------------------------------------------------------------------------------

#[test]
fn c3_progress_lives_in_the_repository_and_survives_a_look_from_git() {
    let g = Ground::new();
    let dir = g.start("first-commit").1;
    let file = dir.join(".git").join(STATE_FILE);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"version\": 1") && text.contains("first-commit"));
    git(&dir, &["add", "shopping-list.txt"]);
    progress(&dir);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"stage\""), "{text}");
    // `git status` on the command line is the same repository: nothing outside `.git/repotailor`.
    assert_eq!(
        git(&dir, &["status", "--porcelain"]).trim(),
        "A  shopping-list.txt"
    );
    // A normal repository is not a practice repository.
    let plain = tempfile::tempdir().unwrap();
    git(plain.path(), &["init", "-q"]);
    assert!(Practice.progress(plain.path()).unwrap().is_none());
    // A damaged file is an error and stays as it is.
    std::fs::write(&file, "{ not json").unwrap();
    assert!(Practice.progress(&dir).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ not json");
    // So is a file of a newer version.
    std::fs::write(
        &file,
        r#"{"version":9,"lesson":"first-commit","started":1,"start":{"heads":{},"remote":{}}}"#,
    )
    .unwrap();
    assert!(Practice.progress(&dir).is_err());
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("\"version\":9")
    );
}

fn state_of(dir: &Path) -> String {
    undo_support::witness(dir)
}

#[test]
fn c3_reset_is_an_operation_with_undo() {
    let g = Ground::new();
    let dir = g.start("branch-and-merge").1;
    let remote = dir.parent().unwrap().join("remote.git");
    let w = writer();
    let start = state_of(&dir);
    let remote_start = git(&remote, &["for-each-ref"]);
    w.create_branch(&dir, "greeting", true).unwrap();
    write(&dir, "hello.txt", "Hello, world\n");
    w.commit(&dir, "Say hello to the world", &["hello.txt".into()])
        .unwrap();
    w.checkout(&dir, "main").unwrap();
    w.apply(
        &dir,
        &GitAction::Merge {
            from: "greeting".into(),
        },
    )
    .unwrap();
    w.push(&dir).unwrap();
    write(&dir, "extra.txt", "a new file\n");
    expect(&dir, &[true, true, true, false], "before the reset");
    let before = state_of(&dir);
    assert_ne!(before, start);

    let done = Practice.reset(&dir).unwrap();
    assert!(done.operation.action == rpt_app::practice::ACTION_RESET);
    assert_eq!(state_of(&dir), start, "the start state comes back");
    assert_eq!(git(&remote, &["for-each-ref"]), remote_start);
    expect(&dir, &[false; 4], "progress is cleared");
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");

    // Undo takes the reset back (the practice remote stays as the reset left it).
    w.undo_operation(&dir, &done.operation.id).unwrap();
    assert_eq!(
        git(&dir, &["rev-parse", "main"]),
        before_ref(&before, "refs/heads/main")
    );
    assert!(dir.join("extra.txt").exists());
    // A repository that is not a practice repository is refused.
    let plain = tempfile::tempdir().unwrap();
    git(plain.path(), &["init", "-q"]);
    assert!(Practice.reset(plain.path()).is_err());
}

fn before_ref(witness: &str, name: &str) -> String {
    let line = witness
        .lines()
        .find(|l| l.ends_with(&format!(" {name}")))
        .unwrap();
    format!("{}\n", line.split(' ').next().unwrap())
}

#[test]
fn c3_remove_moves_the_folder_to_the_trash() {
    let g = Ground::new();
    let (_, dir) = g.start("first-commit");
    let folder = dir.parent().unwrap().to_path_buf();
    Practice.remove(g.config.path(), &dir).unwrap();
    assert!(!folder.exists());
    let trash = g.config.path().join("trash").join(PRACTICE_DIR);
    let kept: Vec<_> = std::fs::read_dir(&trash).unwrap().flatten().collect();
    assert_eq!(kept.len(), 1);
    let kept = kept[0].path();
    assert!(kept.join("repository/.git").exists() && kept.join("remote.git").exists());
    assert!(
        kept.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("first-commit-")
    );
    // Only practice repositories can be removed, never another folder.
    let other = tempfile::tempdir().unwrap();
    git(other.path(), &["init", "-q"]);
    assert!(Practice.remove(g.config.path(), other.path()).is_err());
    assert!(other.path().join(".git").exists());
    assert!(Practice.remove(g.config.path(), g.config.path()).is_err());
}
