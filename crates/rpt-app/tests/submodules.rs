// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand D, gate points D-1 to D-4 (docs/wellen/welle-3.md): the submodule list equals
//! `git submodule status --recursive` and `git status`; initializing and updating equals
//! `git submodule update --init --recursive` (local remotes), blocks local changes and is one
//! operation whose undo sets every submodule back; adding and removing equal `git submodule add`
//! and `git submodule deinit` plus `git rm`; a submodule opens as a tab of its own, and the
//! parent commits its new pointer. Also the case of the gate's hand demo W3-9: a submodule at a
//! tagged commit, checked out detached (as `kit/` in RepoTailor's own repository). Real `git`
//! builds the repositories and is the witness; the code under test never runs it.

mod tm_support;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rpt_app::submodules::{
    self, GitSubmodules, SubmoduleAdd, SubmoduleService, SubmoduleState, SubmoduleUpdate,
};
use rpt_app::sync::Writer;
use rpt_app::{oplog::OperationLog, timemachine, undo};
use tk_git::NoCredentials;
use tm_support::{disk, fsck_clean, git, run, write};

fn log() -> Arc<dyn OperationLog> {
    let log: Arc<dyn OperationLog> = timemachine::operation_log();
    undo::install_operation_log(Arc::clone(&log));
    log
}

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

fn service() -> GitSubmodules {
    log();
    GitSubmodules::default()
}

/// `git` that may read and clone local repositories as submodules.
fn sg(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "protocol.file.allow=always"];
    all.extend_from_slice(args);
    git(dir, &all)
}

fn repo(dir: &Path, file: &str) {
    std::fs::create_dir_all(dir).unwrap();
    git(dir, &["init", "-q", "-b", "main"]);
    git(dir, &["config", "user.name", "Ada"]);
    git(dir, &["config", "user.email", "ada@example.org"]);
    git(dir, &["config", "core.autocrlf", "false"]);
    write(dir, file, &format!("{file}\n"));
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "init"]);
}

/// `inner` (one file), `lib` (with `inner` as the submodule `deep`), `app` (with `lib` as the
/// submodule `lib`, relative URLs).
struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tk_git::canonical(tmp.path()).unwrap();
        repo(&root.join("inner"), "i.txt");
        repo(&root.join("lib"), "l.txt");
        sg(
            &root.join("lib"),
            &["submodule", "add", "-q", "../inner", "deep"],
        );
        git(&root.join("lib"), &["commit", "-qm", "deep"]);
        repo(&root.join("app"), "a.txt");
        sg(
            &root.join("app"),
            &["submodule", "add", "-q", "../lib", "lib"],
        );
        git(&root.join("app"), &["commit", "-qm", "lib"]);
        Self { _tmp: tmp, root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// A fresh clone of `app` without its submodules.
    fn clone(&self, name: &str) -> PathBuf {
        git(&self.root, &["clone", "-q", "app", name]);
        let dir = self.path(name);
        git(&dir, &["config", "user.name", "Ada"]);
        git(&dir, &["config", "user.email", "ada@example.org"]);
        dir
    }
}

fn status_recursive(dir: &Path) -> String {
    // The `(describe)` part names refs; both sides have the same, but only ids and paths count.
    git(dir, &["submodule", "status", "--recursive"])
        .lines()
        .map(|l| l.split(" (").next().unwrap_or(l).to_owned() + "\n")
        .collect()
}

fn config(dir: &Path, key: &str) -> String {
    let out = run(dir, &["config", "--get-all", key]);
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// What Git keeps of a checked-out submodule at `rel` of `dir`.
fn module_seen(dir: &Path, rel: &str) -> String {
    let sub = dir.join(rel);
    let gd = tm_support::git_dir(&sub);
    let refs: String = git(&sub, &["for-each-ref", "--format=%(objectname) %(refname)"])
        .lines()
        .filter(|l| !l.contains(" refs/repotailor/") && !l.ends_with("refs/remotes/origin/HEAD"))
        .map(|l| format!("{l}\n"))
        .collect();
    format!(
        "git dir: {}\nHEAD: {}dot git: {}worktree: {}origin: {}refs:\n{refs}status:\n{}",
        gd.strip_prefix(dir).unwrap().display(),
        std::fs::read_to_string(gd.join("HEAD")).unwrap(),
        std::fs::read_to_string(sub.join(".git")).unwrap(),
        config(&sub, "core.worktree"),
        config(&sub, "remote.origin.url"),
        git(&sub, &["status", "--porcelain"]),
    )
}

/// Everything of the parent: index, status, submodule status, the submodules' configuration,
/// every file (submodules' too).
fn whole(dir: &Path) -> String {
    format!(
        "index:\n{}status:\n{}submodules:\n{}config:\n{}{}files:\n{}",
        git(dir, &["ls-files", "-s"]),
        git(dir, &["status", "--porcelain"]),
        status_recursive(dir),
        config(dir, "submodule.lib.url"),
        config(dir, "submodule.lib.active"),
        disk(dir),
    )
}

#[test]
fn d1_submodule_list_equals_git_submodule_status() {
    let w = World::new();
    let ours = w.clone("ours");
    let list = submodules::list(&ours).unwrap();
    assert_eq!(list.len(), 1);
    let lib = &list[0];
    assert_eq!((lib.name.as_str(), lib.path.as_str()), ("lib", "/lib"));
    assert_eq!(lib.url, "../lib");
    assert_eq!(lib.state, SubmoduleState::Uninitialized);
    assert_eq!(lib.checked_out, None);
    let line = status_recursive(&ours);
    assert_eq!(line, format!("-{} lib\n", lib.recorded.as_deref().unwrap()));

    sg(
        &ours,
        &["submodule", "update", "-q", "--init", "--recursive"],
    );
    let list = submodules::list(&ours).unwrap();
    let lib = &list[0];
    assert_eq!(lib.state, SubmoduleState::Current);
    assert_eq!(lib.url, w.path("lib").to_string_lossy());
    assert_eq!(lib.recorded, lib.checked_out);
    assert_eq!(lib.nested.len(), 1);
    let deep = &lib.nested[0];
    assert_eq!(
        (deep.path.as_str(), deep.state),
        ("/lib/deep", SubmoduleState::Current)
    );
    let expected: String = [lib, deep]
        .iter()
        .map(|s| format!(" {} {}\n", s.recorded.as_deref().unwrap(), &s.path[1..]))
        .collect();
    assert_eq!(status_recursive(&ours), expected);

    // New commits in `lib` ("+"), a changed file in `lib/deep` (modified content).
    let lib_dir = ours.join("lib");
    write(&lib_dir, "l.txt", "newer\n");
    git(
        &lib_dir,
        &[
            "-c",
            "user.name=Ada",
            "-c",
            "user.email=a@b",
            "commit",
            "-qam",
            "newer",
        ],
    );
    write(&lib_dir.join("deep"), "i.txt", "edited\n");
    let list = submodules::list(&ours).unwrap();
    let lib = &list[0];
    let deep = &lib.nested[0];
    assert_eq!(lib.state, SubmoduleState::OtherCommit);
    assert_eq!(deep.state, SubmoduleState::Modified);
    let now = git(&lib_dir, &["rev-parse", "HEAD"]);
    assert_eq!(lib.checked_out.as_deref(), Some(now.trim()));
    let status = status_recursive(&ours);
    assert!(
        status.starts_with(&format!("+{} lib\n", now.trim())),
        "{status}"
    );
    assert!(status.contains(&format!(" {} lib/deep", deep.recorded.as_deref().unwrap())));
    // `git status`: new commits and modified content.
    let v2 = git(&ours, &["status", "--porcelain=v2"]);
    assert!(
        v2.contains(" SCM. ") || v2.contains(" SC.. ") || v2.contains(" SCMU "),
        "{v2}"
    );
    let v2 = git(&lib_dir, &["status", "--porcelain=v2"]);
    assert!(v2.contains(" S.M. ") && v2.contains(" deep"), "{v2}");
}

#[test]
fn d2_submodule_update_equals_git_submodule_update_init_recursive() {
    let w = World::new();
    let ours = w.clone("ours");
    let theirs = w.clone("theirs");
    let before = whole(&ours);
    let config_before = std::fs::read(ours.join(".git/config")).unwrap();
    sg(
        &theirs,
        &["submodule", "update", "-q", "--init", "--recursive"],
    );

    let s = service();
    let done = s
        .update(
            &ours,
            &SubmoduleUpdate {
                paths: Vec::new(),
                init: true,
                recursive: true,
            },
        )
        .unwrap();
    assert_eq!(done.operation.action, submodules::ACTION_UPDATE);
    assert!(done.operation.snapshot.is_some());
    assert_eq!(whole(&ours), whole(&theirs));
    for rel in ["lib", "lib/deep"] {
        assert_eq!(module_seen(&ours, rel), module_seen(&theirs, rel), "{rel}");
    }
    assert!(ours.join(".git/modules/lib/modules/deep/HEAD").is_file());
    fsck_clean(&ours.join("lib"));
    fsck_clean(&ours.join("lib/deep"));
    let state = undo::state(&ours).unwrap();
    assert_eq!(
        state.undo.as_ref().map(|o| o.id.as_str()),
        Some(done.operation.id.as_str())
    );
    assert_eq!(state.undo.and_then(|o| o.stale), None);

    // Undo sets every submodule back (the repositories in .git/modules stay, like deinit).
    let w8 = writer();
    let undone = w8.undo_operation(&ours, &done.operation.id).unwrap();
    assert_eq!(whole(&ours), before);
    assert_eq!(
        std::fs::read(ours.join(".git/config")).unwrap(),
        config_before
    );
    // Its redo brings the same state again, without the network.
    w8.redo_operation(&ours, &undone.operation.id).unwrap();
    assert_eq!(whole(&ours), whole(&theirs));
    for rel in ["lib", "lib/deep"] {
        assert_eq!(module_seen(&ours, rel), module_seen(&theirs, rel), "{rel}");
    }
}

#[test]
fn d2_local_changes_in_a_submodule_block_and_change_nothing() {
    let w = World::new();
    let ours = w.clone("ours");
    let s = service();
    s.update(
        &ours,
        &SubmoduleUpdate {
            paths: vec!["/lib".into()],
            init: true,
            recursive: false,
        },
    )
    .unwrap();
    // `lib` moves on upstream and the parent records it; `ours/lib` has a local change.
    let upstream = w.path("lib");
    write(&upstream, "l.txt", "upstream\n");
    git(&upstream, &["commit", "-qam", "upstream"]);
    let lib = ours.join("lib");
    git(&lib, &["fetch", "-q", "origin"]);
    let ahead = git(&lib, &["rev-parse", "origin/main"]);
    git(
        &ours,
        &[
            "update-index",
            "--cacheinfo",
            &format!("160000,{},lib", ahead.trim()),
        ],
    );
    git(&ours, &["commit", "-qm", "bump lib"]);
    write(&lib, "l.txt", "mine\n");
    let before = whole(&ours);
    let err = s
        .update(
            &ours,
            &SubmoduleUpdate {
                paths: Vec::new(),
                init: false,
                recursive: true,
            },
        )
        .unwrap_err();
    assert!(err.to_string().contains("/lib"), "{err}");
    assert_eq!(whole(&ours), before);
    assert_eq!(tm_support::read(&lib, "l.txt"), "mine\n");
    // Without the change the update checks the recorded commit out.
    write(&lib, "l.txt", "l.txt\n");
    s.update(
        &ours,
        &SubmoduleUpdate {
            paths: Vec::new(),
            init: false,
            recursive: false,
        },
    )
    .unwrap();
    assert_eq!(git(&lib, &["rev-parse", "HEAD"]), ahead);
    assert_eq!(tm_support::read(&lib, "l.txt"), "upstream\n");
}

/// A repository with one commit and nothing else.
fn plain(w: &World, name: &str) -> PathBuf {
    let dir = w.path(name);
    repo(&dir, "a.txt");
    dir
}

fn parent_seen(dir: &Path, rel: &str) -> String {
    format!(
        "index:\n{}status:\n{}gitmodules:\n{}config:\n{}{}module dir: {}\nfiles:\n{}",
        git(dir, &["ls-files", "-s"]),
        git(dir, &["status", "--porcelain"]),
        String::from_utf8_lossy(&run(dir, &["config", "-f", ".gitmodules", "--list"]).stdout),
        config(dir, &format!("submodule.{rel}.url")),
        config(dir, &format!("submodule.{rel}.active")),
        dir.join(".git/modules").join(rel).join("HEAD").is_file(),
        disk(dir),
    )
}

#[test]
fn d3_submodule_add_and_remove_equal_git() {
    let w = World::new();
    let ours = plain(&w, "ours");
    let theirs = plain(&w, "theirs");
    let url = w.path("inner").to_string_lossy().into_owned();
    let before = parent_seen(&ours, "libs/inner");
    sg(&theirs, &["submodule", "add", "-q", &url, "libs/inner"]);
    let s = service();
    let added = s
        .add(
            &ours,
            &SubmoduleAdd {
                url: url.clone(),
                path: "/libs/inner".into(),
                branch: None,
            },
        )
        .unwrap();
    assert_eq!(added.operation.action, submodules::ACTION_ADD);
    assert_eq!(
        parent_seen(&ours, "libs/inner"),
        parent_seen(&theirs, "libs/inner")
    );
    assert_eq!(
        module_seen(&ours, "libs/inner"),
        module_seen(&theirs, "libs/inner")
    );
    assert_eq!(
        std::fs::read_to_string(ours.join(".gitmodules")).unwrap(),
        std::fs::read_to_string(theirs.join(".gitmodules")).unwrap()
    );

    // Undo, redo.
    let w8 = writer();
    let undone = w8.undo_operation(&ours, &added.operation.id).unwrap();
    assert_eq!(
        parent_seen(&ours, "libs/inner").replace("module dir: true", "module dir: false"),
        before
    );
    w8.redo_operation(&ours, &undone.operation.id).unwrap();
    assert_eq!(
        parent_seen(&ours, "libs/inner"),
        parent_seen(&theirs, "libs/inner")
    );

    // Both commit it, then remove it with a local change in it: deinit plus git rm.
    for dir in [&ours, &theirs] {
        git(dir, &["commit", "-qm", "add inner"]);
    }
    write(&ours.join("libs/inner"), "i.txt", "mine\n");
    write(&ours.join("libs/inner"), "untracked.txt", "new\n");
    let kept = disk(&ours.join("libs/inner"));
    sg(&theirs, &["submodule", "deinit", "-q", "-f", "libs/inner"]);
    git(&theirs, &["rm", "-q", "libs/inner"]);
    let removed = s.remove(&ours, "/libs/inner").unwrap();
    assert_eq!(removed.operation.action, submodules::ACTION_REMOVE);
    assert_eq!(
        parent_seen(&ours, "libs/inner"),
        parent_seen(&theirs, "libs/inner")
    );
    assert!(!ours.join("libs/inner").exists());
    // The copy: undo brings the submodule back with its local changes.
    w8.undo_operation(&ours, &removed.operation.id).unwrap();
    assert_eq!(disk(&ours.join("libs/inner")), kept);
    assert_eq!(git(&ours, &["status", "--porcelain"]), " M libs/inner\n");
    fsck_clean(&ours);
}

#[test]
fn d4_submodule_opens_as_tab_and_the_parent_commits_the_pointer() {
    // W3-9: a submodule at a tagged commit, checked out detached (`kit/` at `v0.3.0`).
    let w = World::new();
    let lib = w.path("lib");
    git(&lib, &["tag", "-a", "v1", "-m", "v1"]);
    write(&lib, "later.txt", "later\n");
    git(&lib, &["add", "-A"]);
    git(&lib, &["commit", "-qm", "after the tag"]);
    let app = plain(&w, "kitlike");
    sg(
        &app,
        &["submodule", "add", "-q", &lib.to_string_lossy(), "kit"],
    );
    let kit = app.join("kit");
    git(&kit, &["checkout", "-q", "--detach", "v1"]);
    git(&app, &["add", "kit"]);
    git(&app, &["commit", "-qm", "kit at v1"]);
    let tagged = git(&lib, &["rev-parse", "v1^{commit}"]);
    let list = submodules::list(&app).unwrap();
    assert_eq!(list[0].state, SubmoduleState::Current);
    assert_eq!(list[0].checked_out.as_deref(), Some(tagged.trim()));

    // As a tab of its own: the same reads and writes as any repository.
    let tab = rpt_app::find_worktree(&kit, None).unwrap();
    assert_eq!(PathBuf::from(&tab.id), kit);
    let status = rpt_app::git::read::status(&kit).unwrap();
    assert!(status.repo && status.files.is_empty() && status.branch.is_none());
    let summary = rpt_app::workspace::summary(&tab.id, &kit).unwrap();
    assert_eq!(summary.changes, 0);
    let trees = rpt_app::workspace::worktrees(&kit).unwrap();
    assert_eq!(trees.len(), 1);
    assert_eq!(PathBuf::from(&trees[0].path), kit);
    assert_eq!(trees[0].head, tagged.trim());
    let query = rpt_app::git::types::graph::GitGraphQuery {
        limit: 50,
        ..Default::default()
    };
    let page = rpt_app::git::read::graph(&kit, &query).unwrap();
    assert!(!page.commits.is_empty() && page.detached);
    git(&kit, &["config", "user.name", "Ada"]);
    git(&kit, &["config", "user.email", "ada@example.org"]);
    let wr = writer();
    wr.create_branch(&kit, "feature", true).unwrap();
    write(&kit, "new.txt", "new\n");
    let commit = wr
        .commit(&kit, "Add new.txt", &["/new.txt".into()])
        .unwrap();
    assert_eq!(git(&kit, &["rev-parse", "HEAD"]).trim(), commit.oid);

    // Back in the parent: "new commits", then the pointer is committed.
    let list = submodules::list(&app).unwrap();
    assert_eq!(list[0].state, SubmoduleState::OtherCommit);
    assert_eq!(git(&app, &["status", "--porcelain"]), " M kit\n");
    let head_before = git(&app, &["rev-parse", "HEAD"]);
    let done = submodules::commit_pointer(&wr, &app, &["/kit".into()], "Bump kit").unwrap();
    assert_eq!(git(&app, &["rev-parse", "HEAD:kit"]).trim(), commit.oid);
    assert_eq!(git(&app, &["status", "--porcelain"]), "");
    assert_eq!(git(&app, &["log", "-1", "--format=%s"]).trim(), "Bump kit");
    assert_eq!(
        submodules::list(&app).unwrap()[0].state,
        SubmoduleState::Current
    );
    // One operation; its undo moves the branch back and shows the new commits again.
    assert_eq!(done.operation.action, submodules::ACTION_COMMIT);
    assert_eq!(done.operation.kit_undo.len(), 2);
    wr.undo_operation(&app, &done.operation.id).unwrap();
    assert_eq!(git(&app, &["rev-parse", "HEAD"]), head_before);
    assert_eq!(git(&app, &["status", "--porcelain"]), " M kit\n");
    assert_eq!(git(&app, &["rev-parse", ":kit"]).trim(), tagged.trim());
    fsck_clean(&app);
}
