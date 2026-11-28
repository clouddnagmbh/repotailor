// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, gate points B-1, B-3 and B-5: what staging does to the index equals what real `git`
//! does for the same choice (`git add`, `git reset`, `git apply --cached [-R]`; the `git`
//! program is only the comparison here), "commit without staging" leaves the index alone, and a
//! binary or stale choice is refused in plain words without touching anything.
//!
//! "Equal" means: `git ls-files --stage` lists the same modes, blob ids and paths. The `.git/index`
//! file itself also holds timestamps and file sizes of the moment it was written, which differ
//! between two runs by nature; the blob ids carry the content.

mod staging_support;

use rpt_app::AppError;
use rpt_app::git::open;
use rpt_app::git::types::index::GitPatchSide;
use rpt_app::staging;
use staging_support::*;

fn crlf() -> Vec<u8> {
    (1..=12)
        .map(|i| format!("row {i}\r\n"))
        .collect::<String>()
        .into_bytes()
}

/// `a.txt` (30 lines), `b.txt` (CRLF), `c.txt` (no line break at the end), `d.txt` (to delete),
/// `old.txt` (to rename); then the working tree changes.
fn fixture() -> tempfile::TempDir {
    let t = repo(&[
        ("a.txt", numbered(30).as_bytes()),
        ("b.txt", &crlf()),
        ("c.txt", b"one\ntwo\nthree"),
        ("d.txt", b"gone\n"),
        ("old.txt", b"moved\ncontent\nhere\n"),
    ]);
    let d = t.path();
    let a = numbered(30)
        .replace("line 2\n", "line 2 changed\n")
        .replace("line 3\n", "line 3 changed\n")
        .replace("line 15\n", "line 15 changed\n")
        .replace("line 29\n", "line 29 changed\n");
    write(d, "a.txt", a);
    write(
        d,
        "b.txt",
        String::from_utf8(crlf())
            .unwrap()
            .replace("row 6\r\n", "row six\r\n"),
    );
    write(d, "c.txt", "one\ntwo\nthree and four");
    std::fs::remove_file(d.join("d.txt")).unwrap();
    write(d, "n.txt", "brand new\n");
    std::fs::rename(d.join("old.txt"), d.join("new.txt")).unwrap();
    t
}

fn svec(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn b1_whole_files_stage_and_unstage_like_git() {
    let ours = fixture();
    let theirs = copy_of(ours.path());
    let all = svec(&[
        "/a.txt", "/b.txt", "/c.txt", "/d.txt", "/n.txt", "/old.txt", "/new.txt",
    ]);
    staging::stage(ours.path(), &all).unwrap();
    git(theirs.path(), &["add", "-A"]);
    assert_eq!(index_state(ours.path()), index_state(theirs.path()));
    assert_eq!(
        git(ours.path(), &["diff", "--cached", "-M", "--stat"]),
        git(theirs.path(), &["diff", "--cached", "-M", "--stat"])
    );
    assert!(
        git(ours.path(), &["diff", "--cached", "-M", "--name-status"])
            .contains("R100\told.txt\tnew.txt")
    );

    staging::unstage(ours.path(), &all).unwrap();
    git(theirs.path(), &["reset", "-q"]);
    assert_eq!(index_state(ours.path()), index_state(theirs.path()));
    assert_eq!(git(ours.path(), &["diff", "--cached"]), "");
}

#[test]
fn b1_hunks_stage_and_unstage_like_git_apply_cached() {
    let ours = fixture();
    let theirs = copy_of(ours.path());
    let d = staging::index_diff(ours.path(), "/a.txt", GitPatchSide::Unstaged).unwrap();
    let (header, hunks) = git_hunks(theirs.path(), "a.txt", false);
    assert_eq!(d.diff.hunks.len(), hunks.len(), "same hunks as git");
    assert_eq!(hunks.len(), 3);

    // Stage the middle hunk only.
    staging::stage_patch(ours.path(), &selection(&d, "/a.txt", &[(1, None)])).unwrap();
    git_apply(
        theirs.path(),
        &format!("{header}{}", hunks[1]),
        &["--cached"],
    );
    assert_eq!(index_state(ours.path()), index_state(theirs.path()));
    assert_eq!(
        git(ours.path(), &["diff", "--cached"]),
        git(theirs.path(), &["diff", "--cached"])
    );

    // The file is staged in part: both sides are there (B-2 at the backend).
    let staged = staging::index_diff(ours.path(), "/a.txt", GitPatchSide::Staged).unwrap();
    let rest = staging::index_diff(ours.path(), "/a.txt", GitPatchSide::Unstaged).unwrap();
    assert_eq!(staged.diff.hunks.len(), 1);
    assert_eq!(rest.diff.hunks.len(), 2);

    // Stage the first of what is left, then take the middle one back out.
    staging::stage_patch(ours.path(), &selection(&rest, "/a.txt", &[(0, None)])).unwrap();
    git_apply(
        theirs.path(),
        &format!("{header}{}", hunks[0]),
        &["--cached"],
    );
    assert_eq!(index_state(ours.path()), index_state(theirs.path()));
    let staged = staging::index_diff(ours.path(), "/a.txt", GitPatchSide::Staged).unwrap();
    assert_eq!(staged.diff.hunks.len(), 2);
    staging::unstage_patch(ours.path(), &selection(&staged, "/a.txt", &[(1, None)])).unwrap();
    let (_, cached) = git_hunks(theirs.path(), "a.txt", true);
    git_apply(
        theirs.path(),
        &format!("{header}{}", cached[1]),
        &["--cached", "-R"],
    );
    assert_eq!(index_state(ours.path()), index_state(theirs.path()));
    assert_eq!(
        git(ours.path(), &["diff", "--cached"]),
        git(theirs.path(), &["diff", "--cached"])
    );
}

#[test]
fn b1_single_lines_stage_and_unstage_like_git_apply_cached() {
    let ours = fixture();
    let theirs = copy_of(ours.path());
    let d = staging::index_diff(ours.path(), "/a.txt", GitPatchSide::Unstaged).unwrap();
    // The first hunk: lines 2 and 3 replaced, i.e. two removals and two additions (with context
    // around). Choose the first removal and the first addition only.
    let hunk = &d.diff.hunks[0];
    let kinds: Vec<_> = hunk
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind != tk_git_types::DiffLineKind::Context)
        .map(|(i, l)| (i, l.kind))
        .collect();
    assert_eq!(kinds.len(), 4, "{kinds:?}");
    let first = |k| kinds.iter().find(|(_, kind)| *kind == k).unwrap().0;
    let (removed, added) = (
        first(tk_git_types::DiffLineKind::Removed),
        first(tk_git_types::DiffLineKind::Added),
    );
    let picked = vec![removed as u32, added as u32];
    staging::stage_patch(ours.path(), &selection(&d, "/a.txt", &[(0, Some(picked))])).unwrap();
    git_apply(
        theirs.path(),
        &patch_text(&d.diff, &[(0, Some(vec![removed, added]))], false),
        &["--cached"],
    );
    assert_eq!(index_state(ours.path()), index_state(theirs.path()));
    assert_eq!(
        git(ours.path(), &["diff", "--cached"]),
        git(theirs.path(), &["diff", "--cached"])
    );
    assert_eq!(
        git(ours.path(), &["show", ":a.txt"]).lines().nth(2),
        Some("line 2 changed")
    );

    // And back: unstage the same two lines.
    let staged = staging::index_diff(ours.path(), "/a.txt", GitPatchSide::Staged).unwrap();
    staging::unstage_patch(ours.path(), &selection(&staged, "/a.txt", &[(0, None)])).unwrap();
    git(theirs.path(), &["reset", "-q", "--", "a.txt"]);
    assert_eq!(index_state(ours.path()), index_state(theirs.path()));
    assert_eq!(git(ours.path(), &["diff", "--cached"]), "");
}

#[test]
fn b1_crlf_and_missing_final_line_break_stay_byte_exact() {
    for (file, count) in [("b.txt", 1), ("c.txt", 1)] {
        let ours = fixture();
        let theirs = copy_of(ours.path());
        let d =
            staging::index_diff(ours.path(), &format!("/{file}"), GitPatchSide::Unstaged).unwrap();
        let (header, hunks) = git_hunks(theirs.path(), file, false);
        assert_eq!(d.diff.hunks.len(), count);
        assert_eq!(hunks.len(), count);
        staging::stage_patch(
            ours.path(),
            &selection(&d, &format!("/{file}"), &[(0, None)]),
        )
        .unwrap();
        git_apply(
            theirs.path(),
            &format!("{header}{}", hunks[0]),
            &["--cached"],
        );
        assert_eq!(
            index_state(ours.path()),
            index_state(theirs.path()),
            "{file}"
        );
        // The staged blob is the working file, byte for byte (CRLF kept, no line break added).
        let blob = git_bytes(ours.path(), &["cat-file", "blob", &format!(":{file}")]);
        assert_eq!(blob, read(ours.path(), file), "{file}");
    }
}

#[test]
fn b3_commit_without_staging_leaves_the_index_alone() {
    let t = fixture();
    let d = t.path();
    staging::stage(d, &svec(&["/a.txt"])).unwrap();
    git(d, &["config", "user.name", "Ada"]);
    git(d, &["config", "user.email", "ada@example.org"]);
    let before = git(d, &["diff", "--cached"]);
    let state = index_state(d);
    assert!(!before.is_empty());
    // The default way of committing names files, not the index.
    open(d)
        .unwrap()
        .commit("Change c", &svec(&["c.txt"]), None)
        .unwrap();
    assert_eq!(
        git(d, &["diff", "--cached"]),
        before,
        "git diff --cached is the same before and after"
    );
    // Only the staged file's entry may stay as it was; the committed file is the new HEAD.
    let after = index_state(d);
    assert!(
        after
            .lines()
            .any(|l| state.lines().any(|s| s == l && l.ends_with("a.txt")))
    );
    assert_eq!(git(d, &["show", "HEAD:c.txt"]), "one\ntwo\nthree and four");
    assert_eq!(
        git(d, &["show", "HEAD:a.txt"]),
        numbered(30),
        "the staged file is not in the commit"
    );
}

fn message(e: AppError) -> String {
    match e {
        AppError::Git { message } => message,
        other => panic!("expected a Git error, got {other:?}"),
    }
}

#[test]
fn b5_binary_files_are_refused_for_lines_and_nothing_changes() {
    let t = repo(&[("img.bin", &[0u8, 1, 2, 3, 4, 5, 6, 7][..])]);
    let d = t.path();
    write(d, "img.bin", [0u8, 9, 9, 3, 4, 5, 6, 7]);
    let diff = staging::index_diff(d, "/img.bin", GitPatchSide::Unstaged).unwrap();
    assert!(diff.diff.binary);
    assert!(diff.diff.hunks.is_empty());
    let before = snapshot(d);
    let patch = selection(&diff, "/img.bin", &[(0, None)]);
    for result in [
        staging::stage_patch(d, &patch),
        staging::discard_patch(d, &patch),
    ] {
        let text = message(result.unwrap_err());
        assert!(
            text.contains("not a text file") && text.contains("as a whole"),
            "{text}"
        );
    }
    assert_eq!(snapshot(d), before);
    // As a whole it is fine, like `git add`.
    staging::stage(d, &svec(&["/img.bin"])).unwrap();
    assert!(git(d, &["diff", "--cached", "--stat"]).contains("img.bin"));
}

#[test]
fn b5_stale_choices_are_refused_and_nothing_changes() {
    let t = fixture();
    let d = t.path();
    let diff = staging::index_diff(d, "/a.txt", GitPatchSide::Unstaged).unwrap();
    // The file changes after the view was drawn.
    let mut changed = read(d, "a.txt");
    changed.extend_from_slice(b"one more\n");
    write(d, "a.txt", changed);
    let before = snapshot(d);
    let patch = selection(&diff, "/a.txt", &[(0, None)]);
    for result in [
        staging::stage_patch(d, &patch),
        staging::discard_patch(d, &patch),
    ] {
        let text = message(result.unwrap_err());
        assert!(
            text.contains("changed since you chose these lines") && text.contains("choose again"),
            "{text}"
        );
    }
    assert_eq!(snapshot(d), before);
    assert!(
        git(d, &["for-each-ref", "refs/repotailor"]).is_empty(),
        "a refused discard writes no backup"
    );

    // The index moved under a staged view: also refused.
    let d2 = staging::index_diff(d, "/b.txt", GitPatchSide::Unstaged).unwrap();
    staging::stage(d, &svec(&["/b.txt"])).unwrap();
    let before = snapshot(d);
    let text =
        message(staging::stage_patch(d, &selection(&d2, "/b.txt", &[(0, None)])).unwrap_err());
    assert!(text.contains("changed since"), "{text}");
    assert_eq!(snapshot(d), before);
}
