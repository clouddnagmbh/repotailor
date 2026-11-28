// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 3, gate point F-6: external diff and merge tools from the Git configuration, run with a
//! tool double (a shell command that records what it was given). The merge tool's result is an
//! operation, and its undo brings the conflicted file back byte for byte.

#![cfg(unix)]

mod sync_fixture;
mod undo_support;

use std::path::Path;
use std::time::{Duration, Instant};

use rpt_app::hooks::{HookService, Hooks, Launch, OpenTarget, Platform, ToolKind, launch};
use sync_fixture::{Fixture, fixture, git, read, snapshot, write, writer};
use tk_git_types::GitPullResult;
use tk_git_types::actions::GitAction;

fn wait_for(path: &Path) -> String {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) {
        if let Ok(s) = std::fs::read_to_string(path)
            && !s.is_empty()
        {
            return s;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("{} never appeared", path.display());
}

/// A merge stopped on README.md: base "line two", ours ADA, theirs BOB.
fn conflicted() -> Fixture {
    let f = fixture();
    let w = writer();
    f.they_push(
        "README.md",
        "# App\n\nline one\nBOB\nline three\n",
        "Bob edits",
    );
    write(&f.work, "README.md", "# App\n\nline one\nADA\nline three\n");
    w.commit(&f.work, "Ada edits", &["README.md".into()])
        .unwrap();
    let r = w.pull(&f.work).unwrap();
    assert!(matches!(r, GitPullResult::Conflicts { .. }), "{r:?}");
    f
}

#[test]
fn f6_tools_come_from_the_git_configuration() {
    let f = fixture();
    git(&f.work, &["config", "diff.tool", "mine"]);
    git(&f.work, &["config", "difftool.mine.cmd", "true"]);
    git(&f.work, &["config", "difftool.other.cmd", "true"]);
    git(&f.work, &["config", "merge.tool", "merger"]);
    git(&f.work, &["config", "mergetool.merger.cmd", "true"]);
    let tools = Hooks.tools(&f.work).unwrap();
    let of = |kind, name: &str| {
        tools
            .iter()
            .find(|t| t.kind == kind && t.name == name)
            .cloned()
    };
    let mine = of(ToolKind::Diff, "mine").unwrap();
    assert!(mine.configured && mine.command == "true");
    assert!(!of(ToolKind::Diff, "other").unwrap().configured);
    assert!(of(ToolKind::Merge, "merger").unwrap().configured);
    // The configured one comes first.
    assert_eq!(
        tools
            .iter()
            .find(|t| t.kind == ToolKind::Diff)
            .unwrap()
            .name,
        "mine"
    );
}

#[test]
fn f6_the_diff_tool_gets_local_and_remote() {
    let f = fixture();
    let out = f.work.parent().unwrap().join("diff.out");
    git(&f.work, &["config", "diff.tool", "dbl"]);
    git(
        &f.work,
        &[
            "config",
            "difftool.dbl.cmd",
            &format!(
                "{{ cat \"$LOCAL\"; echo ---; cat \"$REMOTE\"; }} > '{}.tmp' && mv '{}.tmp' '{}'",
                out.display(),
                out.display(),
                out.display()
            ),
        ],
    );
    write(&f.work, "src/app.txt", "changed\n");
    Hooks.diff(&f.work, "/src/app.txt", None, None).unwrap();
    assert_eq!(wait_for(&out), "app\n---\nchanged\n");
    // From an older revision, with a tool named by the caller.
    let _ = std::fs::remove_file(&out);
    let first = f.head();
    git(&f.work, &["add", "-A"]);
    git(&f.work, &["commit", "-q", "-m", "second"]);
    Hooks
        .diff(&f.work, "/src/app.txt", Some(&first), Some("dbl"))
        .unwrap();
    assert_eq!(wait_for(&out), "app\n---\nchanged\n");
    // No tool set, none named: plain words.
    git(&f.work, &["config", "--unset", "diff.tool"]);
    let e = Hooks.diff(&f.work, "/src/app.txt", None, None).unwrap_err();
    assert!(e.to_string().contains("diff.tool"), "{e}");
    assert!(Hooks.diff(&f.work, "/../x", None, Some("dbl")).is_err());
}

#[test]
fn f6_the_merge_tool_result_is_an_operation_with_undo() {
    let log = undo_support::log();
    let f = conflicted();
    let w = writer();
    let seen = f.work.parent().unwrap().join("merge.seen");
    git(&f.work, &["config", "merge.tool", "dbl"]);
    git(
        &f.work,
        &[
            "config",
            "mergetool.dbl.cmd",
            &format!(
                "echo \"L=$(sed -n 4p \"$LOCAL\") R=$(sed -n 4p \"$REMOTE\") B=$(sed -n 4p \"$BASE\")\" > '{}'; printf '# App\\n\\nline one\\nBOTH\\nline three\\n' > \"$MERGED\"",
                seen.display()
            ),
        ],
    );
    let before = snapshot(&f.work);
    let ops = log.count(&f.work);
    let r = Hooks.merge(&f.work, "README.md", None).unwrap();
    assert_eq!(wait_for(&seen).trim(), "L=ADA R=BOB B=line two");
    assert_eq!(
        read(&f.work, "README.md"),
        "# App\n\nline one\nBOTH\nline three\n"
    );
    assert_eq!(log.count(&f.work), ops + 1);
    assert!(r.operation.summary.contains("README.md") && r.reload);
    assert!(!git(&f.work, &["status", "--porcelain"]).contains("UU"));

    // Undo: the conflict, byte for byte.
    w.undo_operation(&f.work, &r.operation.id).unwrap();
    assert_eq!(snapshot(&f.work), before);
    assert!(git(&f.work, &["status", "--porcelain"]).contains("UU README.md"));
    let c = w.conflict(&f.work, "README.md").unwrap();
    assert!(c.ours.unwrap().contains("ADA"));
}

#[test]
fn f6_a_merge_tool_that_fails_or_saves_nothing_changes_nothing() {
    let log = undo_support::log();
    let f = conflicted();
    let before = snapshot(&f.work);
    let ops = log.count(&f.work);
    for (cmd, what) in [
        ("printf 'junk' > \"$MERGED\"; exit 1", "exit code 1"),
        ("true", "not saved"),
        (
            "printf '<<<<<<< a\\nx\\n=======\\ny\\n>>>>>>> b\\n' > \"$MERGED\"",
            "conflict markers",
        ),
    ] {
        git(&f.work, &["config", "mergetool.dbl.cmd", cmd]);
        let e = Hooks.merge(&f.work, "README.md", Some("dbl")).unwrap_err();
        assert!(e.to_string().contains(what), "{e}");
        assert_eq!(snapshot(&f.work), before, "{cmd}");
        assert_eq!(log.count(&f.work), ops);
    }
    // trustExitCode: an untouched file is a resolution when the tool says so.
    git(
        &f.work,
        &[
            "config",
            "mergetool.dbl.cmd",
            "printf 'ok\\n' > \"$MERGED\"",
        ],
    );
    git(&f.work, &["config", "mergetool.dbl.trustExitCode", "true"]);
    Hooks.merge(&f.work, "README.md", Some("dbl")).unwrap();
    assert_eq!(read(&f.work, "README.md"), "ok\n");
    // Not conflicted any more: refused.
    assert!(Hooks.merge(&f.work, "README.md", Some("dbl")).is_err());
    let _ = GitAction::Abort;
}

#[test]
fn f6_open_in_terminal_finder_explorer_and_editor() {
    let dir = Path::new("/r");
    let file = Path::new("/r/src/a.txt");
    let prog =
        |p: &str, a: &[&str]| Launch::Program(p.into(), a.iter().map(|s| (*s).into()).collect());
    assert_eq!(
        launch(Platform::Mac, OpenTarget::Terminal, dir, None, None),
        prog("open", &["-a", "Terminal", "/r"])
    );
    assert_eq!(
        launch(Platform::Mac, OpenTarget::Folder, dir, Some(file), None),
        prog("open", &["-R", "/r/src/a.txt"])
    );
    assert_eq!(
        launch(Platform::Windows, OpenTarget::Folder, dir, Some(file), None),
        prog("explorer", &["/select,/r/src/a.txt"])
    );
    assert_eq!(
        launch(Platform::Windows, OpenTarget::Folder, dir, None, None),
        prog("explorer", &["/r"])
    );
    assert_eq!(
        launch(Platform::Mac, OpenTarget::Editor, dir, Some(file), None),
        prog("open", &["-t", "/r/src/a.txt"])
    );
    assert_eq!(
        launch(
            Platform::Other,
            OpenTarget::Editor,
            dir,
            Some(file),
            Some("code --wait")
        ),
        Launch::Shell("code --wait \"$RPT_FILE\"".into())
    );
}

#[test]
fn f6_opening_stays_inside_the_repository() {
    // The editor itself is `GIT_EDITOR`, else `core.editor` (as `git` picks it), so the launch
    // is covered above and by the hand demo; paths that leave the repository are refused.
    let f = fixture();
    assert!(
        Hooks
            .open(&f.work, OpenTarget::Editor, Some("/../etc/passwd"))
            .is_err()
    );
    assert!(
        Hooks
            .open(&f.work, OpenTarget::Folder, Some("/a//b"))
            .is_err()
    );
}
