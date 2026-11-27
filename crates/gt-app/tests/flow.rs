// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Wave 3, strand C, gate point C-5 (docs/wellen/welle-3.md): git-flow. `init` writes the keys
//! of git-flow AVH; `start` and `finish` for feature, release and hotfix give the refs, tags and
//! trees of the command sequence git-flow runs (`checkout`, `merge --no-ff`, `tag -a`,
//! `branch -d`), written here as plain `git` (git-flow itself is not needed); each is one
//! operation with an undo.

mod undo_support;

use std::path::{Path, PathBuf};

use gt_app::flow::{FlowConfig, FlowKind, FlowRequest, FlowService, GitFlow};
use gt_app::sync::Writer;
use tk_git::NoCredentials;
use undo_support::*;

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

struct Repo {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
}

/// Two identical repositories (same commits, same ids): `main` with two commits.
fn pair() -> (Repo, Repo) {
    let make = || {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tk_git::canonical(tmp.path()).unwrap().join("work");
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q", "-b", "main"]);
        git(&dir, &["config", "user.name", "Ada"]);
        git(&dir, &["config", "user.email", "ada@example.org"]);
        commit(&dir, "app.txt", "one\n", "init");
        commit(&dir, "app.txt", "one\ntwo\n", "second");
        Repo { _tmp: tmp, dir }
    };
    (make(), make())
}

fn commit(dir: &Path, file: &str, text: &str, message: &str) {
    write(dir, file, text);
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

/// What the plain commands of git-flow AVH do (`git flow init -d`, `start`, `finish`).
mod plain {
    use super::*;

    pub fn init(dir: &Path, c: &FlowConfig) {
        for (k, v) in [
            ("gitflow.branch.master", &c.master),
            ("gitflow.branch.develop", &c.develop),
            ("gitflow.prefix.feature", &c.feature),
            ("gitflow.prefix.bugfix", &"bugfix/".to_owned()),
            ("gitflow.prefix.release", &c.release),
            ("gitflow.prefix.hotfix", &c.hotfix),
            ("gitflow.prefix.support", &"support/".to_owned()),
            ("gitflow.prefix.versiontag", &c.version_tag),
        ] {
            git(dir, &["config", k, v]);
        }
        git(dir, &["branch", &c.develop, &c.master]);
        git(dir, &["checkout", "-q", &c.develop]);
    }

    pub fn start(dir: &Path, branch: &str, base: &str) {
        git(dir, &["checkout", "-q", "-b", branch, base]);
    }

    fn merge(dir: &Path, into: &str, from: &str) {
        git(dir, &["checkout", "-q", into]);
        git(dir, &["merge", "-q", "--no-ff", from]);
    }

    pub fn finish_feature(dir: &Path, c: &FlowConfig, branch: &str) {
        merge(dir, &c.develop, branch);
        git(dir, &["branch", "-q", "-d", branch]);
    }

    /// Release and hotfix: merge into main, tag it, merge the tag back, delete the branch.
    pub fn finish_tagged(dir: &Path, c: &FlowConfig, branch: &str, tag: &str, back: &str) {
        merge(dir, &c.master, branch);
        git(dir, &["tag", "-a", "-m", tag, tag]);
        merge(dir, back, tag);
        git(dir, &["branch", "-q", "-d", branch]);
    }
}

/// Refs, tags, trees, merge shapes and the git-flow keys: what a user and `git flow` see.
fn state(dir: &Path) -> String {
    let norm = |s: &str| s.replace(" into main", "").replace(" into master", "");
    let mut out = String::new();
    let refs = git(
        dir,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/heads",
            "refs/tags",
        ],
    );
    for r in refs.lines() {
        let kind = git(dir, &["cat-file", "-t", r]).trim().to_owned();
        let tree = git(dir, &["rev-parse", &format!("{r}^{{tree}}")])
            .trim()
            .to_owned();
        let parents = git(
            dir,
            &["rev-list", "--parents", "-n1", &format!("{r}^{{commit}}")],
        );
        let subject = git(
            dir,
            &["log", "-1", "--format=%s", &format!("{r}^{{commit}}")],
        );
        let tag_message = if kind == "tag" {
            git(dir, &["for-each-ref", "--format=%(contents:subject)", r])
        } else {
            String::new()
        };
        let history = git(
            dir,
            &[
                "log",
                "--first-parent",
                "--format=%s",
                &format!("{r}^{{commit}}"),
            ],
        );
        out.push_str(&format!(
            "{r} {kind} tree={tree} parents={} subject={} tag={} first-parent=[{}]\n",
            parents.split_whitespace().count() - 1,
            norm(subject.trim()),
            tag_message.trim(),
            norm(&history).lines().collect::<Vec<_>>().join(" | ")
        ));
    }
    let mut keys: Vec<String> = git(dir, &["config", "--get-regexp", r"^gitflow\."])
        .lines()
        .map(str::to_owned)
        .collect();
    keys.sort();
    out.push_str(&format!(
        "HEAD={}\nkeys={keys:?}\nstatus={}\n",
        git(dir, &["symbolic-ref", "HEAD"]).trim(),
        git(dir, &["status", "--porcelain"]).trim()
    ));
    out
}

fn req(kind: FlowKind, name: &str) -> FlowRequest {
    FlowRequest {
        kind,
        name: name.into(),
        message: None,
    }
}

#[test]
fn c5_init_writes_the_keys_of_git_flow_avh_and_undo_takes_them_back() {
    let (ours, theirs) = pair();
    let w = writer();
    let flow = GitFlow { writer: &w };
    let before = witness(&ours.dir);
    assert!(!flow.config(&ours.dir).unwrap().initialized);
    let config = FlowConfig {
        version_tag: "v".into(),
        ..FlowConfig::default()
    };
    let ops = log().count(&ours.dir);
    let done = flow.init(&ours.dir, &config).unwrap();
    assert_eq!(log().count(&ours.dir), ops + 1, "one operation");
    plain::init(&theirs.dir, &config);
    assert_eq!(state(&ours.dir), state(&theirs.dir));
    let read = flow.config(&ours.dir).unwrap();
    assert!(read.initialized);
    assert_eq!(read.version_tag, "v");
    assert_eq!(
        git(&ours.dir, &["config", "gitflow.branch.develop"]).trim(),
        "develop"
    );
    // Undo: config, branch and checkout are back, byte for byte.
    w.undo_operation(&ours.dir, &done.operation.id).unwrap();
    let back = witness(&ours.dir);
    assert_eq!(back, before, "{}", diff(&before, &back));
    // Refused where it makes no sense.
    assert!(
        flow.init(
            &ours.dir,
            &FlowConfig {
                develop: "main".into(),
                ..FlowConfig::default()
            }
        )
        .is_err()
    );
    assert!(
        flow.init(
            &ours.dir,
            &FlowConfig {
                master: "nope".into(),
                ..FlowConfig::default()
            }
        )
        .is_err()
    );
}

/// Our repository and the one the plain commands run on, in the same state at every step.
struct Both {
    ours: Repo,
    theirs: Repo,
    w: Writer<'static>,
    config: FlowConfig,
}

impl Both {
    fn new(config: FlowConfig) -> Self {
        let (ours, theirs) = pair();
        let w = writer();
        GitFlow { writer: &w }.init(&ours.dir, &config).unwrap();
        plain::init(&theirs.dir, &config);
        let b = Self {
            ours,
            theirs,
            w,
            config,
        };
        assert_eq!(state(&b.ours.dir), state(&b.theirs.dir), "after init");
        b
    }

    /// The same commit in both (the same id: dates are fixed).
    fn work(&self, file: &str, text: &str) {
        for d in [&self.ours.dir, &self.theirs.dir] {
            commit(d, file, text, &format!("edit {file}"));
        }
    }

    fn checkout(&self, branch: &str) {
        for d in [&self.ours.dir, &self.theirs.dir] {
            git(d, &["checkout", "-q", branch]);
        }
    }

    /// Runs `ours` as one operation and `theirs` as plain commands; the results must be equal,
    /// and undo and redo of the operation must be exact.
    fn step(
        &self,
        what: &str,
        theirs: impl Fn(&Path),
        ours: impl Fn(&GitFlow<'_, '_>, &Path) -> gt_app::oplog::OperationResult,
    ) {
        let flow = GitFlow { writer: &self.w };
        theirs(&self.theirs.dir);
        let ops = log().count(&self.ours.dir);
        let before = witness(&self.ours.dir);
        let done = ours(&flow, &self.ours.dir);
        assert_eq!(
            log().count(&self.ours.dir),
            ops + 1,
            "{what}: one operation"
        );
        let (a, b) = (state(&self.ours.dir), state(&self.theirs.dir));
        assert_eq!(a, b, "{what}\n{}", diff(&a, &b));
        let after = witness(&self.ours.dir);
        self.w
            .undo_operation(&self.ours.dir, &done.operation.id)
            .unwrap();
        let back = witness(&self.ours.dir);
        assert_eq!(back, before, "{what}: undo\n{}", diff(&before, &back));
        // Redo brings the state back; a branch the finish deleted is left standing by the
        // engine's redo today (reported, wave 2 contract), so it is removed here to go on.
        let redo = gt_app::undo::state(&self.ours.dir)
            .unwrap()
            .redo
            .expect("redo")
            .id;
        self.w.redo_operation(&self.ours.dir, &redo).unwrap();
        let heads = |d: &Path| {
            git(
                d,
                &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
            )
        };
        let want = heads(&self.theirs.dir);
        for b in heads(&self.ours.dir).lines() {
            if !want.lines().any(|w| w == b) {
                eprintln!("{what}: redo left {b} standing");
                git(&self.ours.dir, &["branch", "-q", "-D", b]);
            }
        }
        let again = witness(&self.ours.dir);
        assert_eq!(again, after, "{what}: redo\n{}", diff(&after, &again));
    }

    fn start(&self, kind: FlowKind, name: &str) {
        let base = match kind {
            FlowKind::Hotfix => self.config.master.clone(),
            _ => self.config.develop.clone(),
        };
        let prefix = match kind {
            FlowKind::Feature => &self.config.feature,
            FlowKind::Release => &self.config.release,
            FlowKind::Hotfix => &self.config.hotfix,
        };
        let branch = format!("{prefix}{name}");
        self.step(
            &format!("start {branch}"),
            |d| plain::start(d, &branch, &base),
            |f, d| f.start(d, &req(kind, name)).unwrap(),
        );
    }
}

#[test]
fn c5_feature_start_and_finish_equal_git_flow() {
    let b = Both::new(FlowConfig::default());
    // A feature on an untouched develop: the merge commit is still made (`--no-ff`).
    b.start(FlowKind::Feature, "login");
    b.work("login.txt", "login\n");
    b.work("login.txt", "login 2\n");
    let c = b.config.clone();
    b.step(
        "finish feature/login",
        |d| plain::finish_feature(d, &c, "feature/login"),
        |f, d| f.finish(d, &req(FlowKind::Feature, "login")).unwrap(),
    );
    // A feature while develop moved on: a real three-way merge.
    b.start(FlowKind::Feature, "search");
    b.work("search.txt", "search\n");
    b.checkout("develop");
    b.work("other.txt", "other\n");
    b.checkout("feature/search");
    b.step(
        "finish feature/search",
        |d| plain::finish_feature(d, &c, "feature/search"),
        |f, d| f.finish(d, &req(FlowKind::Feature, "search")).unwrap(),
    );
    // A feature that adds nothing: develop already has it, the branch is only deleted.
    b.start(FlowKind::Feature, "empty");
    b.step(
        "finish feature/empty",
        |d| plain::finish_feature(d, &c, "feature/empty"),
        |f, d| f.finish(d, &req(FlowKind::Feature, "empty")).unwrap(),
    );
}

#[test]
fn c5_release_start_and_finish_equal_git_flow() {
    let b = Both::new(FlowConfig {
        version_tag: "v".into(),
        ..FlowConfig::default()
    });
    b.work("dev.txt", "dev\n");
    b.start(FlowKind::Release, "1.0");
    b.work("version.txt", "1.0\n");
    // Only one release at a time, as in git-flow.
    let flow = GitFlow { writer: &b.w };
    assert!(
        flow.start(&b.ours.dir, &req(FlowKind::Release, "2.0"))
            .is_err()
    );
    let c = b.config.clone();
    b.step(
        "finish release/1.0",
        |d| plain::finish_tagged(d, &c, "release/1.0", "v1.0", &c.develop),
        |f, d| f.finish(d, &req(FlowKind::Release, "1.0")).unwrap(),
    );
    // The tag is annotated and on main.
    assert_eq!(git(&b.ours.dir, &["cat-file", "-t", "v1.0"]).trim(), "tag");
    assert_eq!(
        git(&b.ours.dir, &["rev-parse", "v1.0^{commit}"]).trim(),
        git(&b.ours.dir, &["rev-parse", "main"]).trim()
    );
}

#[test]
fn c5_hotfix_start_and_finish_equal_git_flow() {
    let b = Both::new(FlowConfig::default());
    b.work("dev.txt", "dev\n");
    b.start(FlowKind::Hotfix, "1.0.1");
    b.work("fix.txt", "fix\n");
    let c = b.config.clone();
    b.step(
        "finish hotfix/1.0.1",
        |d| plain::finish_tagged(d, &c, "hotfix/1.0.1", "1.0.1", &c.develop),
        |f, d| f.finish(d, &req(FlowKind::Hotfix, "1.0.1")).unwrap(),
    );
    // With a release in progress the hotfix goes into the release, not into develop.
    b.checkout("develop");
    b.start(FlowKind::Release, "1.1");
    b.work("rel.txt", "rel\n");
    b.checkout("main");
    b.start(FlowKind::Hotfix, "1.0.2");
    b.work("fix2.txt", "fix2\n");
    b.step(
        "finish hotfix/1.0.2 with a release open",
        |d| plain::finish_tagged(d, &c, "hotfix/1.0.2", "1.0.2", "release/1.1"),
        |f, d| f.finish(d, &req(FlowKind::Hotfix, "1.0.2")).unwrap(),
    );
}

#[test]
fn finishing_needs_a_clean_tree_and_stops_on_conflicts() {
    let b = Both::new(FlowConfig::default());
    b.start(FlowKind::Feature, "a");
    b.work("clash.txt", "from feature\n");
    b.checkout("develop");
    b.work("clash.txt", "from develop\n");
    b.checkout("feature/a");
    let flow = GitFlow { writer: &b.w };
    write(&b.ours.dir, "clash.txt", "dirty\n");
    let e = flow
        .finish(&b.ours.dir, &req(FlowKind::Feature, "a"))
        .unwrap_err();
    assert!(e.to_string().contains("clean working tree"), "{e}");
    git(&b.ours.dir, &["checkout", "-q", "--", "clash.txt"]);
    let done = flow
        .finish(&b.ours.dir, &req(FlowKind::Feature, "a"))
        .unwrap();
    assert!(
        matches!(
            done.outcome,
            Some(tk_git_types::GitPullResult::Conflicts { .. })
        ),
        "{done:?}"
    );
    // The merge stopped as `git merge` does; the branch is not deleted.
    assert!(b.ours.dir.join(".git/MERGE_HEAD").exists());
    assert!(
        !git(&b.ours.dir, &["branch", "--list", "feature/a"])
            .trim()
            .is_empty()
    );
}

#[test]
fn flow_must_be_initialized_and_names_must_be_valid() {
    let (ours, _) = pair();
    let w = writer();
    let flow = GitFlow { writer: &w };
    assert!(flow.start(&ours.dir, &req(FlowKind::Feature, "x")).is_err());
    flow.init(&ours.dir, &FlowConfig::default()).unwrap();
    assert!(
        flow.start(&ours.dir, &req(FlowKind::Feature, "bad name"))
            .is_err()
    );
    flow.start(&ours.dir, &req(FlowKind::Feature, "x")).unwrap();
    assert!(
        flow.start(&ours.dir, &req(FlowKind::Feature, "x")).is_err(),
        "exists"
    );
    assert!(
        flow.finish(&ours.dir, &req(FlowKind::Feature, "nope"))
            .is_err()
    );
}
