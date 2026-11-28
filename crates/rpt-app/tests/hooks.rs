// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, gate points F-1, F-2, F-3 and F-5: hooks run like `git` runs them. Two clones of the
//! same repository get the same marker hooks (each writes name, arguments, working directory,
//! `GIT_INDEX_FILE`, stdin and the commit message to a protocol); real `git` does the action in
//! one, RepoTailor in the other, and the two protocols are compared. Real `git` is only the
//! witness here.

#![cfg(unix)]

mod sync_fixture;
mod undo_support;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use rpt_app::hooks::{self, HookName, HookService, Hooks, ShellSearch, find_shell};
use sync_fixture::{Fixture, fixture, git, read, write, writer};
use tk_git_types::actions::GitAction;

const MARKER: &str = r#"#!/bin/sh
n=$(basename "$0")
{
  echo "== $n $*"
  echo "cwd=$(pwd -P)"
  echo "index=$(basename "${GIT_INDEX_FILE-unset}") prefix=[${GIT_PREFIX-unset}] editor=${GIT_EDITOR-unset}"
  case "$n" in
    pre-push|post-rewrite) echo "stdin:"; cat ;;
    commit-msg|prepare-commit-msg) echo "msg:"; cat "$1"; echo "." ;;
  esac
} >> "$MARKER_LOG"
"#;

fn script(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A marker script for every hook; `log` is baked in (hooks run without our environment).
fn markers(dir: &Path, log: &Path) {
    let body = MARKER.replace("$MARKER_LOG", &log.display().to_string());
    for h in HookName::ALL {
        script(&dir.join(h.file()), &body);
    }
}

/// `work` (for RepoTailor) and `twin` (for real `git`): same history, own remote, own protocol.
struct Pair {
    f: Fixture,
    twin: PathBuf,
    log_a: PathBuf,
    log_b: PathBuf,
    remote_b: PathBuf,
}

fn pair() -> Pair {
    let f = fixture();
    let base = f.work.parent().unwrap().to_owned();
    let remote_b = base.join("remote-b.git");
    git(
        &base,
        &[
            "clone",
            "-q",
            "--bare",
            f.remote.to_str().unwrap(),
            "remote-b.git",
        ],
    );
    git(&base, &["clone", "-q", remote_b.to_str().unwrap(), "twin"]);
    let twin = base.join("twin");
    git(&twin, &["config", "user.name", "Ada"]);
    git(&twin, &["config", "user.email", "ada@example.org"]);
    let (log_a, log_b) = (base.join("a.log"), base.join("b.log"));
    markers(&f.work.join(".git/hooks"), &log_a);
    markers(&twin.join(".git/hooks"), &log_b);
    Pair {
        f,
        twin,
        log_a,
        log_b,
        remote_b,
    }
}

impl Pair {
    /// Same working change in both.
    fn both_write(&self, rel: &str, text: &str) {
        write(&self.f.work, rel, text);
        write(&self.twin, rel, text);
    }
    fn both_git(&self, args: &[&str]) {
        git(&self.f.work, args);
        git(&self.twin, args);
    }
    fn clear(&self) {
        let _ = std::fs::remove_file(&self.log_a);
        let _ = std::fs::remove_file(&self.log_b);
    }
    /// The two protocols with what legitimately differs taken out: ids become `S1, S2…` in
    /// order of appearance, the folders `<WT>` and `<REMOTE>`, `index.lock` is `index`.
    fn protocols(&self) -> (String, String) {
        (
            normalize(&self.log_a, &self.f.work, &self.f.remote),
            normalize(&self.log_b, &self.twin, &self.remote_b),
        )
    }
    fn same(&self, what: &str) -> String {
        let (ours, theirs) = self.protocols();
        assert_eq!(
            ours, theirs,
            "{what}: RepoTailor (left) and git (right) differ"
        );
        assert!(!ours.is_empty(), "{what}: no hook ran at all");
        ours
    }
}

fn normalize(log: &Path, wt: &Path, remote: &Path) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_owned());
    let mut text = text
        .replace(canon(wt).to_str().unwrap(), "<WT>")
        .replace(canon(remote).to_str().unwrap(), "<REMOTE>")
        .replace(wt.to_str().unwrap(), "<WT>")
        .replace(remote.to_str().unwrap(), "<REMOTE>")
        .replace("index.lock", "index");
    // 40-hex ids by order of first appearance.
    let mut seen: Vec<String> = Vec::new();
    let bytes = text.clone().into_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| b.is_ascii_hexdigit() && !b.is_ascii_uppercase();
        if i + 40 <= bytes.len()
            && bytes[i..i + 40].iter().all(|b| hex(*b))
            && (i == 0 || !hex(bytes[i - 1]))
            && bytes.get(i + 40).is_none_or(|b| !hex(*b))
        {
            let id = text[i..i + 40].to_owned();
            let n = seen.iter().position(|s| *s == id).unwrap_or_else(|| {
                seen.push(id);
                seen.len() - 1
            });
            out.push_str(&format!("S{}", n + 1));
            i += 40;
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    text = out;
    text
}

fn log() -> std::sync::Arc<undo_support::TestLog> {
    undo_support::log()
}

fn set_default_branch_tracking(p: &Pair) {
    // `git push` of the twin and RepoTailor's push both go to their own `origin/main`.
    let _ = p;
}

#[test]
fn f1_commit_and_amend_run_the_hooks_git_runs() {
    log();
    let p = pair();
    let w = writer();
    p.both_write("a.txt", "one\n");
    p.clear();
    w.commit(&p.f.work, "Add a", &["a.txt".into()]).unwrap();
    p.both_git(&["add", "a.txt"]);
    // (the twin: the same change, committed by git; the files were staged by `add` above)
    git(&p.twin, &["commit", "-q", "-m", "Add a"]);
    let proto = p.same("commit");
    for h in [
        "pre-commit",
        "prepare-commit-msg",
        "commit-msg",
        "post-commit",
    ] {
        assert!(proto.contains(&format!("== {h}")), "{h}\n{proto}");
    }
    let order: Vec<&str> = proto.lines().filter(|l| l.starts_with("== ")).collect();
    assert_eq!(
        order
            .iter()
            .map(|l| l.split(' ').nth(1).unwrap())
            .collect::<Vec<_>>(),
        [
            "pre-commit",
            "prepare-commit-msg",
            "commit-msg",
            "post-commit"
        ]
    );
    assert!(proto.contains("== prepare-commit-msg .git/COMMIT_EDITMSG message"));

    // Amend: the message goes through the hooks again, and post-rewrite follows post-commit.
    p.clear();
    w.apply(
        &p.f.work,
        &GitAction::Amend {
            message: Some("Add a, reworded".into()),
            paths: Vec::new(),
            staged: false,
        },
    )
    .unwrap();
    git(
        &p.twin,
        &["commit", "-q", "--amend", "-m", "Add a, reworded"],
    );
    let proto = p.same("amend");
    assert!(proto.contains("== post-rewrite amend"), "{proto}");
    let order: Vec<&str> = proto
        .lines()
        .filter(|l| l.starts_with("== "))
        .map(|l| l.split(' ').nth(1).unwrap())
        .collect();
    assert_eq!(
        order,
        [
            "pre-commit",
            "prepare-commit-msg",
            "commit-msg",
            "post-commit",
            "post-rewrite"
        ]
    );
}

#[test]
fn f1_merge_switch_and_push_run_the_hooks_git_runs() {
    log();
    let p = pair();
    let w = writer();
    // A side branch and a diverged main in both clones, made with git, identical.
    p.both_git(&["switch", "-q", "-c", "side"]);
    p.both_write("side.txt", "side\n");
    p.both_git(&["add", "-A"]);
    p.both_git(&["commit", "-q", "-m", "side", "--no-verify"]);
    p.both_git(&["switch", "-q", "main"]);
    p.both_write("main.txt", "main\n");
    p.both_git(&["add", "-A"]);
    p.both_git(&["commit", "-q", "-m", "main", "--no-verify"]);

    // Switch: post-checkout <old> <new> 1.
    p.clear();
    w.apply(
        &p.f.work,
        &GitAction::Switch {
            target: "side".into(),
        },
    )
    .unwrap();
    git(&p.twin, &["checkout", "-q", "side"]);
    let proto = p.same("switch");
    assert!(proto.contains("== post-checkout S1 S2 1"), "{proto}");
    p.both_git(&["switch", "-q", "main"]);

    // Merge with a merge commit: pre-merge-commit, the message hooks on MERGE_MSG, post-merge 0.
    p.clear();
    w.apply(
        &p.f.work,
        &GitAction::Merge {
            from: "side".into(),
        },
    )
    .unwrap();
    git(
        &p.twin,
        &["merge", "-q", "side", "-m", "Merge side into main"],
    );
    let proto = p.same("merge");
    let order: Vec<&str> = proto
        .lines()
        .filter(|l| l.starts_with("== "))
        .map(|l| l.split(' ').nth(1).unwrap())
        .collect();
    assert_eq!(
        order,
        [
            "pre-merge-commit",
            "prepare-commit-msg",
            "commit-msg",
            "post-merge"
        ]
    );
    assert!(proto.contains("== post-merge 0"));

    // Push: pre-push <remote> <url> with the ref lines on stdin.
    p.clear();
    w.apply(&p.f.work, &GitAction::Push).unwrap();
    git(&p.twin, &["push", "-q"]);
    let proto = p.same("push");
    assert!(proto.contains("== pre-push origin <REMOTE>"), "{proto}");
    assert!(
        proto.contains("refs/heads/main S1 refs/heads/main S2"),
        "{proto}"
    );
}

#[test]
fn f1_fast_forward_merge_runs_only_post_merge() {
    log();
    let p = pair();
    let w = writer();
    p.both_git(&["switch", "-q", "-c", "side"]);
    p.both_write("side.txt", "side\n");
    p.both_git(&["add", "-A"]);
    p.both_git(&["commit", "-q", "-m", "side", "--no-verify"]);
    p.both_git(&["switch", "-q", "main"]);
    p.clear();
    w.apply(
        &p.f.work,
        &GitAction::Merge {
            from: "side".into(),
        },
    )
    .unwrap();
    git(&p.twin, &["merge", "-q", "side"]);
    let proto = p.same("fast-forward");
    let order: Vec<&str> = proto
        .lines()
        .filter(|l| l.starts_with("== "))
        .map(|l| l.split(' ').nth(1).unwrap())
        .collect();
    assert_eq!(order, ["post-merge"]);
}

#[test]
fn f1_rebase_hooks_have_git_arguments_and_stdin() {
    log();
    let p = pair();
    p.both_git(&["switch", "-q", "-c", "feat"]);
    p.both_write("feat.txt", "feat\n");
    p.both_git(&["add", "-A"]);
    p.both_git(&["commit", "-q", "-m", "feat", "--no-verify"]);
    p.both_git(&["switch", "-q", "main"]);
    p.both_write("main.txt", "main\n");
    p.both_git(&["add", "-A"]);
    p.both_git(&["commit", "-q", "-m", "main", "--no-verify"]);
    p.both_git(&["switch", "-q", "feat"]);
    let old = git(&p.f.work, &["rev-parse", "HEAD"]);
    p.clear();
    git(&p.twin, &["rebase", "-q", "main"]);
    let new = git(&p.twin, &["rev-parse", "HEAD"]);
    let onto = git(&p.twin, &["rev-parse", "main"]);
    // What the rebase strand does at the same points.
    hooks::pre_rebase(&p.f.work, "main", None).unwrap();
    hooks::post_checkout(&p.f.work, &old, &onto, true).unwrap();
    hooks::post_rewrite(&p.f.work, "rebase", &[(old, new)]).unwrap();
    // `git rebase` also runs the commit hooks for each commit it replays; those belong to
    // the rebase strand's commits, so compare the three hooks around them.
    let keep = |t: String| {
        t.split("== ")
            .filter(|b| {
                ["pre-rebase", "post-checkout", "post-rewrite"]
                    .iter()
                    .any(|h| b.starts_with(h))
            })
            .collect::<Vec<_>>()
            .join("== ")
    };
    let (ours, theirs) = p.protocols();
    assert_eq!(keep(ours), keep(theirs), "rebase");
    let proto = keep(p.protocols().0);
    let proto = format!("== {proto}");
    let order: Vec<&str> = proto
        .lines()
        .filter(|l| l.starts_with("== "))
        .map(|l| l.split(' ').nth(1).unwrap())
        .collect();
    assert_eq!(order, ["pre-rebase", "post-checkout", "post-rewrite"]);
    assert!(proto.contains("== pre-rebase main"));
    assert!(proto.contains("== post-rewrite rebase"));
}

fn op_count(w: &Path) -> usize {
    log().count(w)
}

#[test]
fn f2_failing_pre_hooks_stop_before_anything_changes() {
    log();
    let f = fixture();
    let w = writer();
    let hooks_dir = f.work.join(".git/hooks");
    write(&f.work, "a.txt", "one\n");
    let head = f.head();
    let ops = op_count(&f.work);

    for name in ["pre-commit", "commit-msg"] {
        script(
            &hooks_dir.join(name),
            "#!/bin/sh\necho \"no way\" >&2\nexit 1\n",
        );
        let e = w.commit(&f.work, "Add a", &["a.txt".into()]).unwrap_err();
        let m = e.to_string();
        assert!(
            m.contains(name) && m.contains("no way") && m.contains("Nothing was changed"),
            "{m}"
        );
        assert_eq!(f.head(), head);
        assert_eq!(op_count(&f.work), ops, "{name} left an operation behind");
        assert_eq!(read(&f.work, "a.txt"), "one\n");
        std::fs::remove_file(hooks_dir.join(name)).unwrap();
    }

    // pre-push: nothing reaches the remote, no operation.
    let ok = w.commit(&f.work, "Add a", &["a.txt".into()]).unwrap();
    let ops = op_count(&f.work);
    script(&hooks_dir.join("pre-push"), "#!/bin/sh\nexit 3\n");
    let e = w.push(&f.work).unwrap_err();
    assert!(e.to_string().contains("pre-push"), "{e}");
    assert_ne!(f.remote_ref("main").as_deref(), Some(ok.oid.as_str()));
    assert_eq!(op_count(&f.work), ops);
    assert!(w.apply(&f.work, &GitAction::Push).is_err());
    assert_eq!(op_count(&f.work), ops);

    // pre-rebase.
    script(&hooks_dir.join("pre-rebase"), "#!/bin/sh\nexit 1\n");
    assert!(hooks::pre_rebase(&f.work, "main", None).is_err());
}

#[test]
fn f2_commit_msg_may_change_the_message_and_post_hooks_change_nothing() {
    log();
    let f = fixture();
    let w = writer();
    let hooks_dir = f.work.join(".git/hooks");
    script(
        &hooks_dir.join("commit-msg"),
        "#!/bin/sh\nprintf 'JIRA-1: %s\\n' \"$(cat \"$1\")\" > \"$1\"\n",
    );
    script(&hooks_dir.join("post-commit"), "#!/bin/sh\nexit 1\n");
    script(&hooks_dir.join("post-checkout"), "#!/bin/sh\nexit 1\n");
    write(&f.work, "a.txt", "one\n");
    w.commit(&f.work, "Add a", &["a.txt".into()]).unwrap();
    assert_eq!(
        git(&f.work, &["log", "-1", "--format=%B"]).trim(),
        "JIRA-1: Add a"
    );
    // The post hooks failed and nothing noticed.
    git(&f.work, &["branch", "other"]);
    w.apply(
        &f.work,
        &GitAction::Switch {
            target: "other".into(),
        },
    )
    .unwrap();
    assert_eq!(git(&f.work, &["branch", "--show-current"]), "other");
    // An empty message after the hooks is refused.
    script(&hooks_dir.join("commit-msg"), "#!/bin/sh\n: > \"$1\"\n");
    write(&f.work, "b.txt", "b\n");
    assert!(w.commit(&f.work, "Add b", &["b.txt".into()]).is_err());
}

#[test]
fn f3_hooks_path_absolute_and_relative_and_skip_once() {
    log();
    let f = fixture();
    let w = writer();
    let marks = f.work.parent().unwrap().join("m.log");
    markers(
        &f.work.join(".git/hooks"),
        &f.work.parent().unwrap().join("unused.log"),
    );
    markers(&f.work.join("my-hooks"), &marks);
    git(&f.work, &["config", "core.hooksPath", "my-hooks"]);
    write(&f.work, "a.txt", "one\n");
    w.commit(&f.work, "Add a", &["a.txt".into()]).unwrap();
    let ran = std::fs::read_to_string(&marks).unwrap();
    assert!(ran.contains("== pre-commit"), "{ran}");
    assert!(!f.work.parent().unwrap().join("unused.log").exists());
    let env = Hooks.environment(&f.work).unwrap();
    assert!(env.hooks_path.ends_with("/my-hooks"), "{env:?}");
    assert!(Hooks.list(&f.work).unwrap().iter().all(|h| h.runnable));

    // Absolute.
    let abs = f.work.parent().unwrap().join("abs-hooks");
    let abs_log = f.work.parent().unwrap().join("abs.log");
    markers(&abs, &abs_log);
    git(
        &f.work,
        &["config", "core.hooksPath", abs.to_str().unwrap()],
    );
    write(&f.work, "b.txt", "b\n");
    w.commit(&f.work, "Add b", &["b.txt".into()]).unwrap();
    assert!(
        std::fs::read_to_string(&abs_log)
            .unwrap()
            .contains("== commit-msg")
    );

    // Skip once: only the three skippable hooks stay out, once.
    let _ = std::fs::remove_file(&abs_log);
    assert!(Hooks.skip_next(&f.work, true).unwrap());
    write(&f.work, "c.txt", "c\n");
    w.commit(&f.work, "Add c", &["c.txt".into()]).unwrap();
    let ran = std::fs::read_to_string(&abs_log).unwrap();
    assert!(
        !ran.contains("== pre-commit") && !ran.contains("== commit-msg"),
        "{ran}"
    );
    assert!(
        ran.contains("== prepare-commit-msg") && ran.contains("== post-commit"),
        "{ran}"
    );
    // The next one runs them again.
    let _ = std::fs::remove_file(&abs_log);
    write(&f.work, "d.txt", "d\n");
    w.commit(&f.work, "Add d", &["d.txt".into()]).unwrap();
    assert!(
        std::fs::read_to_string(&abs_log)
            .unwrap()
            .contains("== pre-commit")
    );
    // Cancelling the request.
    assert!(Hooks.skip_next(&f.work, true).unwrap());
    assert!(!Hooks.skip_next(&f.work, false).unwrap());
    // Skipping covers pre-push, too.
    script(&abs.join("pre-push"), "#!/bin/sh\nexit 1\n");
    Hooks.skip_next(&f.work, true).unwrap();
    w.push(&f.work).unwrap();
}

#[test]
fn f4_output_is_live_runs_are_kept_and_a_hanging_hook_can_be_cancelled() {
    log();
    let f = fixture();
    let w = writer();
    let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = lines.clone();
    hooks::set_output_sink(move |l| {
        sink.lock()
            .unwrap()
            .push((l.run.clone(), l.line.clone(), l.stderr))
    });
    let hooks_dir = f.work.join(".git/hooks");
    script(
        &hooks_dir.join("pre-commit"),
        "#!/bin/sh\necho one\necho two >&2\necho three\n",
    );
    write(&f.work, "a.txt", "one\n");
    w.commit(&f.work, "Add a", &["a.txt".into()]).unwrap();
    let runs = Hooks.runs(&f.work).unwrap();
    assert_eq!(runs[0].name, HookName::PreCommit);
    assert_eq!(runs[0].exit_code, Some(0));
    assert_eq!(runs[0].output, "one\ntwo\nthree\n");
    let got: Vec<(String, bool)> = lines
        .lock()
        .unwrap()
        .iter()
        .filter(|(r, _, _)| *r == runs[0].id)
        .map(|(_, l, e)| (l.clone(), *e))
        .collect();
    assert_eq!(
        got,
        [
            ("one".into(), false),
            ("two".into(), false),
            ("three".into(), false)
        ]
    );

    // A hook that hangs: cancelled from another thread; the commit stops.
    script(
        &hooks_dir.join("pre-commit"),
        "#!/bin/sh\necho started\nsleep 60\n",
    );
    write(&f.work, "b.txt", "b\n");
    let work = f.work.clone();
    let canceller = std::thread::spawn(move || {
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if let Some(r) = Hooks.runs(&work).unwrap().first()
                && r.exit_code.is_none()
                && !r.cancelled
                && r.output.is_empty()
                && r.name == HookName::PreCommit
                && Hooks.cancel(&work, &r.id).is_ok()
            {
                return true;
            }
        }
        false
    });
    let started = std::time::Instant::now();
    let e = w.commit(&f.work, "Add b", &["b.txt".into()]).unwrap_err();
    assert!(canceller.join().unwrap());
    assert!(started.elapsed().as_secs() < 30, "the hook was not stopped");
    assert!(e.to_string().contains("cancelled"), "{e}");
    assert!(Hooks.runs(&f.work).unwrap()[0].cancelled);
    assert!(Hooks.cancel(&f.work, "nope").is_err());
}

#[test]
fn f5_windows_shell_is_found_or_named() {
    use std::collections::HashSet;
    let machine = |files: &[&str], env: &[(&str, &str)]| {
        let files: HashSet<PathBuf> = files.iter().map(PathBuf::from).collect();
        let env: Vec<(String, String)> = env
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect();
        move |windows: bool| {
            let files = files.clone();
            let env = env.clone();
            find_shell(&ShellSearch {
                windows,
                env: &move |k| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()),
                exists: &move |p| files.contains(p),
            })
        }
    };
    // Git for Windows in Program Files wins over a `sh` on PATH.
    let find = machine(
        &["/pf/Git/bin/sh.exe", "/tools/sh.exe"],
        &[("ProgramFiles", "/pf"), ("PATH", "/tools")],
    );
    assert_eq!(find(true), Some(PathBuf::from("/pf/Git/bin/sh.exe")));
    assert_eq!(find(false), None, "on Unix the #! line decides");
    // Only `git.exe` on PATH tells where Git for Windows is.
    let find = machine(
        &["/opt/Git/cmd/git.exe", "/opt/Git/usr/bin/sh.exe"],
        &[("PATH", "/x:/opt/Git/cmd")],
    );
    assert_eq!(find(true), Some(PathBuf::from("/opt/Git/usr/bin/sh.exe")));
    // A `sh` on PATH.
    let find = machine(&["/msys/bin/sh.exe"], &[("PATH", "/a:/msys/bin")]);
    assert_eq!(find(true), Some(PathBuf::from("/msys/bin/sh.exe")));
    // Nothing: the app says so (see the unit test in the crate for the plain-words hint).
    let find = machine(&[], &[("ProgramFiles", "/pf"), ("PATH", "/a")]);
    assert_eq!(find(true), None);
}

#[test]
fn hooks_that_are_not_executable_or_missing_do_not_run() {
    log();
    let f = fixture();
    let w = writer();
    let hook = f.work.join(".git/hooks/pre-commit");
    std::fs::write(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o644)).unwrap();
    write(&f.work, "a.txt", "one\n");
    w.commit(&f.work, "Add a", &["a.txt".into()]).unwrap();
    let list = Hooks.list(&f.work).unwrap();
    assert!(
        list.iter()
            .any(|h| h.name == HookName::PreCommit && !h.runnable)
    );
    let _ = (Command::new("true"), set_default_branch_tracking);
}
