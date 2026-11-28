// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 2, strand B, gate points B-1, B-3, B-4 and B-5 (docs/wellen/welle-2.md): every write
//! is one operation in the operation log, its undo is the identity of undo invariant 2 (real
//! `git` is the witness), a stale undo is refused without any change, and the undo of an undo is
//! the redo. The log is strand A's `GitOperationLog`, the one the app installs
//! (`RPT_UNDO_LOG=memory`: the fake `MemoryLog` of tests/undo_support); the undo engine only
//! speaks the `OperationLog` trait.

mod undo_support;

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use rpt_app::AppError;
use rpt_app::flow::{FlowKind, FlowRequest, FlowService, GitFlow};
use rpt_app::oplog::Operation;
use rpt_app::staging;
use rpt_app::sync::Writer;
use rpt_app::undo::{self, Undo, WRITE_COMMANDS};
use tk_git::NoCredentials;
use tk_git_types::actions::GitAction;
use tk_git_types::index::{GitHunkSelection, GitPatch, GitPatchSide, GitStagedCommit};
use tk_git_types::{DiffLineKind, GitResolution};
use undo_support::*;

/// A writer without profiles, signer or credentials (local remotes need none), with the log of
/// the test process installed.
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

/// The fixed start of the generator: a failing case names its index, and the same index always
/// builds the same repository.
const SEED: u64 = 0x6769_7474_6169_6c72;
/// Executed cases per action (gate: at least 64).
const CASES: usize = 64;
/// Cases tried at most per action (some are refused by the plan, which must change nothing).
const ATTEMPTS: usize = 160;
const WORKERS: usize = 4;

type Run = Box<dyn FnOnce(&Writer<'_>, &Case) -> Result<(), AppError>>;

/// A generated case and the write to run on it.
struct Setup {
    case: Case,
    run: Run,
}

fn seed_of(name: &str, i: usize) -> u64 {
    // FNV-1a of the name, so every action has its own cases.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    SEED ^ h ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

/// Both sides of a case: the working copy (with the stack metadata) and, for the sync actions,
/// the remote's refs.
fn seen(case: &Case) -> String {
    let mut out = witness(&case.work);
    out.push_str("\nstacks:\n");
    out.push_str(&stack_meta(&case.work));
    if let Some(remote) = &case.remote {
        out.push_str("\nremote:\n");
        out.push_str(&git(
            remote,
            &["for-each-ref", "--format=%(objectname) %(refname)"],
        ));
    }
    out
}

/// Gate point B-1 for one action: runs `setup` on generated repositories until `CASES` of them
/// ran; each run must be exactly one operation with a snapshot before it, `UndoApi.state` must
/// offer it, its undo must give the witness from before, and (every fourth case) the redo the
/// witness from after. A refused write must change nothing.
fn property(name: &str, tags: &[&str], setup: fn(&mut Rng) -> Option<Setup>) {
    let log = log();
    let next = AtomicUsize::new(0);
    let ran = AtomicUsize::new(0);
    let refused = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..WORKERS {
            s.spawn(|| {
                let w = writer();
                loop {
                    if ran.load(Ordering::SeqCst) >= CASES {
                        return;
                    }
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= ATTEMPTS {
                        return;
                    }
                    let mut rng = Rng::new(seed_of(name, i));
                    let Some(Setup { case, run }) = setup(&mut rng) else {
                        continue;
                    };
                    let work = case.work.clone();
                    let at = format!("{name}, case {i}");
                    let before = seen(&case);
                    let count = log.count(&work);
                    if let Err(e) = run(&w, &case) {
                        let now = seen(&case);
                        assert!(
                            now == before,
                            "{at}: refused ({e}) but changed:\n{}",
                            diff(&before, &now)
                        );
                        refused.lock().unwrap().push(format!("{i}: {e}"));
                        continue;
                    }
                    let after = seen(&case);
                    assert_ne!(after, before, "{at}: changed nothing");
                    let ops = log.all(&work);
                    assert_eq!(
                        ops.len(),
                        count + 1,
                        "{at}: one operation per write: {ops:#?}"
                    );
                    let op = ops.last().unwrap();
                    assert!(
                        tags.contains(&op.action.as_str()),
                        "{at}: logged as {}",
                        op.action
                    );
                    assert!(
                        op.snapshot.is_some() && op.undoable,
                        "{at}: snapshot before"
                    );

                    let state = undo::state(&work).unwrap();
                    let offered = state
                        .undo
                        .unwrap_or_else(|| panic!("{at}: nothing to undo"));
                    assert_eq!(offered.id, op.id, "{at}: the newest operation is offered");
                    assert_eq!(offered.stale, None, "{at}: not stale right after");
                    let back = w
                        .undo_operation(&work, &offered.id)
                        .unwrap_or_else(|e| panic!("{at}: undo: {e}"));
                    assert_eq!(back.operation.undoes.as_deref(), Some(op.id.as_str()));
                    let undone = seen(&case);
                    assert!(
                        undone == before,
                        "{at}: apply + undo is not the identity:\n{}",
                        diff(&before, &undone)
                    );
                    // The redo of a parked switch's undo goes through the snapshot (parking takes
                    // its own refs back, the kit's journal has no steps for it): strand A's
                    // restore, which the fake log cannot do.
                    let fake = std::env::var("RPT_UNDO_LOG").as_deref() == Ok("memory");
                    if i.is_multiple_of(4) && !(fake && op.action.ends_with("-parked")) {
                        let redo = undo::state(&work)
                            .unwrap()
                            .redo
                            .unwrap_or_else(|| panic!("{at}: nothing to redo"));
                        assert_eq!(
                            redo.id, back.operation.id,
                            "{at}: the undo is offered to redo"
                        );
                        w.redo_operation(&work, &redo.id)
                            .unwrap_or_else(|e| panic!("{at}: redo: {e}"));
                        let redone = seen(&case);
                        assert!(
                            redone == after,
                            "{at}: the redo is not the state after:\n{}",
                            diff(&after, &redone)
                        );
                    }
                    ran.fetch_add(1, Ordering::SeqCst);
                    drop(case);
                }
            });
        }
    });
    let ran = ran.load(Ordering::SeqCst);
    let refused = refused.into_inner().unwrap();
    assert!(
        ran >= CASES,
        "{name}: only {ran} cases ran ({} refused): {refused:#?}",
        refused.len()
    );
}

// ---- histories ----------------------------------------------------------------------------

/// `main` with one to three commits (and sometimes a tag).
fn main_history(rng: &mut Rng, im: &mut Import) -> Vec<u32> {
    let mut tree = first_tree(rng);
    let mut marks = vec![im.commit("main", &[], &tree, "init")];
    for n in 0..rng.below(3) {
        tree = change_tree(rng, &tree, &TRACKED);
        let last = *marks.last().unwrap();
        marks.push(im.commit("main", &[last], &tree, &format!("change {n}")));
    }
    if rng.chance(30) {
        im.tag("v1", marks[0]);
    }
    marks
}

/// A local repository on `main`, maybe with a stash entry.
fn local(rng: &mut Rng) -> (Case, Import) {
    log();
    let mut im = Import::default();
    let marks = main_history(rng, &mut im);
    let tmp = tempfile::tempdir().unwrap();
    let work = tk_git::canonical(tmp.path()).unwrap().join("work");
    init(&work, &im, "main");
    let head = im.trees[marks.last().unwrap()].clone();
    maybe_stash(rng, &work, &head);
    (
        Case {
            tmp,
            work,
            remote: None,
            head,
        },
        im,
    )
}

/// The first half of the tracked files moves on `main`, the second half on `other`.
const MAIN_SIDE: [&str; 4] = ["README.md", "a.txt", "src/lib.rs", "src/deep/notes.txt"];
const OTHER_SIDE: [&str; 4] = ["docs/with space.txt", "data.bin", "run-me.sh", "z.txt"];

/// `main` and `other` from a common commit; `conflict`: both change `a.txt`, else they change
/// disjoint files. Checked out: `main`.
fn branched(rng: &mut Rng, conflict: bool) -> Case {
    log();
    let mut im = Import::default();
    let mut base = first_tree(rng);
    base.insert("a.txt".into(), (0o100644, text(rng)));
    let root = im.commit("main", &[], &base, "init");
    let mut tree = base.clone();
    let mut tip = root;
    for n in 0..rng.below(3) {
        tree = change_tree(rng, &tree, &MAIN_SIDE);
        tip = im.commit("main", &[tip], &tree, &format!("main {n}"));
    }
    let mut theirs = base.clone();
    let mut other = root;
    for n in 0..1 + rng.below(2) {
        theirs = change_tree(rng, &theirs, &OTHER_SIDE);
        other = im.commit("other", &[other], &theirs, &format!("other {n}"));
    }
    if conflict {
        let ours = tree
            .get("a.txt")
            .map(|(_, b)| b.clone())
            .unwrap_or_default();
        tree.insert(
            "a.txt".into(),
            (0o100644, [ours.as_slice(), b"ours\n"].concat()),
        );
        tip = im.commit("main", &[tip], &tree, "main conflict");
        let mine = theirs
            .get("a.txt")
            .map(|(_, b)| b.clone())
            .unwrap_or_default();
        theirs.insert(
            "a.txt".into(),
            (0o100644, [mine.as_slice(), b"theirs\n"].concat()),
        );
        im.commit("other", &[other], &theirs, "other conflict");
    }
    if rng.chance(30) {
        im.tag("v1", root);
    }
    let tmp = tempfile::tempdir().unwrap();
    let work = tk_git::canonical(tmp.path()).unwrap().join("work");
    init(&work, &im, "main");
    let _ = tip;
    maybe_stash(rng, &work, &tree);
    Case {
        tmp,
        work,
        remote: None,
        head: tree,
    }
}

/// A bare remote with `main` (two to four commits) and a clone of it on `main`.
fn cloned(rng: &mut Rng) -> (Case, Vec<String>) {
    log();
    let mut im = Import::default();
    let mut tree = first_tree(rng);
    let mut marks = vec![im.commit("main", &[], &tree, "init")];
    for n in 0..1 + rng.below(3) {
        tree = change_tree(rng, &tree, &TRACKED);
        let last = *marks.last().unwrap();
        marks.push(im.commit("main", &[last], &tree, &format!("change {n}")));
    }
    let tmp = tempfile::tempdir().unwrap();
    let base = tk_git::canonical(tmp.path()).unwrap();
    let remote = base.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    im.run(&remote);
    git(&base, &["clone", "-q", remote.to_str().unwrap(), "work"]);
    let work = base.join("work");
    let mut config = std::fs::read_to_string(work.join(".git/config")).unwrap();
    config.push_str("[user]\n\tname = Ada\n\temail = ada@example.org\n");
    // `main` is protected: its pushes are undone only where the repository allows it.
    config.push_str("[repotailor]\n\tundoProtectedPush = true\n");
    std::fs::write(work.join(".git/config"), config).unwrap();
    // Commit ids, oldest first.
    let ids: Vec<String> = git(&remote, &["rev-list", "--reverse", "main"])
        .lines()
        .map(str::to_owned)
        .collect();
    let mut trees: Vec<Tree> = Vec::new();
    for m in &marks {
        trees.push(im.trees[m].clone());
    }
    let head = trees.last().unwrap().clone();
    (
        Case {
            tmp,
            work,
            remote: Some(remote),
            head,
        },
        ids,
    )
}

/// Tracked files that are the same in both trees (local changes there block nothing).
fn same_in(a: &Tree, b: &Tree) -> Vec<&'static str> {
    TRACKED
        .iter()
        .copied()
        .filter(|p| a.get(*p) == b.get(*p))
        .collect()
}

fn slash(rng: &mut Rng, path: &str) -> String {
    if rng.chance(50) {
        format!("/{path}")
    } else {
        path.to_owned()
    }
}

/// Paths whose working file differs from the index (untracked ones included).
fn unstaged_paths(dir: &Path) -> Vec<String> {
    git(
        dir,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
        ],
    )
    .split('\0')
    .filter(|e| e.len() > 3 && e.as_bytes()[1] != b' ')
    .map(|e| e[3..].to_owned())
    .collect()
}

fn staged_paths(dir: &Path) -> Vec<String> {
    git(dir, &["diff", "--cached", "--name-only", "--no-renames"])
        .lines()
        .map(str::to_owned)
        .collect()
}

/// A random choice of hunks and lines of `side`'s diff of `path`; `None` when it has none.
fn chosen(rng: &mut Rng, work: &Path, path: &str, side: GitPatchSide) -> Option<GitPatch> {
    let d = staging::index_diff(work, &format!("/{path}"), side).ok()?;
    if d.diff.hunks.is_empty() {
        return None;
    }
    let mut hunks = Vec::new();
    for (h, hunk) in d.diff.hunks.iter().enumerate() {
        if !rng.chance(60) {
            continue;
        }
        let changed: Vec<u32> = hunk
            .lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind != DiffLineKind::Context)
            .map(|(i, _)| i as u32)
            .collect();
        let lines = if rng.chance(50) {
            None
        } else {
            Some(rng.some(&changed))
        };
        hunks.push(GitHunkSelection {
            hunk: h as u32,
            lines,
        });
    }
    if hunks.is_empty() {
        hunks.push(GitHunkSelection {
            hunk: rng.below(d.diff.hunks.len()) as u32,
            lines: None,
        });
    }
    Some(GitPatch {
        path: d.diff.path.clone(),
        side,
        old: d.old,
        new: d.new,
        hunks,
    })
}

/// A local repository where one text file has unstaged changes (others may too).
fn with_edited_file(rng: &mut Rng, stage_it: bool) -> Option<(Case, String)> {
    let (case, _) = local(rng);
    let texts = text_files(&case.head);
    let path = rng.pick(&texts).clone();
    let old = case.head[&path].1.clone();
    let others: Vec<&str> = TRACKED.iter().copied().filter(|p| *p != path).collect();
    dirty(rng, &case.work, &case.head, &others, 30);
    write(&case.work, &path, edit(rng, &old));
    if stage_it {
        git(&case.work, &["add", "--", &path]);
        if rng.chance(40) {
            let now = std::fs::read(case.work.join(&path)).unwrap();
            write(&case.work, &path, edit(rng, &now));
        }
    }
    Some((case, path))
}

// ---- B-1 ----------------------------------------------------------------------------------

#[test]
fn b1_commit() {
    property("commit", &["commit"], |rng| {
        let (case, _) = local(rng);
        let changed = dirty(rng, &case.work, &case.head, &TRACKED, 40);
        if changed.is_empty() {
            return None;
        }
        let paths: Vec<String> = rng.some(&changed).iter().map(|p| slash(rng, p)).collect();
        let message = format!("commit {}", rng.below(1000));
        Some(Setup {
            case,
            run: Box::new(move |w, c| w.commit(&c.work, &message, &paths).map(|_| ())),
        })
    });
}

#[test]
fn b1_commit_from_the_index() {
    property("commit staged", &["commit"], |rng| {
        let (case, _) = local(rng);
        dirty(rng, &case.work, &case.head, &TRACKED, 100);
        if staged_paths(&case.work).is_empty() {
            return None;
        }
        let message = format!("staged {}", rng.below(1000));
        Some(Setup {
            case,
            run: Box::new(move |w, c| {
                w.commit_staged(&c.work, &GitStagedCommit { message })
                    .map(|_| ())
            }),
        })
    });
}

#[test]
fn b1_amend() {
    property("amend", &["amend"], |rng| {
        let (case, _) = local(rng);
        let changed = dirty(rng, &case.work, &case.head, &TRACKED, 30);
        let paths: Vec<String> = if changed.is_empty() || rng.chance(30) {
            Vec::new()
        } else {
            rng.some(&changed).iter().map(|p| slash(rng, p)).collect()
        };
        let message = Some(format!("amended {}", rng.below(1000)));
        Some(Setup {
            case,
            run: Box::new(move |w, c| {
                w.apply(
                    &c.work,
                    &GitAction::Amend {
                        message,
                        paths,
                        staged: false,
                    },
                )
                .map(|_| ())
            }),
        })
    });
}

#[test]
fn b1_create_branch() {
    property("create branch", &["create-branch"], |rng| {
        let (case, _) = local(rng);
        dirty(rng, &case.work, &case.head, &TRACKED, 30);
        let name = format!("topic/{}", rng.below(1000));
        let switch = rng.chance(50);
        Some(Setup {
            case,
            run: Box::new(move |w, c| w.create_branch(&c.work, &name, switch)),
        })
    });
}

#[test]
fn b1_switch() {
    property("switch", &["switch", "switch-parked"], |rng| {
        let case = branched(rng, false);
        let other = git(&case.work, &["ls-tree", "-r", "--name-only", "other"]);
        let _ = other;
        let may: Vec<&str> = if rng.chance(50) {
            MAIN_SIDE.to_vec()
        } else {
            Vec::new()
        };
        dirty(rng, &case.work, &case.head, &may, 30);
        let tags = git(&case.work, &["tag", "--list"]);
        let target = if tags.contains("v1") && rng.chance(25) {
            "v1".to_owned()
        } else {
            "other".to_owned()
        };
        Some(Setup {
            case,
            run: Box::new(move |w, c| w.checkout(&c.work, &target)),
        })
    });
}

#[test]
fn b1_pull_fast_forward() {
    property("pull", &["pull"], |rng| {
        let (case, ids) = cloned(rng);
        // Local main behind, the remote-tracking ref maybe behind too (as after an old fetch).
        let back = 1 + rng.below(ids.len() - 1);
        let local_at = ids.len() - 1 - back;
        git(&case.work, &["reset", "-q", "--hard", &ids[local_at]]);
        let tracking_at = local_at + rng.below(back + 1);
        git(
            &case.work,
            &["update-ref", "refs/remotes/origin/main", &ids[tracking_at]],
        );
        let at = git(&case.work, &["ls-tree", "-r", "HEAD"]);
        let _ = at;
        // Local changes only where the incoming commits change nothing.
        let local_tree = tree_at(&case.work, &ids[local_at]);
        let may = same_in(&local_tree, &case.head);
        dirty(rng, &case.work, &local_tree, &may, 30);
        Some(Setup {
            case,
            run: Box::new(|w, c| w.pull(&c.work).map(|_| ())),
        })
    });
}

/// The files of `rev` as a [`Tree`] (modes and bytes), read with `git`.
fn tree_at(dir: &Path, rev: &str) -> Tree {
    let mut tree = Tree::new();
    for line in git(dir, &["ls-tree", "-r", "-z", rev]).split('\0') {
        let Some((meta, path)) = line.split_once('\t') else {
            continue;
        };
        let mut parts = meta.split(' ');
        let mode = u32::from_str_radix(parts.next().unwrap(), 8).unwrap();
        let id = parts.nth(1).unwrap();
        let bytes = git_out(dir, &["cat-file", "blob", id]).stdout;
        tree.insert(path.to_owned(), (mode, bytes));
    }
    tree
}

#[test]
fn b1_merge() {
    property("merge", &["merge"], |rng| {
        let case = branched(rng, false);
        // A merge refuses uncommitted changes to tracked files (the refusal changes nothing,
        // checked on every refused case); untracked files stay.
        dirty(rng, &case.work, &case.head, &[], 0);
        Some(Setup {
            case,
            run: Box::new(|w, c| {
                w.apply(
                    &c.work,
                    &GitAction::Merge {
                        from: "other".into(),
                    },
                )
                .map(|_| ())
            }),
        })
    });
}

#[test]
fn b1_merge_with_conflict() {
    property("merge with conflict", &["merge"], |rng| {
        let case = branched(rng, true);
        // A merge refuses uncommitted changes to tracked files (the refusal changes nothing,
        // checked on every refused case); untracked files stay.
        dirty(rng, &case.work, &case.head, &[], 0);
        Some(Setup {
            case,
            run: Box::new(|w, c| {
                let r = w.apply(
                    &c.work,
                    &GitAction::Merge {
                        from: "other".into(),
                    },
                )?;
                assert!(
                    matches!(
                        r.outcome,
                        Some(tk_git_types::GitPullResult::Conflicts { .. })
                    ),
                    "a conflict: {r:?}"
                );
                Ok(())
            }),
        })
    });
}

#[test]
fn b1_push() {
    property("push", &["push"], |rng| {
        let (case, _) = cloned(rng);
        for n in 0..1 + rng.below(2) {
            let texts = text_files(&case.head);
            let path = rng.pick(&texts).clone();
            let now = std::fs::read(case.work.join(&path)).unwrap();
            write(&case.work, &path, edit(rng, &now));
            git(&case.work, &["commit", "-q", "-am", &format!("local {n}")]);
        }
        let head = tree_at(&case.work, "HEAD");
        dirty(rng, &case.work, &head, &TRACKED, 30);
        Some(Setup {
            case,
            run: Box::new(|w, c| w.push(&c.work).map(|_| ())),
        })
    });
}

#[test]
fn b1_publish() {
    property("publish", &["publish"], |rng| {
        let (case, _) = cloned(rng);
        let branch = format!("feature-{}", rng.below(1000));
        git(&case.work, &["switch", "-q", "-c", &branch]);
        if rng.chance(70) {
            let texts = text_files(&case.head);
            let path = rng.pick(&texts).clone();
            let now = std::fs::read(case.work.join(&path)).unwrap();
            write(&case.work, &path, edit(rng, &now));
            git(&case.work, &["commit", "-q", "-am", "feature"]);
        }
        let head = tree_at(&case.work, "HEAD");
        dirty(rng, &case.work, &head, &TRACKED, 30);
        Some(Setup {
            case,
            run: Box::new(move |w, c| {
                w.apply(
                    &c.work,
                    &GitAction::Publish {
                        branch,
                        remote: "origin".into(),
                    },
                )
                .map(|_| ())
            }),
        })
    });
}

#[test]
fn b1_resolve_conflict() {
    property("resolve", &["resolve"], |rng| {
        let case = branched(rng, true);
        // The merge is started with real `git` (it stops at the conflict).
        let out = git_out(&case.work, &["merge", "-q", "--no-edit", "other"]);
        assert!(!out.status.success(), "the merge stops at a conflict");
        let conflicted: Vec<String> = git(&case.work, &["diff", "--name-only", "--diff-filter=U"])
            .lines()
            .map(str::to_owned)
            .collect();
        let path = rng.pick(&conflicted).clone();
        let how = rng.below(3);
        let text = format!("resolved {}\n", rng.below(1000));
        let shown = slash(rng, &path);
        Some(Setup {
            case,
            run: Box::new(move |w, c| match how {
                0 => w.resolve(&c.work, &shown, GitResolution::Ours),
                1 => w.resolve(&c.work, &shown, GitResolution::Theirs),
                _ => w.resolve_text(&c.work, &shown, &text),
            }),
        })
    });
}

#[test]
fn b1_stage() {
    property("stage", &["stage"], |rng| {
        let (case, _) = local(rng);
        dirty(rng, &case.work, &case.head, &TRACKED, 30);
        let unstaged = unstaged_paths(&case.work);
        if unstaged.is_empty() {
            return None;
        }
        let paths: Vec<String> = rng.some(&unstaged).iter().map(|p| slash(rng, p)).collect();
        Some(Setup {
            case,
            run: Box::new(move |_, c| staging::stage(&c.work, &paths)),
        })
    });
}

#[test]
fn b1_unstage() {
    property("unstage", &["unstage"], |rng| {
        let (case, _) = local(rng);
        dirty(rng, &case.work, &case.head, &TRACKED, 100);
        let staged = staged_paths(&case.work);
        if staged.is_empty() {
            return None;
        }
        let paths: Vec<String> = rng.some(&staged).iter().map(|p| slash(rng, p)).collect();
        Some(Setup {
            case,
            run: Box::new(move |_, c| staging::unstage(&c.work, &paths)),
        })
    });
}

#[test]
fn b1_stage_patch() {
    property("stage patch", &["stage-patch"], |rng| {
        let (case, path) = with_edited_file(rng, false)?;
        let patch = chosen(rng, &case.work, &path, GitPatchSide::Unstaged)?;
        Some(Setup {
            case,
            run: Box::new(move |_, c| staging::stage_patch(&c.work, &patch)),
        })
    });
}

#[test]
fn b1_unstage_patch() {
    property("unstage patch", &["unstage-patch"], |rng| {
        let (case, path) = with_edited_file(rng, true)?;
        let patch = chosen(rng, &case.work, &path, GitPatchSide::Staged)?;
        Some(Setup {
            case,
            run: Box::new(move |_, c| staging::unstage_patch(&c.work, &patch)),
        })
    });
}

#[test]
fn b1_discard_patch() {
    property("discard patch", &["discard-patch"], |rng| {
        let staged = rng.chance(20);
        let (case, path) = with_edited_file(rng, staged)?;
        let patch = chosen(rng, &case.work, &path, GitPatchSide::Unstaged)?;
        Some(Setup {
            case,
            run: Box::new(move |_, c| staging::discard_patch(&c.work, &patch)),
        })
    });
}

#[test]
fn b1_restore_a_discard() {
    property("restore discard", &["restore-discard"], |rng| {
        let (case, path) = with_edited_file(rng, false)?;
        let patch = chosen(rng, &case.work, &path, GitPatchSide::Unstaged)?;
        staging::discard_patch(&case.work, &patch).ok()?;
        if rng.chance(30) {
            // Typed on after the discard: restoring keeps that too (its own backup).
            let now = std::fs::read(case.work.join(&path)).unwrap();
            write(
                &case.work,
                &path,
                [now.as_slice(), b"typed later\n"].concat(),
            );
        }
        let shown = slash(rng, &path);
        Some(Setup {
            case,
            run: Box::new(move |_, c| staging::restore_discard(&c.work, &shown)),
        })
    });
}

// ---- deleting branches (git-flow finish, stacked branches) ------------------------------------

/// The `[stack "…"]` entries of `.git/repotailor/config`, as `git config` lists them.
fn stack_meta(work: &Path) -> String {
    let out = git_out(
        work,
        &[
            "config",
            "-f",
            ".git/repotailor/config",
            "--get-regexp",
            r"^stack\.",
        ],
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Tracks `branch` on `parent` in the stack metadata (what `StackApi.track` writes; the app
/// writes the entries sorted by name, so call it in that order).
fn track(work: &Path, branch: &str, parent: &str) {
    std::fs::create_dir_all(work.join(".git/repotailor")).unwrap();
    let base = git(work, &["merge-base", parent, branch]);
    for (key, value) in [("parent", parent), ("base", base.trim())] {
        git(
            work,
            &[
                "config",
                "-f",
                ".git/repotailor/config",
                &format!("stack.{branch}.{key}"),
                value,
            ],
        );
    }
}

#[test]
fn b1_delete_branch_or_tag() {
    property("delete branch", &["delete-branch", "delete-tag"], |rng| {
        let case = branched(rng, false);
        dirty(rng, &case.work, &case.head, &TRACKED, 30);
        // Half of the cases stack `other` on `main`, some with a branch on top of it (deleting
        // `other` hangs it on `main`). In the order the app writes them (by name).
        if rng.chance(50) {
            if rng.chance(50) {
                git(&case.work, &["branch", "-q", "child", "other"]);
                track(&case.work, "child", "other");
            }
            track(&case.work, "other", "main");
        }
        let tags = git(&case.work, &["tag", "--list"]);
        let action = if tags.contains("v1") && rng.chance(30) {
            GitAction::DeleteTag { name: "v1".into() }
        } else {
            GitAction::DeleteBranch {
                name: "other".into(),
                // `other` is not merged: without force the plan refuses (and changes nothing).
                force: rng.chance(80),
            }
        };
        Some(Setup {
            case,
            run: Box::new(move |w, c| w.apply(&c.work, &action).map(|_| ())),
        })
    });
}

/// A repository set up for git-flow (`main`, `develop`, the default prefixes) with the branch
/// `other` of [`branched`] renamed to `feature/x` (`feature`) or `release/1.0`, maybe stacked on
/// `develop`.
fn flow_ready(rng: &mut Rng, feature: bool) -> (Case, FlowRequest) {
    let case = branched(rng, false);
    let w = &case.work;
    for (key, value) in [
        ("gitflow.branch.master", "main"),
        ("gitflow.branch.develop", "develop"),
        ("gitflow.prefix.feature", "feature/"),
        ("gitflow.prefix.release", "release/"),
        ("gitflow.prefix.hotfix", "hotfix/"),
        ("gitflow.prefix.versiontag", ""),
    ] {
        git(w, &["config", key, value]);
    }
    let (kind, name, branch) = if feature {
        (FlowKind::Feature, "x", "feature/x")
    } else {
        (FlowKind::Release, "1.0", "release/1.0")
    };
    // `develop` is `main`, or the commit the branch started from (its merge is then a
    // fast-forward, made `--no-ff`).
    let start = if rng.chance(50) {
        "main".to_owned()
    } else {
        git(w, &["merge-base", "main", "other"]).trim().to_owned()
    };
    git(w, &["branch", "-q", "develop", &start]);
    git(w, &["branch", "-q", "-m", "other", branch]);
    if rng.chance(50) {
        track(w, branch, "develop");
    }
    (
        case,
        FlowRequest {
            kind,
            name: name.into(),
            message: None,
        },
    )
}

#[test]
fn b1_flow_finish() {
    property("flow finish", &["flow-finish"], |rng| {
        let feature = rng.chance(70);
        let (case, request) = flow_ready(rng, feature);
        Some(Setup {
            case,
            run: Box::new(move |w, c| GitFlow { writer: w }.finish(&c.work, &request).map(|_| ())),
        })
    });
}

/// B-4 for deletions: undo gives the state before (the deleted branch and its stack entry
/// back, its child on it again), redo the state after (deleted again, the entry gone, the child
/// on `main`), byte for byte, and undo again the state before.
#[test]
fn b4_undo_and_redo_of_a_deleted_stacked_branch_and_of_a_flow_finish() {
    let w = writer();
    let case = branched(&mut fixed(14), false);
    git(&case.work, &["branch", "-q", "child", "other"]);
    track(&case.work, "child", "other");
    track(&case.work, "other", "main");
    let before = seen(&case);
    let done = w
        .apply(
            &case.work,
            &GitAction::DeleteBranch {
                name: "other".into(),
                force: true,
            },
        )
        .unwrap();
    assert!(done.undo.is_some());
    let after = seen(&case);
    assert!(!after.contains("refs/heads/other\n"), "{after}");
    let meta = stack_meta(&case.work);
    assert!(!meta.contains("stack.other."), "{meta}");
    assert!(meta.contains("stack.child.parent main"), "{meta}");
    let op = undo::state(&case.work).unwrap().undo.unwrap();
    let u = w.undo_operation(&case.work, &op.id).unwrap().operation;
    check_case(&case, "undo", &before);
    let r = w.redo_operation(&case.work, &u.id).unwrap().operation;
    check_case(&case, "redo", &after);
    w.undo_operation(&case.work, &r.id).unwrap();
    check_case(&case, "undo of the redo", &before);

    // git-flow: finishing a stacked feature merges it into develop and deletes it.
    let (case, request) = flow_ready(&mut fixed(15), true);
    if !stack_meta(&case.work).contains("feature/x") {
        track(&case.work, "feature/x", "develop");
    }
    let before = seen(&case);
    let done = GitFlow { writer: &w }.finish(&case.work, &request).unwrap();
    let after = seen(&case);
    assert!(!after.contains("refs/heads/feature/x\n"), "{after}");
    assert!(!stack_meta(&case.work).contains("feature/x"));
    let u = w
        .undo_operation(&case.work, &done.operation.id)
        .unwrap()
        .operation;
    check_case(&case, "flow undo", &before);
    let r = w.redo_operation(&case.work, &u.id).unwrap().operation;
    check_case(&case, "flow redo", &after);
    w.undo_operation(&case.work, &r.id).unwrap();
    check_case(&case, "flow undo of the redo", &before);
}

fn check_case(case: &Case, what: &str, want: &str) {
    let now = seen(case);
    assert!(now == want, "{what}:\n{}", diff(want, &now));
}

// ---- B-3 ----------------------------------------------------------------------------------

/// The undo of the newest operation is offered as stale and refused in plain words; nothing
/// changes and nothing is logged.
fn refused_as_stale(case: &Case, words: &str) {
    let log = log();
    let w = writer();
    let state = undo::state(&case.work).unwrap();
    let op = state
        .undo
        .unwrap_or_else(|| panic!("an operation to undo: {:#?}", log.all(&case.work)));
    let stale = op
        .stale
        .clone()
        .unwrap_or_else(|| panic!("offered as stale: {op:#?}\n{}", witness(&case.work)));
    assert!(stale.contains(words), "{stale}");
    let before = seen(case);
    let count = log.count(&case.work);
    let e = w.undo_operation(&case.work, &op.id).unwrap_err();
    let message = e.to_string();
    assert!(
        message.contains("Cannot undo") && message.contains(words),
        "{message}"
    );
    assert!(
        !message.contains("refs/") && !message.contains("oid"),
        "plain words: {message}"
    );
    assert!(seen(case) == before, "a refused undo changes nothing");
    assert_eq!(log.count(&case.work), count, "a refused undo is not logged");
}

fn fixed(seed: u64) -> Rng {
    Rng::new(SEED ^ seed)
}

#[test]
fn b3_a_commit_on_the_command_line_makes_the_undo_stale() {
    let (case, _) = local(&mut fixed(1));
    let w = writer();
    write(&case.work, "a.txt", "mine\n");
    w.commit(&case.work, "Mine", &["a.txt".into()]).unwrap();
    git(
        &case.work,
        &["commit", "-q", "--allow-empty", "-m", "on the command line"],
    );
    refused_as_stale(&case, "changed since");
}

#[test]
fn b3_a_reset_on_the_command_line_makes_the_undo_stale() {
    let (case, _) = local(&mut fixed(2));
    let w = writer();
    write(&case.work, "a.txt", "mine\n");
    w.commit(&case.work, "Mine", &["a.txt".into()]).unwrap();
    git(&case.work, &["reset", "-q", "--hard", "HEAD~1"]);
    refused_as_stale(&case, "changed since");
}

#[test]
fn b3_a_file_edited_since_makes_the_undo_stale() {
    let mut rng = fixed(3);
    let (case, path) = with_edited_file(&mut rng, false).unwrap();
    let patch = chosen(&mut rng, &case.work, &path, GitPatchSide::Unstaged).unwrap();
    staging::discard_patch(&case.work, &patch).unwrap();
    let now = std::fs::read(case.work.join(&path)).unwrap();
    write(
        &case.work,
        &path,
        [now.as_slice(), b"typed since\n"].concat(),
    );
    refused_as_stale(&case, "changed since");

    // A switch wrote the files of the other branch; one of them is edited since.
    let case = branched(&mut fixed(4), false);
    let w = writer();
    let differ = git(&case.work, &["diff", "--name-only", "main", "other"]);
    let path = differ
        .lines()
        .next()
        .expect("the branches differ")
        .to_owned();
    w.checkout(&case.work, "other").unwrap();
    // A file the switch wrote (one the branches differ in); a file both have alike would come
    // along, as with `git switch`.
    write(&case.work, &path, "edited after the switch\n");
    refused_as_stale(&case, "changed since");
}

#[test]
fn b3_head_switched_since_makes_the_undo_stale() {
    let case = branched(&mut fixed(5), false);
    let w = writer();
    write(&case.work, "a.txt", "mine\n");
    w.commit(&case.work, "Mine", &["a.txt".into()]).unwrap();
    git(&case.work, &["switch", "-q", "other"]);
    refused_as_stale(&case, "since");
}

#[test]
fn b3_a_push_to_a_protected_branch_is_offered_with_the_reason() {
    let (case, _) = cloned(&mut fixed(7));
    git(
        &case.work,
        &["config", "--unset", "repotailor.undoProtectedPush"],
    );
    write(&case.work, "a.txt", "mine\n");
    git(&case.work, &["add", "-A"]);
    git(&case.work, &["commit", "-q", "-m", "local"]);
    writer().push(&case.work).unwrap();
    refused_as_stale(&case, "protected branch");
}

#[test]
fn b3_a_stale_redo_is_refused_too() {
    let (case, _) = local(&mut fixed(6));
    let w = writer();
    write(&case.work, "a.txt", "mine\n");
    w.commit(&case.work, "Mine", &["a.txt".into()]).unwrap();
    let op = undo::state(&case.work).unwrap().undo.unwrap();
    w.undo_operation(&case.work, &op.id).unwrap();
    git(
        &case.work,
        &["commit", "-q", "--allow-empty", "-m", "on the command line"],
    );
    let redo = undo::state(&case.work).unwrap().redo.expect("the undo");
    assert!(redo.stale.is_some());
    let before = seen(&case);
    let e = w.redo_operation(&case.work, &redo.id).unwrap_err();
    assert!(e.to_string().starts_with("Cannot redo"), "{e}");
    assert!(seen(&case) == before);
}

// ---- B-4 ----------------------------------------------------------------------------------

/// Runs `run`, undoes and redoes it through `UndoApi.state`; the redo gives the state after
/// identically and the log holds the operation, its undo and the redo (each taking back the
/// one before).
fn redone(case: &Case, run: impl FnOnce(&Writer<'_>)) {
    let log = log();
    let w = writer();
    let start = log.count(&case.work);
    run(&w);
    let after = seen(case);
    let op = undo::state(&case.work).unwrap().undo.unwrap();
    let u = w.undo_operation(&case.work, &op.id).unwrap().operation;
    assert_ne!(seen(case), after);
    let state = undo::state(&case.work).unwrap();
    assert_eq!(state.redo.as_ref().map(|o| &o.id), Some(&u.id));
    let r = w.redo_operation(&case.work, &u.id).unwrap().operation;
    let redone = seen(case);
    assert!(redone == after, "{}", diff(&after, &redone));
    let ops: Vec<Operation> = log.all(&case.work).into_iter().skip(start).collect();
    let tags: Vec<&str> = ops.iter().map(|o| o.action.as_str()).collect();
    assert_eq!(tags[1..], ["undo", "redo"], "{tags:?}");
    assert_eq!(ops[1].undoes.as_deref(), Some(ops[0].id.as_str()));
    assert_eq!(ops[2].undoes.as_deref(), Some(ops[1].id.as_str()));
    assert!(ops.iter().all(|o| o.snapshot.is_some()));
    assert_eq!(r.id, ops[2].id);
    // After the redo, ⌘Z takes the redo back, and there is nothing more to redo.
    let state = undo::state(&case.work).unwrap();
    assert_eq!(state.undo.map(|o| o.id), Some(r.id));
    assert_eq!(state.redo, None);
}

#[test]
fn b4_redo_of_a_commit() {
    let (case, _) = local(&mut fixed(10));
    write(&case.work, "a.txt", "mine\n");
    redone(&case, |w| {
        w.commit(&case.work, "Mine", &["a.txt".into()]).unwrap();
    });
}

#[test]
fn b4_redo_of_a_push_sends_it_again() {
    let (case, _) = cloned(&mut fixed(11));
    write(&case.work, "a.txt", "mine\n");
    git(&case.work, &["add", "-A"]);
    git(&case.work, &["commit", "-q", "-m", "local"]);
    redone(&case, |w| {
        w.push(&case.work).unwrap();
    });
}

#[test]
fn b4_redo_of_staged_lines_and_of_a_conflicted_merge() {
    let mut rng = fixed(12);
    let (case, path) = with_edited_file(&mut rng, false).unwrap();
    let patch = chosen(&mut rng, &case.work, &path, GitPatchSide::Unstaged).unwrap();
    redone(&case, |_| staging::stage_patch(&case.work, &patch).unwrap());

    let case = branched(&mut fixed(13), true);
    redone(&case, |w| {
        w.apply(
            &case.work,
            &GitAction::Merge {
                from: "other".into(),
            },
        )
        .unwrap();
    });
}

#[test]
fn b4_a_new_operation_after_an_undo_ends_the_redo() {
    let (case, _) = local(&mut fixed(14));
    let w = writer();
    write(&case.work, "a.txt", "mine\n");
    write(&case.work, "new.txt", "new\n");
    w.commit(&case.work, "Mine", &["a.txt".into()]).unwrap();
    let op = undo::state(&case.work).unwrap().undo.unwrap();
    w.undo_operation(&case.work, &op.id).unwrap();
    assert!(undo::state(&case.work).unwrap().redo.is_some());
    staging::stage(&case.work, &["new.txt".into()]).unwrap();
    let state = undo::state(&case.work).unwrap();
    assert_eq!(state.redo, None);
    assert_eq!(state.undo.unwrap().action, "stage");
    // Two undos in a row walk back: the stage, then nothing (the commit is undone already).
    let op = undo::state(&case.work).unwrap().undo.unwrap();
    w.undo_operation(&case.work, &op.id).unwrap();
    assert_eq!(undo::state(&case.work).unwrap().undo, None);
}

// ---- B-5 ----------------------------------------------------------------------------------

/// Write commands of the classes `Journal` and `Log` that other strands build and test (their
/// own gate points prove one operation with a snapshot each; once their service is reachable
/// from `rpt-app` without the app, a driver here may replace the entry).
const ELSEWHERE: &[(&str, &str)] = &[
    ("tm_restore", "strand A, gate point A-4"),
    ("tm_resolve_recovery", "strand A, gate point A-5"),
    ("dryrun_accept", "strand C, gate point C-2"),
    ("secrets_rescue", "strand F, gate point F-2"),
    // Wave 3 (docs/wellen/welle-3.md): each strand proves one operation with a snapshot in its
    // own test, and W3-4 (`wave3_gate.rs`) runs over all of them.
    ("rebase_start", "wave 3, strand A, gate point A-5"),
    ("rebase_continue", "wave 3, strand A, gate point A-5"),
    ("rebase_skip", "wave 3, strand A, gate point A-5"),
    ("rebase_abort", "wave 3, strand A, gate point A-5"),
    ("rebase_pull", "wave 3, strand A, gate point A-7"),
    ("lease_push", "wave 3, strand B, gate point B-3"),
    ("stacks_create", "wave 3, strand C, gate point C-1"),
    ("stacks_restack", "wave 3, strand C, gate point C-2"),
    ("stacks_push", "wave 3, strand C, gate point C-3"),
    ("flow_init", "wave 3, strand C, gate point C-5"),
    ("flow_start", "wave 3, strand C, gate point C-5"),
    ("flow_finish", "wave 3, strand C, gate point C-5"),
    ("submodules_update", "wave 3, strand D, gate point D-2"),
    ("submodules_add", "wave 3, strand D, gate point D-3"),
    ("submodules_remove", "wave 3, strand D, gate point D-3"),
    ("submodules_commit", "wave 3, strand D, gate point D-4"),
    ("sparse_set", "wave 3, strand D, gate point D-5"),
    ("lfs_pull", "wave 3, strand E, gate point E-4"),
    ("lfs_track", "wave 3, strand E, gate point E-6"),
    ("lfs_untrack", "wave 3, strand E, gate point E-6"),
    ("tools_merge", "wave 3, strand F, gate point F-6"),
    // Wave 4 (docs/wellen/welle-4.md): the same rule, W4-3 (`wave4_gate.rs`) runs over all.
    ("gitcmd_run", "wave 4, strand A, gate point A-4"),
    ("maintenance_cleanup", "wave 4, strand B, gate point B-2"),
    ("practice_reset", "wave 4, strand C, gate point C-3"),
    ("team_init", "wave 4, strand D, gate point W4-3"),
    // Wave 7 (docs/wellen/welle-7.md): the same rule, W7 (`wave7_gate.rs`) runs over all.
    ("lockfile_regenerate", "wave 7, strand E, gate point E-2"),
    // Wave 8 (tests/back.rs, b4): going back is one switch operation with undo.
    ("git_switch_back", "wave 8, back, gate point b4"),
];

/// Runs the command `name` once on a fresh repository, as the desktop command does.
fn drive(name: &str) -> Option<Box<dyn FnOnce() -> (Case, usize)>> {
    fn on(case: Case, run: impl FnOnce(&Writer<'_>, &Path)) -> (Case, usize) {
        let log = log();
        let w = writer();
        let before = log.count(&case.work);
        run(&w, &case.work);
        let n = log.count(&case.work) - before;
        (case, n)
    }
    fn edited() -> Case {
        let (case, _) = local(&mut fixed(20));
        write(&case.work, "a.txt", "mine\n");
        case
    }
    let d: Box<dyn FnOnce() -> (Case, usize)> = match name {
        "git_apply" => Box::new(|| {
            on(edited(), |w, p| {
                w.apply(
                    p,
                    &GitAction::CreateBranch {
                        name: "x".into(),
                        start: "HEAD".into(),
                        switch: false,
                    },
                )
                .unwrap();
            })
        }),
        "git_undo" => Box::new(|| {
            let case = edited();
            let w = writer();
            let r = w
                .apply(
                    &case.work,
                    &GitAction::CreateBranch {
                        name: "x".into(),
                        start: "HEAD".into(),
                        switch: false,
                    },
                )
                .unwrap();
            let id = r.undo.unwrap().id;
            on(case, |w, p| {
                w.undo_entry(p, &id).unwrap();
            })
        }),
        "git_commit" => Box::new(|| {
            on(edited(), |w, p| {
                w.commit(p, "Mine", &["a.txt".into()]).unwrap();
            })
        }),
        "git_commit_staged" => Box::new(|| {
            let case = edited();
            git(&case.work, &["add", "a.txt"]);
            on(case, |w, p| {
                w.commit_staged(
                    p,
                    &GitStagedCommit {
                        message: "Mine".into(),
                    },
                )
                .unwrap();
            })
        }),
        "git_checkout" => Box::new(|| {
            on(branched(&mut fixed(21), false), |w, p| {
                w.checkout(p, "other").unwrap()
            })
        }),
        "git_create_branch" => {
            Box::new(|| on(edited(), |w, p| w.create_branch(p, "x", true).unwrap()))
        }
        "git_pull" => Box::new(|| {
            let (case, ids) = cloned(&mut fixed(22));
            git(&case.work, &["reset", "-q", "--hard", &ids[0]]);
            on(case, |w, p| {
                w.pull(p).unwrap();
            })
        }),
        "git_resolve" | "git_resolve_text" => {
            let text = name == "git_resolve_text";
            Box::new(move || {
                let case = branched(&mut fixed(23), true);
                git_out(&case.work, &["merge", "-q", "--no-edit", "other"]);
                on(case, |w, p| {
                    if text {
                        w.resolve_text(p, "/a.txt", "both\n").unwrap();
                    } else {
                        w.resolve(p, "/a.txt", GitResolution::Theirs).unwrap();
                    }
                })
            })
        }
        "git_push" => Box::new(|| {
            let (case, _) = cloned(&mut fixed(24));
            write(&case.work, "a.txt", "mine\n");
            git(&case.work, &["add", "-A"]);
            git(&case.work, &["commit", "-q", "-m", "local"]);
            on(case, |w, p| {
                w.push(p).unwrap();
            })
        }),
        "git_stage" => Box::new(|| {
            on(edited(), |_, p| {
                staging::stage(p, &["a.txt".into()]).unwrap()
            })
        }),
        "git_unstage" => Box::new(|| {
            let case = edited();
            git(&case.work, &["add", "a.txt"]);
            on(case, |_, p| staging::unstage(p, &["a.txt".into()]).unwrap())
        }),
        "git_stage_patch" | "git_unstage_patch" | "git_discard_patch" | "git_restore_discard" => {
            let name = name.to_owned();
            Box::new(move || {
                let mut rng = fixed(25);
                let staged = name == "git_unstage_patch";
                let (case, path) = with_edited_file(&mut rng, staged).unwrap();
                let side = if staged {
                    GitPatchSide::Staged
                } else {
                    GitPatchSide::Unstaged
                };
                let patch = chosen(&mut rng, &case.work, &path, side).unwrap();
                if name == "git_restore_discard" {
                    staging::discard_patch(&case.work, &patch).unwrap();
                }
                on(case, |_, p| match name.as_str() {
                    "git_stage_patch" => staging::stage_patch(p, &patch).unwrap(),
                    "git_unstage_patch" => staging::unstage_patch(p, &patch).unwrap(),
                    "git_discard_patch" => staging::discard_patch(p, &patch).unwrap(),
                    _ => staging::restore_discard(p, &path).unwrap(),
                })
            })
        }
        "undo_undo" | "undo_redo" => {
            let redo = name == "undo_redo";
            Box::new(move || {
                let case = edited();
                let w = writer();
                w.commit(&case.work, "Mine", &["a.txt".into()]).unwrap();
                let op = undo::state(&case.work).unwrap().undo.unwrap();
                if redo {
                    let u = w.undo_operation(&case.work, &op.id).unwrap().operation;
                    on(case, |w, p| {
                        w.redo_operation(p, &u.id).unwrap();
                    })
                } else {
                    on(case, |w, p| {
                        w.undo_operation(p, &op.id).unwrap();
                    })
                }
            })
        }
        "parking_switch" | "parking_unpark" => {
            let unpark = name == "parking_unpark";
            Box::new(move || {
                use rpt_app::parking::{GitParking, ParkingService};
                let case = branched(&mut fixed(26), false);
                write(&case.work, "a.txt", "parked\n");
                let log = log();
                let w = writer();
                if unpark {
                    GitParking::new(&w, log.as_ref())
                        .switch(&case.work, "other")
                        .unwrap();
                    git(&case.work, &["switch", "-q", "main"]);
                }
                on(case, |w, p| {
                    let service = GitParking::new(w, log.as_ref());
                    if unpark {
                        service.unpark(p, "main").unwrap();
                    } else {
                        service.switch(p, "other").unwrap();
                    }
                })
            })
        }
        _ => return None,
    };
    Some(d)
}

#[test]
fn b5_every_write_command_logs_exactly_one_operation() {
    let log = log();
    let mut missing = Vec::new();
    for (name, class) in WRITE_COMMANDS {
        let Some(run) = drive(name) else {
            if matches!(class, Undo::Journal | Undo::Log)
                && !ELSEWHERE.iter().any(|(n, _)| n == name)
            {
                missing.push(*name);
            }
            continue;
        };
        let (case, n) = run();
        assert_eq!(n, 1, "{name}: exactly one operation");
        let op = log.all(&case.work).pop().unwrap();
        let snapshot = op
            .snapshot
            .as_deref()
            .unwrap_or_else(|| panic!("{name}: snapshot"));
        assert!(
            git_out(&case.work, &["rev-parse", "--verify", "-q", snapshot])
                .status
                .success(),
            "{name}: the snapshot {snapshot} is in the repository"
        );
        assert!(op.undoable, "{name}");
    }
    assert!(
        missing.is_empty(),
        "write commands of class Journal or Log without a driver: {missing:?}"
    );
}
