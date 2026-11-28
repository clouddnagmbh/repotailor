// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 0, gate point G-11: the read operations of the real Git core on a real fixture
//! repository (built with the `git` program, the comparison tool of the tests; the app never
//! needs it). Every command is covered, and one test proves that none of them writes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use rpt_app::AppError;
use rpt_app::git::{self, read};
use tk_git_types::files::GitEntryKind;
use tk_git_types::graph::{GitGraphQuery, GitRefKind};
use tk_git_types::history::GitHistoryQuery;
use tk_git_types::{DiffLineKind, GitFileChange, GitFileState};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .output()
        .expect("git is installed");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit(dir: &Path, message: &str, time: u32) {
    let date = format!("{} +0000", 1_700_000_000 + time);
    let out = Command::new("git")
        .args(["commit", "-q", "-a", "--no-verify", "-m", message])
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A repository with history on `main`, a merged branch `feature`, a tag, a stash, and a working
/// tree with one modified, one deleted and one untracked file.
struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    // `tk_git::canonical` is what the core reports (plain drive paths on Windows).
    let root = tk_git::canonical(tmp.path()).unwrap().join("app");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"]);
    write(&root, "README.md", "# App\nfirst\n");
    write(&root, "src/lib.rs", "pub fn a() {}\n");
    write(&root, "docs/old.txt", "to be removed\n");
    git(&root, &["add", "-A"]);
    commit(&root, "Initial commit", 0);
    write(&root, "README.md", "# App\nfirst\nsecond\n");
    commit(&root, "Describe the app", 10);
    git(&root, &["tag", "v1"]);
    git(&root, &["checkout", "-q", "-b", "feature"]);
    write(&root, "src/feature.rs", "pub fn f() {}\n");
    git(&root, &["add", "-A"]);
    commit(&root, "Add the feature", 20);
    git(&root, &["checkout", "-q", "main"]);
    write(&root, "src/lib.rs", "pub fn a() {}\npub fn b() {}\n");
    commit(&root, "Extend the library", 30);
    let date = format!("{} +0000", 1_700_000_040);
    let out = Command::new("git")
        .args(["merge", "-q", "--no-ff", "-m", "Merge feature", "feature"])
        .current_dir(&root)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_DATE", &date)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // A stash, then the changes the working tree keeps.
    write(&root, "stashed.txt", "x\n");
    git(&root, &["add", "stashed.txt"]);
    git(&root, &["stash", "push", "-q", "-m", "parked"]);
    write(&root, "README.md", "# App\nfirst\nsecond\nthird (edited)\n");
    std::fs::remove_file(root.join("docs/old.txt")).unwrap();
    write(&root, "notes/todo.md", "- write tests\n");
    Fixture { _tmp: tmp, root }
}

/// Every file below `dir` (relative path → bytes), `.git` included: the whole state of a repository.
fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

#[test]
fn the_profile_names_repotailor_and_its_namespace() {
    let profile = git::profile();
    assert_eq!(profile.product.name, "RepoTailor");
    assert_eq!(profile.product.agent, "git/repotailor");
    assert_eq!(profile.product.scope, "repository");
    assert_eq!(profile.namespace.name(), "repotailor");
    assert_eq!(profile.namespace.backup_prefix(), "refs/repotailor/backup/");
    let read: Vec<_> = profile.namespace.backup_prefixes().collect();
    assert_eq!(
        read,
        ["refs/repotailor/backup/", "refs/requesttailor/backup/"]
    );
    assert!(profile.merger.is_none() && profile.scanner.is_none() && profile.files.is_none());
}

#[test]
fn a_folder_inside_the_repository_opens_the_whole_repository() {
    let fx = fixture();
    let repo = git::open(&fx.root.join("src")).unwrap();
    assert!(repo.scope().is_whole());
    assert_eq!(repo.workdir(), fx.root);
    let tmp = tempfile::tempdir().unwrap();
    let plain = tmp.path().join("plain");
    std::fs::create_dir(&plain).unwrap();
    // The temp folder may itself sit in a repository on a developer machine.
    if git::open(tmp.path()).is_err() {
        assert!(matches!(git::open(&plain), Err(AppError::NotFound { .. })));
    }
    assert!(matches!(
        git::open(&tmp.path().join("gone")),
        Err(AppError::Git { .. } | AppError::Io { .. } | AppError::NotFound { .. })
    ));
}

#[test]
fn status_names_the_branch_and_the_changed_files() {
    let fx = fixture();
    let s = read::status(&fx.root).unwrap();
    assert!(s.repo && !s.merging);
    assert_eq!(s.branch.as_deref(), Some("main"));
    let files: Vec<_> = s
        .files
        .iter()
        .map(|f| (f.path.trim_start_matches('/'), f.state))
        .collect();
    assert_eq!(
        files,
        [
            ("README.md", GitFileState::Modified),
            ("docs/old.txt", GitFileState::Deleted),
            ("notes/todo.md", GitFileState::Untracked),
        ]
    );
}

#[test]
fn the_working_copy_lists_the_same_changes_with_a_leading_slash() {
    let fx = fixture();
    let copy = read::working_copy(&fx.root).unwrap();
    assert_eq!(copy.branch.as_deref(), Some("main"));
    assert!(copy.head.is_some() && !copy.detached && copy.operation.is_none());
    let paths: Vec<_> = copy.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["/README.md", "/docs/old.txt", "/notes/todo.md"]);
}

#[test]
fn the_graph_shows_the_merge_with_two_parents_and_all_refs() {
    let fx = fixture();
    let page = read::graph(
        &fx.root,
        &GitGraphQuery {
            skip: 0,
            limit: 50,
            refs: None,
        },
    )
    .unwrap();
    let summaries: Vec<_> = page
        .commits
        .iter()
        .map(|c| c.commit.summary.as_str())
        .collect();
    assert_eq!(summaries.len(), 5, "{summaries:?}");
    assert_eq!(summaries[0], "Merge feature");
    assert_eq!(summaries.last(), Some(&"Initial commit"));
    assert!(!page.more);
    let merge = &page.commits[0];
    assert_eq!(merge.parents.len(), 2);
    assert_eq!(page.head.as_deref(), Some(merge.commit.oid.as_str()));
    let names: Vec<_> = page
        .refs
        .iter()
        .map(|r| (r.name.as_str(), r.kind))
        .collect();
    assert!(names.contains(&("main", GitRefKind::Local)), "{names:?}");
    assert!(names.contains(&("feature", GitRefKind::Local)));
    assert!(names.contains(&("v1", GitRefKind::Tag)));
    // Paging: one commit at a time, in the same order.
    let second = read::graph(
        &fx.root,
        &GitGraphQuery {
            skip: 1,
            limit: 1,
            refs: None,
        },
    )
    .unwrap();
    assert_eq!(second.commits[0].commit.oid, page.commits[1].commit.oid);
    assert!(second.more);
    assert_eq!(read::refs(&fx.root).unwrap(), page.refs);
}

#[test]
fn branches_log_and_revisions() {
    let fx = fixture();
    let branches: Vec<_> = read::branches(&fx.root)
        .unwrap()
        .into_iter()
        .map(|b| (b.name, b.current, b.remote))
        .collect();
    assert_eq!(
        branches,
        [
            ("feature".to_string(), false, false),
            ("main".to_string(), true, false)
        ]
    );
    let log = read::log(&fx.root, 10).unwrap();
    assert_eq!(log[0].summary, "Merge feature");
    assert_eq!(log[0].author, "Ada");
    let head = read::rev_parse(&fx.root, "HEAD").unwrap();
    assert_eq!(head, log[0].oid);
    assert_eq!(read::rev_parse(&fx.root, "HEAD~1").unwrap(), log[1].oid);
    let v1 = read::rev_parse(&fx.root, "v1").unwrap();
    let text = read::show(&fx.root, &v1, "/README.md").unwrap();
    assert_eq!(text.as_deref(), Some("# App\nfirst\nsecond\n"));
    assert_eq!(read::show(&fx.root, &v1, "/nope.txt").unwrap(), None);
    assert!(matches!(
        read::rev_parse(&fx.root, "no-such-rev"),
        Err(AppError::Git { .. })
    ));
}

#[test]
fn the_file_tree_of_a_revision_and_of_the_working_tree() {
    let fx = fixture();
    let at_head: Vec<_> = read::file_tree(&fx.root, Some("HEAD"), "/")
        .unwrap()
        .into_iter()
        .map(|e| (e.path, e.kind))
        .collect();
    assert_eq!(
        at_head,
        [
            ("/docs".to_string(), GitEntryKind::Dir),
            ("/src".to_string(), GitEntryKind::Dir),
            ("/README.md".to_string(), GitEntryKind::File),
        ]
        .into_iter()
        .collect::<Vec<_>>()
    );
    let src = read::file_tree(&fx.root, Some("HEAD"), "/src").unwrap();
    assert_eq!(
        src.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(),
        ["/src/feature.rs", "/src/lib.rs"]
    );
    // The working tree has the untracked folder and shows states.
    let work = read::file_tree(&fx.root, None, "/").unwrap();
    assert!(
        work.iter()
            .any(|e| e.path == "/notes" && e.kind == GitEntryKind::Dir)
    );
    assert!(
        work.iter()
            .any(|e| e.path == "/README.md" && e.state == Some(GitFileState::Modified))
    );
    let notes = read::file_tree(&fx.root, None, "/notes").unwrap();
    assert_eq!(notes[0].path, "/notes/todo.md");
    assert_eq!(notes[0].state, Some(GitFileState::Untracked));
    assert!(!work.iter().any(|e| e.name == ".git"));
}

#[test]
fn file_content_at_a_revision_and_in_the_working_tree() {
    let fx = fixture();
    let committed = read::blob(&fx.root, Some("HEAD"), "/README.md").unwrap();
    assert_eq!(committed.text.as_deref(), Some("# App\nfirst\nsecond\n"));
    assert!(!committed.binary);
    let edited = read::blob(&fx.root, None, "/README.md").unwrap();
    assert_eq!(
        edited.text.as_deref(),
        Some("# App\nfirst\nsecond\nthird (edited)\n")
    );
    assert!(read::blob(&fx.root, Some("HEAD"), "/notes/todo.md").is_err());
}

#[test]
fn line_diffs_of_a_working_tree_change_and_of_a_commit() {
    let fx = fixture();
    let d = read::diff(&fx.root, "README.md").unwrap();
    assert!(!d.binary);
    let added: Vec<_> = d
        .hunks
        .iter()
        .flat_map(|h| &h.lines)
        .filter(|l| l.kind == DiffLineKind::Added)
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(added, ["third (edited)"]);
    let same = read::file_diff(&fx.root, Some("HEAD"), None, "/README.md").unwrap();
    assert_eq!(same.hunks, d.hunks);

    // A commit against its first parent.
    let head = read::rev_parse(&fx.root, "HEAD~1").unwrap(); // "Extend the library"
    let changed = read::changes(&fx.root, None, &head).unwrap();
    assert_eq!(changed.len(), 1);
    assert_eq!(
        (changed[0].path.as_str(), changed[0].change),
        ("/src/lib.rs", GitFileChange::Modified)
    );
    let cd = read::file_diff(&fx.root, None, Some(&head), "/src/lib.rs").unwrap();
    let added: Vec<_> = cd
        .hunks
        .iter()
        .flat_map(|h| &h.lines)
        .filter(|l| l.kind == DiffLineKind::Added)
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(added, ["pub fn b() {}"]);
    // The merge commit against its first parent brings in the feature file.
    let merged = read::changes(&fx.root, None, "HEAD").unwrap();
    assert_eq!(
        merged.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(),
        ["/src/feature.rs"]
    );
}

#[test]
fn blame_attributes_each_line_to_the_commit_that_changed_it() {
    let fx = fixture();
    let b = read::blame(&fx.root, "HEAD", "/README.md").unwrap();
    assert_eq!(b.lines, 3);
    assert!(!b.binary);
    let who: Vec<_> = b
        .hunks
        .iter()
        .map(|h| (h.start, h.lines, h.commit.summary.as_str()))
        .collect();
    assert_eq!(who, [(1, 2, "Initial commit"), (3, 1, "Describe the app")]);
}

#[test]
fn history_views_file_log_search_reflog_and_commit_info() {
    let fx = fixture();
    let log = read::file_log(&fx.root, "/README.md", 10).unwrap();
    assert_eq!(
        log.iter()
            .map(|c| (c.commit.summary.as_str(), c.change))
            .collect::<Vec<_>>(),
        [
            ("Describe the app", GitFileChange::Modified),
            ("Initial commit", GitFileChange::Added)
        ]
    );
    let page = read::search_history(
        &fx.root,
        &GitHistoryQuery {
            message: Some("feature".into()),
            limit: 20,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(page.hits.len(), 2, "{:?}", page.hits);
    let reflog = read::reflog(&fx.root, "HEAD", 10).unwrap();
    assert!(!reflog.is_empty());
    let info = read::commit_info(&fx.root, "HEAD").unwrap();
    assert!(info.message.starts_with("Merge feature"));
    assert_eq!(info.parents.len(), 2);
}

#[test]
fn remotes_stashes_and_the_action_journal() {
    let fx = fixture();
    assert!(read::remotes(&fx.root).unwrap().is_empty());
    let stashes = read::stashes(&fx.root).unwrap();
    assert_eq!(stashes.len(), 1);
    assert!(stashes[0].message.contains("parked"), "{:?}", stashes[0]);
    // RepoTailor has written nothing yet: no journal, no undo.
    assert!(read::last_action(&fx.root).unwrap().is_none());
}

#[test]
fn reading_never_changes_the_repository() {
    let fx = fixture();
    let porcelain = git(&fx.root, &["status", "--porcelain"]);
    let refs = git(&fx.root, &["for-each-ref"]);
    let before = snapshot(&fx.root);
    let rev = read::rev_parse(&fx.root, "HEAD").unwrap();

    read::status(&fx.root).unwrap();
    read::working_copy(&fx.root).unwrap();
    read::diff(&fx.root, "README.md").unwrap();
    read::log(&fx.root, 10).unwrap();
    read::branches(&fx.root).unwrap();
    read::show(&fx.root, &rev, "/README.md").unwrap();
    read::file_log(&fx.root, "/src/lib.rs", 10).unwrap();
    read::graph(
        &fx.root,
        &GitGraphQuery {
            skip: 0,
            limit: 50,
            refs: None,
        },
    )
    .unwrap();
    read::refs(&fx.root).unwrap();
    read::changes(&fx.root, None, &rev).unwrap();
    read::file_diff(&fx.root, Some("HEAD~1"), Some("HEAD"), "/src/feature.rs").unwrap();
    read::remotes(&fx.root).unwrap();
    read::stashes(&fx.root).unwrap();
    read::last_action(&fx.root).unwrap();
    read::file_tree(&fx.root, None, "/").unwrap();
    read::file_tree(&fx.root, Some(&rev), "/src").unwrap();
    read::blob(&fx.root, None, "/README.md").unwrap();
    read::blob(&fx.root, Some(&rev), "/README.md").unwrap();
    read::blame(&fx.root, &rev, "/src/lib.rs").unwrap();
    read::search_history(
        &fx.root,
        &GitHistoryQuery {
            message: Some("a".into()),
            limit: 20,
            ..Default::default()
        },
    )
    .unwrap();
    read::reflog(&fx.root, "HEAD", 10).unwrap();
    read::commit_info(&fx.root, &rev).unwrap();

    assert_eq!(git(&fx.root, &["status", "--porcelain"]), porcelain);
    assert_eq!(git(&fx.root, &["for-each-ref"]), refs);
    assert!(!git(&fx.root, &["for-each-ref", "refs/repotailor"]).contains("repotailor"));
    // Not one byte of the repository or the working tree moved (index, objects, journal, files).
    assert_eq!(snapshot(&fx.root), before);
    assert!(!fx.root.join(".git/repotailor").exists());
}
