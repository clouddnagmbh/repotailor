// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Finding the working tree that contains a folder, for opening it as a tab.
//!
//! Interim until tailor-kit is in (strand K4): then `tk-git` answers this with gitoxide's
//! discovery, which also knows `GIT_DIR`, `safe.directory` and ceiling directories. Until then
//! the rule is the plain one `git` follows without configuration: the nearest ancestor with a
//! `.git` entry is the working tree; a `.git` *file* marks a linked worktree or a submodule.

use std::path::{Component, Path, PathBuf, Prefix};

use crate::{AppError, RepoTab};

/// The working tree that contains `path` (the folder itself or an ancestor), as a tab.
/// `home` shortens the shown location to `~/…`.
pub fn find_worktree(path: &Path, home: Option<&Path>) -> Result<RepoTab, AppError> {
    let start = std::fs::canonicalize(path)
        .map_err(|e| AppError::not_found(format!("{}: {e}", path.display())))?;
    let start = simplify(start);
    for dir in start.ancestors() {
        let dot_git = dir.join(".git");
        let Ok(meta) = std::fs::symlink_metadata(&dot_git) else {
            continue;
        };
        let linked = meta.is_file();
        if !linked && !meta.is_dir() {
            continue;
        }
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| dir.display().to_string());
        return Ok(RepoTab {
            id: dir.display().to_string(),
            name,
            location: shorten(dir, home),
            linked,
        });
    }
    Err(AppError::not_found(format!(
        "{} is not inside a Git working tree",
        path.display()
    )))
}

/// Windows: `canonicalize` returns verbatim paths (`\\?\C:\…`); a plain drive path is what the
/// user sees and what `git` prints. Other verbatim forms (network shares) stay as they are.
pub(crate) fn simplify(path: PathBuf) -> PathBuf {
    let mut components = path.components();
    if let Some(Component::Prefix(p)) = components.next()
        && let Prefix::VerbatimDisk(drive) = p.kind()
    {
        let mut plain = PathBuf::from(format!("{}:\\", drive as char));
        plain.extend(components.filter(|c| !matches!(c, Component::RootDir)));
        return plain;
    }
    path
}

fn shorten(dir: &Path, home: Option<&Path>) -> String {
    match home.and_then(|h| dir.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => dir.display().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// Runs real `git` (the comparison tool in tests; the app never needs it).
    fn git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("git is installed");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn repo() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = simplify(std::fs::canonicalize(tmp.path()).unwrap()).join("app");
        std::fs::create_dir_all(root.join("src/deep")).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(
            &root,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.org",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "init",
            ],
        );
        (tmp, root)
    }

    #[test]
    fn the_working_tree_is_found_from_itself_and_from_a_subfolder() {
        let (_tmp, root) = repo();
        for start in [root.clone(), root.join("src/deep")] {
            let tab = find_worktree(&start, None).unwrap();
            assert_eq!(tab.id, root.display().to_string());
            assert_eq!(tab.name, "app");
            assert!(!tab.linked);
        }
    }

    #[test]
    fn a_linked_worktree_is_its_own_tab() {
        let (_tmp, root) = repo();
        let wt = root.parent().unwrap().join("app-review");
        git(
            &root,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "review",
                wt.to_str().unwrap(),
            ],
        );
        let tab = find_worktree(&wt, None).unwrap();
        assert_eq!(tab.id, wt.display().to_string());
        assert_eq!(tab.name, "app-review");
        assert!(tab.linked);
    }

    #[test]
    fn a_folder_outside_git_or_missing_is_not_found() {
        let tmp = tempfile::tempdir().unwrap();
        let plain = tmp.path().join("plain");
        std::fs::create_dir(&plain).unwrap();
        // The temp folder itself may sit inside a repository on a developer machine; only
        // assert when it does not.
        if find_worktree(tmp.path(), None).is_err() {
            assert!(matches!(
                find_worktree(&plain, None),
                Err(AppError::NotFound { .. })
            ));
        }
        assert!(matches!(
            find_worktree(&tmp.path().join("gone"), None),
            Err(AppError::NotFound { .. })
        ));
    }

    #[test]
    fn the_location_is_shortened_to_home() {
        let (_tmp, root) = repo();
        let home = root.parent().unwrap();
        let tab = find_worktree(&root, Some(home)).unwrap();
        assert_eq!(tab.location, format!("~{}app", std::path::MAIN_SEPARATOR));
        assert_eq!(shorten(home, Some(home)), "~");
    }

    #[test]
    fn verbatim_windows_paths_become_plain_drive_paths() {
        if cfg!(windows) {
            assert_eq!(
                simplify(PathBuf::from(r"\\?\C:\src\app")),
                PathBuf::from(r"C:\src\app")
            );
        }
        assert_eq!(
            simplify(PathBuf::from("/src/app")),
            PathBuf::from("/src/app")
        );
    }
}
