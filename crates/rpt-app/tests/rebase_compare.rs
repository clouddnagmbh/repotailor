// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, strand A, gate points A-2 and A-3: RepoTailor's rebase against real `git rebase -i`
//! on 100 generated histories (seeded: 1 to 40 commits on the branch, renames, deletions,
//! binary files, the executable bit, empty commits, commits the target has already, merges in
//! the target) with random todos (pick, reword, squash, fixup, drop, reordered, autosquash).
//! `git` gets the same todo through `GIT_SEQUENCE_EDITOR` and the same messages through
//! `GIT_EDITOR`, at fixed times. Per commit the trees, messages and authors are the same, and so
//! is the tip's tree; where `git` stops at a conflict, RepoTailor stops at the same step with the
//! same conflicted files. Commits replayed unchanged on the same parent keep their ids (A-3).
//! Real `git` is only the witness.

mod undo_support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use rpt_app::rebase::{self, RebaseRequest, RebaseStep, RebaseStepKind, RebaseStop};
use rpt_app::sync::Writer;
use tk_git::NoCredentials;
use undo_support::*;

const SEED: u64 = 0x7265_6261_7365_2d41;
const CASES: usize = 100;
const WORKERS: usize = 4;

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

/// One generated case: the history, the todo, the messages the editor gives.
struct Plan {
    import: Import,
    /// Marks of the branch's commits, oldest first, with their subjects.
    feat: Vec<(u32, String)>,
    todo: Vec<(RebaseStepKind, u32, Option<String>)>,
    autosquash: bool,
    /// What the editor writes, keyed by the first line of the text it is given (rewords).
    edits: BTreeMap<String, String>,
    /// What the editor writes when the text holds this line (the subject of the squash step
    /// that gives the chain's message: the text Git hands the editor holds every message of
    /// the chain, also when the chain's owner was left out as empty).
    squashes: BTreeMap<String, String>,
}

const WORDS: [&str; 8] = [
    "parser", "cache", "button", "docs", "tests", "login", "export", "layout",
];

fn subject(rng: &mut Rng, n: usize) -> String {
    format!("c{n} {} {}", rng.pick(&WORDS), rng.below(1000))
}

fn message(rng: &mut Rng, subject: &str) -> String {
    if rng.chance(30) {
        format!("{subject}\n\nBody of {subject}.\nSecond line.")
    } else {
        subject.to_owned()
    }
}

/// Renames a tracked file of `tree` to a new name in the same folder (content unchanged).
fn rename(rng: &mut Rng, tree: &mut Tree) {
    let names: Vec<String> = tree.keys().cloned().collect();
    if names.is_empty() {
        return;
    }
    let from = rng.pick(&names).clone();
    let (dir, file) = match from.rsplit_once('/') {
        Some((d, f)) => (format!("{d}/"), f.to_owned()),
        None => (String::new(), from.clone()),
    };
    let to = format!("{dir}moved-{}-{file}", rng.below(100));
    if tree.contains_key(&to) {
        return;
    }
    let v = tree.remove(&from).unwrap();
    tree.insert(to, v);
}

fn generate(rng: &mut Rng) -> Plan {
    let mut im = Import::default();
    let mut tree = first_tree(rng);
    let mut main = vec![im.commit("main", &[], &tree, "init")];
    for i in 0..rng.below(3) {
        tree = change_tree(rng, &tree, &TRACKED);
        main.push(im.commit(
            "main",
            &[*main.last().unwrap()],
            &tree,
            &format!("main {i}"),
        ));
    }
    let base = *main.last().unwrap();
    let base_tree = tree.clone();
    let autosquash = rng.chance(25);

    // The branch: 1 to 40 commits.
    let n = 1 + rng.below(40);
    let mut feat: Vec<(u32, String)> = Vec::new();
    let mut ft = base_tree.clone();
    let mut prev = base;
    let mut changes: Vec<(Tree, Tree)> = Vec::new();
    for k in 0..n {
        let before = ft.clone();
        let roll = rng.below(100);
        if roll < 6 {
            // Empty: same tree.
        } else if roll < 14 {
            rename(rng, &mut ft);
        } else {
            ft = change_tree(rng, &ft, &TRACKED);
        }
        let mut s = subject(rng, k);
        if autosquash && k > 0 && rng.chance(30) {
            let target = &rng.pick(&feat).1.clone();
            let prefix = *rng.pick(&["fixup! ", "squash! ", "amend! "]);
            s = format!("{prefix}{target}");
        }
        let msg = if s.starts_with("amend! ") {
            format!("{s}\n\n{} amended\n\nNew body.", rng.pick(&WORDS))
        } else {
            message(rng, &s)
        };
        prev = im.commit("feat", &[prev], &ft, &msg);
        feat.push((prev, s));
        changes.push((before, ft.clone()));
    }

    // The target: new commits, maybe a merge, maybe a commit the branch has already.
    let mut mt = base_tree.clone();
    let mut tip = base;
    for i in 0..rng.below(6) {
        if rng.chance(15) {
            let side_tree = change_tree(rng, &mt, &TRACKED);
            let side = im.commit("side", &[tip], &side_tree, &format!("side {i}"));
            let mut merged = change_tree(rng, &mt, &["z.txt"]);
            for (p, v) in &side_tree {
                if p != "z.txt" {
                    merged.insert(p.clone(), v.clone());
                }
            }
            tip = im.commit("main", &[tip, side], &merged, &format!("merge side {i}"));
            mt = merged;
        } else if !autosquash && !changes.is_empty() && rng.chance(25) {
            // The change of one branch commit, applied to the target as well.
            let (before, after) = rng.pick(&changes).clone();
            let mut t = mt.clone();
            for (p, v) in &after {
                if before.get(p) != Some(v) {
                    t.insert(p.clone(), v.clone());
                }
            }
            for p in before.keys() {
                if !after.contains_key(p) {
                    t.remove(p);
                }
            }
            tip = im.commit("main", &[tip], &t, &format!("main applied {i}"));
            mt = t;
        } else {
            mt = change_tree(rng, &mt, &TRACKED);
            tip = im.commit("main", &[tip], &mt, &format!("main more {i}"));
        }
    }

    // The todo.
    let mut edits = BTreeMap::new();
    let mut squashes = BTreeMap::new();
    let mut todo: Vec<(RebaseStepKind, u32, Option<String>)> = Vec::new();
    if !autosquash {
        let mut order: Vec<usize> = (0..n).collect();
        if rng.chance(50) {
            for _ in 0..rng.below(4) {
                let a = rng.below(n);
                let b = rng.below(n);
                order.swap(a, b);
            }
        }
        let mut chain_msg: Option<(String, String)> = None;
        let close = |squashes: &mut BTreeMap<String, String>, msg: &Option<(String, String)>| {
            if let Some((key, m)) = msg {
                squashes.insert(key.clone(), m.clone());
            }
        };
        for &i in &order {
            let (mark, subj) = feat[i].clone();
            let mut kind = match rng.below(100) {
                0..=54 => RebaseStepKind::Pick,
                55..=66 => RebaseStepKind::Reword,
                67..=79 => RebaseStepKind::Squash,
                80..=90 => RebaseStepKind::Fixup,
                _ => RebaseStepKind::Drop,
            };
            let effective_before = todo.iter().any(|(k, _, _)| *k != RebaseStepKind::Drop);
            if !effective_before && matches!(kind, RebaseStepKind::Squash | RebaseStepKind::Fixup) {
                kind = RebaseStepKind::Pick;
            }
            let folds = matches!(kind, RebaseStepKind::Squash | RebaseStepKind::Fixup);
            if !folds && kind != RebaseStepKind::Drop {
                close(&mut squashes, &chain_msg);
                chain_msg = None;
            }
            let msg = match kind {
                RebaseStepKind::Reword => {
                    let m = format!("{subj} reworded {}", rng.below(1000));
                    edits.insert(subj.clone(), m.clone());
                    Some(m)
                }
                RebaseStepKind::Squash => {
                    if rng.chance(50) {
                        let m = format!("squashed {}\n\nGiven body.", rng.below(1000));
                        chain_msg = Some((subj.clone(), m.clone()));
                        Some(m)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            todo.push((kind, mark, msg));
        }
        close(&mut squashes, &chain_msg);
    }
    Plan {
        import: im,
        feat,
        todo,
        autosquash,
        edits,
        squashes,
    }
}

/// `git` with fixed times and the test's editors.
fn git_rebase(dir: &Path, args: &[&str], side: &Path) -> std::process::Output {
    let seq = side.join("seq.sh");
    let ed = side.join("editor.sh");
    Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_DATE", "1700000000 +0000")
        .env("GIT_SEQUENCE_EDITOR", seq.to_str().unwrap())
        .env("GIT_EDITOR", ed.to_str().unwrap())
        .output()
        .expect("git is installed")
}

/// The editor: the message `edits` names for the first line of the text that is not a comment,
/// or the one `squashes` names for a line the text holds; else the text stays (Git then cleans it
/// up).
fn editors(
    side: &Path,
    todo: Option<&str>,
    edits: &BTreeMap<String, String>,
    squashes: &BTreeMap<String, String>,
) {
    let seq = match todo {
        Some(t) => {
            std::fs::write(side.join("todo"), t).unwrap();
            format!("#!/bin/sh\ncp '{}' \"$1\"\n", side.join("todo").display())
        }
        None => "#!/bin/sh\nexit 0\n".into(),
    };
    let mut ed =
        String::from("#!/bin/sh\nfirst=$(grep -v '^#' \"$1\" | grep -v '^$' | head -n 1)\n");
    for (i, (key, msg)) in edits.iter().enumerate() {
        let k = side.join(format!("key{i}"));
        let m = side.join(format!("msg{i}"));
        std::fs::write(&k, key).unwrap();
        std::fs::write(&m, format!("{msg}\n")).unwrap();
        ed.push_str(&format!(
            "if [ \"$first\" = \"$(cat '{}')\" ]; then cp '{}' \"$1\"; exit 0; fi\n",
            k.display(),
            m.display()
        ));
    }
    for (i, (key, msg)) in squashes.iter().enumerate() {
        let k = side.join(format!("squash-key{i}"));
        let m = side.join(format!("squash-msg{i}"));
        std::fs::write(&k, key).unwrap();
        std::fs::write(&m, format!("{msg}\n")).unwrap();
        ed.push_str(&format!(
            "if grep -qxF \"$(cat '{}')\" \"$1\"; then cp '{}' \"$1\"; exit 0; fi\n",
            k.display(),
            m.display()
        ));
    }
    for (name, text) in [("seq.sh", seq), ("editor.sh", ed)] {
        let p = side.join(name);
        std::fs::write(&p, text).unwrap();
        Command::new("chmod").arg("+x").arg(&p).status().unwrap();
    }
}

/// Tree, author and message of every commit in `range`, oldest first.
fn history(dir: &Path, range: &str) -> Vec<String> {
    git(
        dir,
        &[
            "log",
            "--reverse",
            "--format=%T %an <%ae> %ad%n%B%x01",
            "--date=raw",
            range,
        ],
    )
    .split('\u{1}')
    .map(|s| s.trim_start_matches('\n').to_owned())
    .filter(|s| !s.is_empty())
    .collect()
}

fn ids(dir: &Path, range: &str) -> BTreeSet<String> {
    git(dir, &["rev-list", range])
        .lines()
        .map(str::to_owned)
        .collect()
}

fn conflicted(dir: &Path) -> Vec<String> {
    git(dir, &["diff", "--name-only", "--diff-filter=U"])
        .lines()
        .map(|l| format!("/{l}"))
        .collect()
}

fn rev(dir: &Path, r: &str) -> String {
    git(dir, &["rev-parse", r]).trim().to_owned()
}

/// Git's one quirk the comparison allows: when the last `fixup` of a squash chain is dropped as
/// empty (`--empty=drop`), `git` commits its unedited working message, comment lines and all
/// ("# This is a combination of 2 commits."; seen with Git 2.39). RepoTailor gives the chain's
/// message. Such commits are compared without their message (tree, author and date still count).
fn git_quirk(ours: &mut [String], theirs: &mut [String]) {
    for (a, b) in ours.iter_mut().zip(theirs.iter_mut()) {
        let (head, msg) = b.split_once('\n').unwrap_or((b.as_str(), ""));
        if msg.starts_with("# This is a combination of") {
            let head = head.to_owned();
            *b = head;
            *a = a.lines().next().unwrap_or_default().to_owned();
        }
    }
}

/// Runs case `i`; `Some(why)` when RepoTailor and `git` differ.
fn compare(i: usize) -> Option<String> {
    let mut rng = Rng::new(SEED ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let plan = generate(&mut rng);
    let tmp = tempfile::tempdir().unwrap();
    let (ours, theirs, side) = (
        tmp.path().join("ours"),
        tmp.path().join("git"),
        tmp.path().join("side"),
    );
    std::fs::create_dir_all(&side).unwrap();
    init(&ours, &plan.import, "feat");
    init(&theirs, &plan.import, "feat");
    // Marks to ids: the branch's commits, oldest first (from the merge base).
    let merge_base = git(&ours, &["merge-base", "main", "feat"])
        .trim()
        .to_owned();
    let feat_ids: Vec<String> = git(
        &ours,
        &["rev-list", "--reverse", &format!("{merge_base}..feat")],
    )
    .lines()
    .map(str::to_owned)
    .collect();
    if feat_ids.len() != plan.feat.len() {
        return Some(format!(
            "case {i}: generator: {} vs {}",
            feat_ids.len(),
            plan.feat.len()
        ));
    }
    let before_ids: BTreeSet<String> = feat_ids.iter().cloned().collect();
    let mark_id = |mark: u32| -> String {
        let at = plan.feat.iter().position(|(m, _)| *m == mark).unwrap();
        feat_ids[at].clone()
    };

    let request = if plan.autosquash {
        RebaseRequest {
            branch: None,
            onto: "main".into(),
            upstream: None,
            steps: Vec::new(),
            autosquash: true,
            allow_published: false,
        }
    } else {
        RebaseRequest {
            branch: None,
            onto: "main".into(),
            upstream: None,
            steps: plan
                .todo
                .iter()
                .map(|(k, m, msg)| RebaseStep {
                    kind: *k,
                    commit: mark_id(*m),
                    message: msg.clone(),
                })
                .collect(),
            autosquash: false,
            allow_published: false,
        }
    };
    let todo_text = (!plan.autosquash).then(|| {
        plan.todo
            .iter()
            .map(|(k, m, _)| {
                let word = match k {
                    RebaseStepKind::Pick => "pick",
                    RebaseStepKind::Reword => "reword",
                    RebaseStepKind::Edit => "edit",
                    RebaseStepKind::Squash => "squash",
                    RebaseStepKind::Fixup => "fixup",
                    RebaseStepKind::Drop => "drop",
                };
                format!("{word} {}\n", mark_id(*m))
            })
            .collect::<String>()
    });
    editors(&side, todo_text.as_deref(), &plan.edits, &plan.squashes);
    let mut args = vec!["rebase", "-i", "--empty=drop"];
    if plan.autosquash {
        args.push("--autosquash");
    }
    args.push("main");
    let out = git_rebase(&theirs, &args, &side);
    let git_stopped = !out.status.success();
    if git_stopped && !theirs.join(".git/rebase-merge").exists() {
        return Some(format!(
            "case {i}: git failed without stopping: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }

    let w = writer();
    let ours_out = match rebase::run(&w, &ours, &request.action()) {
        Ok(o) => o,
        Err(e) => {
            // Nothing to do on both sides (the todo changes nothing).
            if !git_stopped && rev(&theirs, "feat") == rev(&ours, "feat") {
                return None;
            }
            return Some(format!("case {i}: RepoTailor refused: {e}"));
        }
    };
    let what = format!(
        "case {i} ({} commits, autosquash {}, todo {:?})",
        plan.feat.len(),
        plan.autosquash,
        plan.todo
            .iter()
            .map(|(k, _, m)| format!("{k:?}{}", if m.is_some() { "+msg" } else { "" }))
            .collect::<Vec<_>>()
    );
    match (git_stopped, &ours_out.stopped) {
        (false, None) => {
            let (mut a, mut b) = (history(&ours, "main..feat"), history(&theirs, "main..feat"));
            git_quirk(&mut a, &mut b);
            if a != b {
                return Some(format!(
                    "{what}: histories differ:\nours: {a:#?}\ngit: {b:#?}"
                ));
            }
            let (ta, tb) = (rev(&ours, "feat^{tree}"), rev(&theirs, "feat^{tree}"));
            if ta != tb {
                return Some(format!("{what}: tips differ"));
            }
            // A-3: what git kept as it was, RepoTailor kept too.
            let kept_git: BTreeSet<_> = ids(&theirs, "main..feat")
                .intersection(&before_ids)
                .cloned()
                .collect();
            let kept_ours: BTreeSet<_> = ids(&ours, "main..feat")
                .intersection(&before_ids)
                .cloned()
                .collect();
            if kept_git != kept_ours {
                return Some(format!(
                    "{what}: kept ids differ: ours {kept_ours:?}, git {kept_git:?}"
                ));
            }
            None
        }
        (true, Some(p)) => {
            let stopped_git = std::fs::read_to_string(theirs.join(".git/rebase-merge/stopped-sha"))
                .unwrap_or_default()
                .trim()
                .to_owned();
            if p.stop != RebaseStop::Conflict {
                return Some(format!("{what}: ours stopped for {:?}", p.stop));
            }
            if p.stopped_at.as_deref() != Some(stopped_git.as_str()) {
                return Some(format!(
                    "{what}: stopped at {:?}, git at {stopped_git}",
                    p.stopped_at
                ));
            }
            let (ca, cb) = (p.conflicts.clone(), conflicted(&theirs));
            if ca != cb {
                return Some(format!("{what}: conflicts {ca:?}, git {cb:?}"));
            }
            let (mut a, mut b) = (history(&ours, "main..HEAD"), history(&theirs, "main..HEAD"));
            git_quirk(&mut a, &mut b);
            // A squash chain in progress: `HEAD` carries Git's working message (with its
            // comments); the message the chain ends with is the kit test's matter. Trees and
            // authors still count.
            let rm = theirs.join(".git/rebase-merge");
            let chain = std::fs::read_to_string(rm.join("current-fixups"))
                .is_ok_and(|t| !t.trim().is_empty())
                || rm.join("message-squash").exists()
                || b.last()
                    .is_some_and(|m| m.contains("\n# This is a combination of"));
            if chain {
                for h in [&mut a, &mut b] {
                    if let Some(last) = h.last_mut() {
                        *last = last.lines().next().unwrap_or_default().to_owned();
                    }
                }
            }
            if a != b {
                return Some(format!(
                    "{what}: histories at the stop differ:\nours: {a:#?}\ngit: {b:#?}"
                ));
            }
            None
        }
        (true, None) => Some(format!(
            "{what}: git stopped ({}), RepoTailor did not",
            String::from_utf8_lossy(&out.stdout)
        )),
        (false, Some(p)) => Some(format!("{what}: RepoTailor stopped ({p:?}), git did not")),
    }
}

#[test]
fn a2_a3_rebase_equals_git_rebase_interactive_on_100_random_histories() {
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..WORKERS {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= CASES {
                        return;
                    }
                    if let Some(f) = compare(i) {
                        failures.lock().unwrap().push(f);
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap();
    assert!(
        failures.is_empty(),
        "{} of {CASES} cases differ:\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}
