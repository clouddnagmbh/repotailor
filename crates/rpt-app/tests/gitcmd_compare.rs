// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand A, gate point A-3: a pasted command run by RepoTailor gives the same refs,
//! index and working files as the same line run by real `git`. One fixture (branches, tags, a
//! remote with a branch only there and commits not fetched yet, a stash, a branch that
//! conflicts) is copied twice per case; real `git` runs the line in one copy, RepoTailor
//! (`gitcmd::parse` + `gitcmd::run`) in the other. Commits both make get different ids (other
//! times), so new objects are compared by what they hold: tree, message, author, parents. A form
//! with `exact: false` must say how it differs; where that difference is a known part of the
//! state (a merge commit's message, the index), the rest must still be equal.

mod undo_support;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::process::Command;

use rpt_app::gitcmd::{self, CommandStep};
use rpt_app::sync::Writer;
use tk_git::NoCredentials;
use undo_support::{log, write};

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

/// Real `git` with fixed identity and times, no editor; whether it succeeded and its output.
fn run_git(dir: &Path, args: &[&str]) -> (bool, String) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .env("GIT_AUTHOR_DATE", "1700000000 +0000")
        .env("GIT_COMMITTER_DATE", "1700000000 +0000")
        .env("GIT_EDITOR", "true")
        .env("GIT_MERGE_AUTOEDIT", "no")
        .output()
        .expect("git is installed");
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn git(dir: &Path, args: &[&str]) -> String {
    let (ok, out) = run_git(dir, args);
    assert!(ok, "git {args:?} in {}: {out}", dir.display());
    out
}

/// The fixture: `root/remote.git` (bare) and `root/work`.
///
/// History: `c1` init (tag `v1`), `c2` second (annotated tag `v1a`), `c3` on main (pushed);
/// `merged` at `c1`; `feature` = `c2` + `f1`; `conflict` = `c2` + a different line in a.txt;
/// `ff` = `c3` + `g1`; the remote has `topic` (`c2` + `t1`) and `main` one commit ahead (`c4`),
/// both not fetched (well, `topic` is: only the remote `main` is ahead); `stash@{0}` on main.
fn fixture(root: &Path) {
    let dir = root.join("work");
    std::fs::create_dir_all(&dir).unwrap();
    git(root, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["config", "user.name", "Ada"]);
    git(&dir, &["config", "user.email", "ada@example.org"]);
    write(&dir, "a.txt", "one\n");
    write(&dir, "b.txt", "bee\n");
    write(&dir, "src/lib.rs", "fn main() {}\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    git(&dir, &["tag", "v1"]);
    git(&dir, &["branch", "merged"]);
    write(&dir, "a.txt", "one\ntwo\n");
    git(&dir, &["commit", "-q", "-am", "second"]);
    git(&dir, &["tag", "-a", "v1a", "-m", "Release 1a"]);
    git(&dir, &["branch", "feature"]);
    git(&dir, &["branch", "conflict"]);
    git(&dir, &["branch", "topic-src"]);
    write(&dir, "a.txt", "one\ntwo\nthree\n");
    git(&dir, &["commit", "-q", "-am", "third"]);
    git(&dir, &["switch", "-q", "-c", "ff"]);
    write(&dir, "g.txt", "gee\n");
    git(&dir, &["add", "g.txt"]);
    git(&dir, &["commit", "-q", "-m", "g1"]);
    git(&dir, &["switch", "-q", "feature"]);
    write(&dir, "f.txt", "feature\n");
    git(&dir, &["add", "f.txt"]);
    git(&dir, &["commit", "-q", "-m", "f1"]);
    git(&dir, &["switch", "-q", "conflict"]);
    write(&dir, "a.txt", "one\ntwo\nTHREE\n");
    git(&dir, &["commit", "-q", "-am", "conflicting third"]);
    git(&dir, &["switch", "-q", "topic-src"]);
    write(&dir, "t.txt", "topic\n");
    git(&dir, &["add", "t.txt"]);
    git(&dir, &["commit", "-q", "-m", "t1"]);
    git(&dir, &["switch", "-q", "main"]);
    let remote = root.join("remote.git");
    git(
        &dir,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    git(&dir, &["push", "-q", "-u", "origin", "main"]);
    git(&dir, &["push", "-q", "origin", "topic-src:topic"]);
    git(&dir, &["branch", "-q", "-D", "topic-src"]);
    git(&dir, &["fetch", "-q", "origin"]);
    // Someone else pushed c4 to main since.
    let other = root.join("other");
    git(root, &["clone", "-q", &remote.to_string_lossy(), "other"]);
    write(&other, "c.txt", "from someone else\n");
    git(&other, &["add", "c.txt"]);
    git(&other, &["commit", "-q", "-m", "c4"]);
    git(&other, &["push", "-q", "origin", "main"]);
    std::fs::remove_dir_all(&other).unwrap();
    // A parked change.
    write(&dir, "b.txt", "bee, parked\n");
    git(&dir, &["stash", "-q"]);
}

/// Copies `from` to `to` and points the copy's `origin` at its own remote.
fn copy(from: &Path, to: &Path) {
    let ok = Command::new("cp")
        .args(["-R"])
        .arg(from)
        .arg(to)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let remote = to.join("remote.git");
    git(
        &to.join("work"),
        &["remote", "set-url", "origin", &remote.to_string_lossy()],
    );
}

/// What is compared in one copy; new objects described by content.
struct Describer<'a> {
    dir: &'a Path,
    known: &'a BTreeSet<String>,
    memo: HashMap<String, String>,
    /// Leave out the message of merge commits (the documented difference of merge and pull).
    merge_messages: bool,
}

impl Describer<'_> {
    fn canon(&mut self, id: &str) -> String {
        let id = id.trim();
        if id.is_empty() || self.known.contains(id) {
            return id.to_owned();
        }
        if let Some(d) = self.memo.get(id) {
            return d.clone();
        }
        let kind = git(self.dir, &["cat-file", "-t", id]).trim().to_owned();
        let body = git(self.dir, &["cat-file", &kind, id]);
        let (head, message) = body.split_once("\n\n").unwrap_or((body.as_str(), ""));
        let mut fields = Vec::new();
        let mut parents = Vec::new();
        for l in head.lines() {
            let (k, v) = l.split_once(' ').unwrap_or((l, ""));
            match k {
                "tree" => fields.push(format!("tree={v}")),
                "parent" => parents.push(v.to_owned()),
                "object" => fields.push(format!("object=<{}>", self.canon(v))),
                "type" | "tag" => fields.push(format!("{k}={v}")),
                "author" | "committer" | "tagger" => {
                    let who = v.split('>').next().unwrap_or_default();
                    fields.push(format!("{k}={who}>"));
                }
                _ => {}
            }
        }
        let merge = parents.len() > 1;
        for p in parents {
            let c = self.canon(&p);
            fields.push(format!("parent=<{c}>"));
        }
        if !(merge && self.merge_messages) {
            // The kit writes messages without Git's final newline; `git log` shows them alike.
            let message = message.trim_end_matches('\n');
            fields.push(format!("message={message:?}"));
        }
        let d = format!("{kind}({})", fields.join(" "));
        self.memo.insert(id.to_owned(), d.clone());
        d
    }
}

#[derive(Clone, Copy, Default)]
struct Loose {
    merge_messages: bool,
    /// Conflict markers name the branch instead of `HEAD`.
    markers: bool,
    /// Stash commits compared by the files they hold (working tree and base) only.
    stash: bool,
    index: bool,
    head: bool,
    untracked: bool,
}

fn state(root: &Path, known: &BTreeSet<String>, loose: Loose) -> String {
    let dir = root.join("work");
    let remote = root.join("remote.git");
    let mut d = Describer {
        dir: &dir,
        known,
        memo: HashMap::new(),
        merge_messages: loose.merge_messages,
    };
    let mut out = String::new();
    let refs = git(&dir, &["for-each-ref", "--format=%(objectname) %(refname)"]);
    for l in refs.lines() {
        let (id, name) = l.split_once(' ').unwrap();
        if name.starts_with("refs/repotailor/")
            || name.starts_with("refs/requesttailor/")
            || (loose.stash && name == "refs/stash")
        {
            continue;
        }
        out.push_str(&format!("ref {name} = {}\n", d.canon(id)));
    }
    if !loose.head {
        let (_, sym) = run_git(&dir, &["symbolic-ref", "-q", "HEAD"]);
        let head = git(&dir, &["rev-parse", "HEAD"]);
        out.push_str(&format!("HEAD {} = {}\n", sym.trim(), d.canon(&head)));
    }
    let (has_stash, _) = run_git(&dir, &["rev-parse", "-q", "--verify", "refs/stash"]);
    if has_stash {
        for id in git(&dir, &["log", "-g", "--format=%H", "refs/stash"]).lines() {
            if loose.stash && !known.contains(id) {
                let tree = git(&dir, &["rev-parse", &format!("{id}^{{tree}}")]);
                let base = git(&dir, &["rev-parse", &format!("{id}^1")]);
                out.push_str(&format!(
                    "stash = files {} on <{}>\n",
                    tree.trim(),
                    d.canon(&base)
                ));
            } else {
                out.push_str(&format!("stash = {}\n", d.canon(id)));
            }
        }
    }
    if !loose.index {
        out.push_str(&format!("index:\n{}", git(&dir, &["ls-files", "-s"])));
    }
    let mut config: Vec<String> = git(&dir, &["config", "--local", "--list"])
        .lines()
        .map(str::to_owned)
        .collect();
    config.sort();
    out.push_str(&format!("config: {config:?}\n"));
    for f in ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD"] {
        if let Ok(t) = std::fs::read_to_string(dir.join(".git").join(f)) {
            out.push_str(&format!("{f} = {}\n", d.canon(&t)));
        }
    }
    out.push_str(&format!(
        "rebase in progress: {}\n",
        dir.join(".git/rebase-merge").exists() || dir.join(".git/rebase-apply").exists()
    ));
    let mut files = BTreeMap::new();
    let mut stack = vec![dir.clone()];
    while let Some(p) = stack.pop() {
        for e in std::fs::read_dir(&p).unwrap() {
            let e = e.unwrap();
            if e.file_name() == ".git" {
                continue;
            }
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path
                    .strip_prefix(&dir)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                files.insert(
                    rel,
                    String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned(),
                );
            }
        }
    }
    if loose.markers {
        for text in files.values_mut() {
            *text = text
                .lines()
                .map(|l| {
                    if l.starts_with("<<<<<<< ") {
                        "<<<<<<<"
                    } else {
                        l
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
    }
    if loose.untracked {
        let tracked: BTreeSet<String> = git(&dir, &["ls-files"])
            .lines()
            .map(str::to_owned)
            .collect();
        files.retain(|k, _| tracked.contains(k));
    }
    out.push_str(&format!("files: {files:?}\n"));
    let mut rd = Describer {
        dir: &remote,
        known,
        memo: HashMap::new(),
        merge_messages: loose.merge_messages,
    };
    for l in git(
        &remote,
        &["for-each-ref", "--format=%(objectname) %(refname)"],
    )
    .lines()
    {
        let (id, name) = l.split_once(' ').unwrap();
        if name.starts_with("refs/repotailor/") {
            continue;
        }
        out.push_str(&format!("remote {name} = {}\n", rd.canon(id)));
    }
    // Each copy's `origin` points at its own remote.
    out.replace(&*root.to_string_lossy(), "<copy>")
}

fn objects(dir: &Path) -> BTreeSet<String> {
    git(
        dir,
        &[
            "cat-file",
            "--batch-all-objects",
            "--batch-check=%(objectname)",
        ],
    )
    .lines()
    .map(str::to_owned)
    .collect()
}

fn lines_diff(a: &str, b: &str) -> String {
    let la: BTreeSet<&str> = a.lines().collect();
    let lb: BTreeSet<&str> = b.lines().collect();
    let mut out = String::new();
    for l in la.difference(&lb) {
        out.push_str(&format!("git:       {l}\n"));
    }
    for l in lb.difference(&la) {
        out.push_str(&format!("repotailor: {l}\n"));
    }
    out
}

/// Before the line: `write <path> <text>` or a git command (words split on spaces).
type Setup = &'static [&'static str];

struct Case {
    setup: Setup,
    line: &'static str,
    /// What real `git` runs instead of `line` (the same result in this Git version).
    git: Option<&'static str>,
    /// What the documented difference of an `exact: false` form may change.
    loose: Option<Loose>,
}

const DIRTY: Setup = &["write a.txt changed", "write new.txt new"];
const STAGED: Setup = &[
    "write a.txt staged",
    "git add a.txt",
    "write a.txt staged, then changed",
];

fn cases() -> Vec<Case> {
    let c = |setup: Setup, line| Case {
        setup,
        line,
        git: None,
        loose: None,
    };
    let l = |setup: Setup, line, loose: Loose| Case {
        setup,
        line,
        git: None,
        loose: Some(loose),
    };
    let merge = Loose {
        merge_messages: true,
        markers: true,
        ..Loose::default()
    };
    let stash = Loose {
        stash: true,
        ..Loose::default()
    };
    let index = Loose {
        index: true,
        ..Loose::default()
    };
    vec![
        c(&[], "git switch feature"),
        c(DIRTY, "git switch -c new"),
        c(&[], "git switch -c new v1"),
        c(&[], "git switch --detach v1a"),
        c(&[], "git switch topic"),
        c(&["git switch feature"], "git switch -"),
        c(&[], "git checkout feature"),
        c(&[], "git checkout -b other feature"),
        c(&[], "git checkout v1"),
        c(&[], "git checkout origin/topic"),
        c(&["write a.txt changed"], "git checkout -- a.txt"),
        l(DIRTY, "git checkout HEAD~2 -- a.txt", index),
        c(&[], "git branch b2"),
        c(&[], "git branch b2 v1"),
        c(&[], "git branch -d merged"),
        c(&[], "git branch -D feature"),
        c(&[], "git branch -m feature renamed"),
        c(&[], "git branch -f merged v1a"),
        c(&[], "git merge ff"),
        l(&[], "git merge feature", merge),
        l(&[], "git merge conflict", merge),
        c(&["git merge conflict"], "git merge --abort"),
        l(&[], "git pull", merge),
        l(
            &["git commit -q --allow-empty -m local"],
            "git pull --no-rebase",
            merge,
        ),
        c(
            &["git commit -q --allow-empty -m local"],
            "git pull --rebase",
        ),
        c(
            &[
                "git pull -q",
                "write l.txt local",
                "git add l.txt",
                "git commit -q -m local",
            ],
            "git push",
        ),
        c(&[], "git push -u origin feature"),
        c(&[], "git push origin tag v1a"),
        c(&[], "git fetch"),
        c(&[], "git fetch origin"),
        c(&[], "git remote add up https://example.org/up.git"),
        c(&[], "git remote remove origin"),
        c(&[], "git remote rename origin up"),
        c(
            &[],
            "git remote set-url origin https://example.org/elsewhere.git",
        ),
        l(DIRTY, "git stash -u", stash),
        l(&["write a.txt changed"], "git stash", stash),
        l(
            &["write a.txt changed"],
            "git stash push -m 'just a' -- a.txt",
            stash,
        ),
        c(&[], "git stash pop"),
        c(&[], "git stash apply stash@{0}"),
        c(&[], "git stash drop"),
        c(&[], "git revert HEAD"),
        c(&[], "git cherry-pick feature"),
        c(DIRTY, "git reset --hard HEAD~1"),
        c(DIRTY, "git reset HEAD~1"),
        l(STAGED, "git reset --soft HEAD~1", index),
        c(STAGED, "git reset a.txt"),
        c(STAGED, "git reset"),
        c(&["write a.txt changed"], "git restore a.txt"),
        c(STAGED, "git restore --staged a.txt"),
        c(&[], "git restore --source=HEAD~2 a.txt"),
        l(&[], "git restore -s HEAD~2 -S -W a.txt", index),
        c(&[], "git tag t1"),
        c(&[], "git tag t1 feature"),
        c(&[], "git tag -a t2 -m Two"),
        c(&[], "git tag -d v1"),
        c(
            &["write a.txt changed", "git add a.txt"],
            "git commit -m Change",
        ),
        c(DIRTY, "git commit -am 'Change a'"),
        c(DIRTY, "git commit -m 'Only a' -- a.txt"),
        c(&["git switch feature"], "git commit --amend -m Reworded"),
        c(
            &["git switch feature", "write f.txt changed", "git add f.txt"],
            "git commit --amend --no-edit",
        ),
        c(&["git switch feature"], "git rebase main"),
        c(&["git switch feature"], "git rebase --onto v1 v1a"),
        Case {
            setup: &[
                "git switch feature",
                "write f.txt fixed",
                "git commit -q -am fixup!_f1",
            ],
            line: "git rebase --autosquash main",
            // Git before 2.44 applies --autosquash only with -i.
            git: Some("-c sequence.editor=true rebase -i --autosquash main"),
            loose: None,
        },
        c(DIRTY, "git add ."),
        c(DIRTY, "git add -A"),
        c(DIRTY, "git add a.txt"),
        c(DIRTY, "git add -u"),
        c(&["write src/new.rs x"], "git add src"),
        c(&[], "git rm --cached b.txt"),
        c(&[], "git rm -r --cached src"),
        c(
            &[
                "git switch feature",
                "git push -q -u origin feature",
                "git commit -q --amend -m f1_again",
            ],
            "git push --force-with-lease",
        ),
    ]
}

fn setup(dir: &Path, steps: Setup) {
    for s in steps {
        let words: Vec<&str> = s.split(' ').collect();
        if words[0] == "write" {
            write(dir, words[1], format!("{}\n", words[2..].join(" ")));
        } else {
            let args: Vec<String> = words[1..].iter().map(|w| w.replace('_', " ")).collect();
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let _ = run_git(dir, &args);
        }
    }
}

#[test]
fn a3_supported_forms_equal_real_git() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tk_git::canonical(tmp.path()).unwrap();
    let origin = base.join("fixture");
    std::fs::create_dir_all(&origin).unwrap();
    fixture(&origin);
    let mut known = objects(&origin.join("work"));
    known.extend(objects(&origin.join("remote.git")));
    let w = writer();
    let mut failures = Vec::new();
    let mut forms = BTreeSet::new();
    for (n, case) in cases().into_iter().enumerate() {
        let a = base.join(format!("{n}-git"));
        let b = base.join(format!("{n}-repotailor"));
        copy(&origin, &a);
        copy(&origin, &b);
        let (wa, wb) = (a.join("work"), b.join("work"));
        setup(&wa, case.setup);
        setup(&wb, case.setup);
        let mut seen = known.clone();
        seen.extend(objects(&wa));
        seen.extend(objects(&wb));
        // RepoTailor reads the repository as it is before the line runs.
        let parsed = gitcmd::parse(Some(&wb), case.line).unwrap();
        assert_eq!(parsed.commands.len(), 1, "{}", case.line);
        let cmd = &parsed.commands[0];
        let step = cmd
            .step
            .clone()
            .unwrap_or_else(|| panic!("{}: {cmd:?}", case.line));
        assert!(!matches!(
            step,
            CommandStep::View { .. } | CommandStep::Clone { .. }
        ));
        forms.insert(cmd.argv[1].clone());
        let (git_ok, git_out) = match case.git {
            Some(line) => run_git(&wa, &line.split(' ').collect::<Vec<_>>()),
            None => {
                let args: Vec<&str> = cmd.argv[1..].iter().map(String::as_str).collect();
                run_git(&wa, &args)
            }
        };
        let ours = gitcmd::run(&w, &wb, &step);
        let loose = if cmd.exact {
            Loose::default()
        } else {
            assert!(
                cmd.difference.as_deref().is_some_and(|d| !d.is_empty()),
                "{}: exact: false without a difference",
                case.line
            );
            // A case that does not touch the difference must still equal Git.
            case.loose.unwrap_or_default()
        };
        // A merge that stops on a conflict is a failure for `git` (exit 1) and a result for
        // RepoTailor ("needs your decision"); both leave the same state to compare.
        let git_ok = git_ok || git_out.contains("CONFLICT");
        if git_ok != ours.is_ok() {
            failures.push(format!(
                "{}: git {} ({}), RepoTailor {:?}",
                case.line,
                if git_ok { "succeeded" } else { "failed" },
                git_out.trim(),
                ours.as_ref()
                    .map(|r| r.message.clone())
                    .map_err(|e| e.to_string())
            ));
            continue;
        }
        let sa = state(&a, &seen, loose);
        let sb = state(&b, &seen, loose);
        if sa != sb {
            failures.push(format!(
                "{} ({step:?}):\n{}",
                case.line,
                lines_diff(&sa, &sb)
            ));
        }
    }
    let writing: BTreeSet<&str> = gitcmd::SUPPORTED
        .iter()
        .copied()
        .filter(|s| !matches!(*s, "log" | "status" | "diff" | "show" | "blame" | "clone"))
        .collect();
    for s in writing {
        assert!(forms.contains(s), "no comparison for git {s}");
    }
    assert!(
        failures.is_empty(),
        "{} of the forms differ:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}
