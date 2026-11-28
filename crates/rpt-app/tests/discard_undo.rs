// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, gate point B-4: discarding a hunk or some lines writes a backup point first, and
//! "Restore" brings the bytes back. The result of a discard equals `git apply -R` (real `git` is
//! the comparison only).

mod staging_support;

use rpt_app::AppError;
use rpt_app::git::types::index::GitPatchSide;
use rpt_app::staging;
use staging_support::*;

fn fixture() -> tempfile::TempDir {
    let t = repo(&[("a.txt", numbered(30).as_bytes()), ("keep.txt", b"keep\n")]);
    let a = numbered(30)
        .replace("line 2\n", "line 2 changed\n")
        .replace("line 15\n", "line 15 changed\n")
        .replace("line 29\n", "line 29 changed\n");
    write(t.path(), "a.txt", a);
    t
}

fn backups(dir: &std::path::Path) -> Vec<String> {
    git(
        dir,
        &[
            "for-each-ref",
            "--format=%(refname)",
            "refs/repotailor/backup",
        ],
    )
    .lines()
    .map(str::to_owned)
    .collect()
}

#[test]
fn b4_discarding_a_hunk_keeps_a_copy_and_restore_brings_the_bytes_back() {
    let ours = fixture();
    let theirs = copy_of(ours.path());
    let d = ours.path();
    let original = read(d, "a.txt");
    let diff = staging::index_diff(d, "/a.txt", GitPatchSide::Unstaged).unwrap();
    assert_eq!(diff.diff.hunks.len(), 3);

    staging::discard_patch(d, &selection(&diff, "/a.txt", &[(1, None)])).unwrap();

    // The same file `git apply -R` makes (the hunk taken out of the working tree).
    let (header, hunks) = git_hunks(theirs.path(), "a.txt", false);
    git_apply(theirs.path(), &format!("{header}{}", hunks[1]), &["-R"]);
    assert_eq!(read(d, "a.txt"), read(theirs.path(), "a.txt"));
    assert_ne!(read(d, "a.txt"), original);
    assert_eq!(read(d, "keep.txt"), b"keep\n");

    // A backup point exists and holds the file as it was.
    let refs = backups(d);
    assert_eq!(refs.len(), 1, "{refs:?}");
    assert!(refs[0].starts_with("refs/repotailor/backup/") && refs[0].contains("/discard"));
    assert_eq!(
        git_bytes(d, &["show", &format!("{}:a.txt", refs[0])]),
        original
    );
    // The index and HEAD are not touched.
    assert_eq!(git(d, &["diff", "--cached"]), "");
    assert_eq!(git(d, &["log", "--format=%s"]), "init\n");

    // Restore: the bytes are back.
    staging::restore_discard(d, "/a.txt").unwrap();
    assert_eq!(read(d, "a.txt"), original);
    assert_eq!(git(d, &["diff", "--cached"]), "");
}

#[test]
fn b4_discarding_some_lines_can_be_restored_too() {
    let t = fixture();
    let d = t.path();
    let original = read(d, "a.txt");
    let diff = staging::index_diff(d, "/a.txt", GitPatchSide::Unstaged).unwrap();
    let changed: Vec<u32> = diff.diff.hunks[0]
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind != tk_git_types::DiffLineKind::Context)
        .map(|(i, _)| i as u32)
        .collect();
    // Only the removal of the pair: the line comes back as it was in the index, the addition stays
    // unless chosen. Choose both: the whole change of line 2 goes.
    staging::discard_patch(d, &selection(&diff, "/a.txt", &[(0, Some(changed))])).unwrap();
    let now = String::from_utf8(read(d, "a.txt")).unwrap();
    assert!(now.contains("line 2\n") && !now.contains("line 2 changed"));
    assert!(now.contains("line 15 changed"), "the other hunks stay");
    staging::restore_discard(d, "a.txt").unwrap();
    assert_eq!(read(d, "a.txt"), original);
}

#[test]
fn b4_restore_keeps_what_was_typed_since_and_each_discard_has_its_own_point() {
    let t = fixture();
    let d = t.path();
    let original = read(d, "a.txt");
    let diff = staging::index_diff(d, "/a.txt", GitPatchSide::Unstaged).unwrap();
    staging::discard_patch(d, &selection(&diff, "/a.txt", &[(0, None)])).unwrap();
    let diff = staging::index_diff(d, "/a.txt", GitPatchSide::Unstaged).unwrap();
    staging::discard_patch(d, &selection(&diff, "/a.txt", &[(0, None)])).unwrap();
    assert_eq!(
        backups(d).len(),
        2,
        "two discards in the same second get two points"
    );

    // More typing, then restore: the typing is not lost, it is kept under a backup too.
    let typed = {
        let mut b = read(d, "a.txt");
        b.extend_from_slice(b"typed after the discard\n");
        b
    };
    write(d, "a.txt", &typed);
    staging::restore_discard(d, "a.txt").unwrap();
    let restored = read(d, "a.txt");
    assert!(
        String::from_utf8(restored.clone())
            .unwrap()
            .contains("line 15 changed")
    );
    assert!(
        backups(d)
            .iter()
            .any(|r| { git_bytes(d, &["show", &format!("{r}:a.txt")]) == typed }),
        "the file as it was before the restore is kept"
    );
    assert_ne!(restored, original, "only the last discard came back");
}

#[test]
fn b4_restore_without_a_saved_copy_says_so() {
    let t = fixture();
    let err = staging::restore_discard(t.path(), "/a.txt").unwrap_err();
    assert!(matches!(err, AppError::NotFound { .. }), "{err:?}");
    assert!(err.to_string().contains("no saved copy"));
}
