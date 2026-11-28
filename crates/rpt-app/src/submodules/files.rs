// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Git's own files, read and written in Git's format: configuration files (`.git/config`,
//! `.gitmodules`, `config.worktree`), `.git` files of submodules and linked worktrees, relative
//! paths between them, and the index entries strand D edits (gitlinks, `.gitmodules`).

use std::fs;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

use gix::bstr::{BStr, ByteSlice};
use gix::index::entry::{Flags, Mode, Stage};

use crate::AppError;

pub(crate) type Result<T> = std::result::Result<T, AppError>;

pub(crate) fn failed(what: &str, e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("{what}: {e}"),
    }
}

/// A configuration file in Git's format (missing: empty).
pub(crate) fn read_config(path: &Path) -> Result<gix::config::File> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    gix::config::File::from_bytes_owned(
        &mut bytes.clone(),
        gix::config::file::Metadata::default(),
        Default::default(),
    )
    .map_err(|e| failed(&format!("cannot read {}", path.display()), e))
}

pub(crate) fn get(
    file: &gix::config::File,
    section: &str,
    sub: Option<&str>,
    key: &str,
) -> Option<String> {
    file.string_by(section, sub.map(|s| s.as_bytes().as_bstr()), key)
        .map(|v| v.to_str_lossy().into_owned())
}

pub(crate) fn get_bool(
    file: &gix::config::File,
    section: &str,
    sub: Option<&str>,
    key: &str,
) -> Option<bool> {
    file.boolean_by(section, sub.map(|s| s.as_bytes().as_bstr()), key)
        .ok()
        .flatten()
}

/// Sets `section[.sub].key = value` in the file at `path` (created when missing).
pub(crate) fn set(
    path: &Path,
    section: &str,
    sub: Option<&str>,
    key: &str,
    value: &str,
) -> Result<()> {
    let mut file = read_config(path)?;
    file.set_raw_value_by(
        section,
        sub.map(|s| s.as_bytes().as_bstr()),
        key,
        value.as_bytes().as_bstr(),
    )
    .map_err(|e| failed(&format!("cannot set {section}.{key}"), e))?;
    write_atomic(path, &file.to_bstring())
}

/// Removes the section `section "sub"` from the file at `path` (nothing when absent).
pub(crate) fn remove_section(path: &Path, section: &str, sub: Option<&str>) -> Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let mut file = read_config(path)?;
    let mut any = false;
    while file
        .remove_section(section, sub.map(|s| s.as_bytes().as_bstr()))
        .is_some()
    {
        any = true;
    }
    if any {
        write_atomic(path, &file.to_bstring())?;
    }
    Ok(())
}

/// A temporary file next to `path`, then a rename.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.repotailor-tmp"));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Writes `content` to `path`, or removes the file for `None`.
pub(crate) fn put(path: &Path, content: Option<&str>) -> Result<()> {
    match content {
        Some(c) => write_atomic(path, c.as_bytes()),
        None => match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        },
    }
}

pub(crate) fn read_text(path: &Path) -> Result<Option<String>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(String::from_utf8_lossy(&b).into_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Absolute and without `.`/`..`; symbolic links resolved where the path exists.
pub(crate) fn normal(path: &Path) -> PathBuf {
    if let Ok(c) = fs::canonicalize(path) {
        return crate::worktree::simplify(c);
    }
    // Not there yet: the canonical parent plus the rest.
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if parent != path => normal(parent).join(name),
        _ => path.to_path_buf(),
    }
}

/// `to` relative to the folder `from`, with `/` (as Git writes them in `.git` files and
/// `core.worktree`).
pub(crate) fn relative(from: &Path, to: &Path) -> String {
    let from = normal(from);
    let to = normal(to);
    let a: Vec<Component<'_>> = from.components().collect();
    let b: Vec<Component<'_>> = to.components().collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if common == 0 {
        return to.to_string_lossy().replace('\\', "/");
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in common..a.len() {
        parts.push("..".into());
    }
    for c in &b[common..] {
        parts.push(c.as_os_str().to_string_lossy().into_owned());
    }
    if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    }
}

/// The Git folder a `.git` file points to (relative to the folder holding it), or the `.git`
/// folder itself; `None` when there is neither.
pub(crate) fn git_dir_of(workdir: &Path) -> Option<PathBuf> {
    let dot = workdir.join(".git");
    let md = fs::symlink_metadata(&dot).ok()?;
    if md.is_dir() {
        return Some(dot);
    }
    let text = fs::read_to_string(&dot).ok()?;
    let target = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    let p = Path::new(target);
    Some(normal(&if p.is_absolute() {
        p.to_path_buf()
    } else {
        workdir.join(p)
    }))
}

/// The common Git folder of a Git folder (`commondir` of a linked worktree).
pub(crate) fn common_of(git_dir: &Path) -> PathBuf {
    match fs::read_to_string(git_dir.join("commondir")) {
        Ok(t) => normal(&git_dir.join(t.trim())),
        Err(_) => normal(git_dir),
    }
}

/// Opens the Git folder `git_dir` with gitoxide (no user configuration needed).
pub(crate) fn open_gix(path: &Path) -> Result<gix::Repository> {
    gix::open_opts(path, gix::open::Options::isolated())
        .map_err(|e| failed(&format!("cannot open {}", path.display()), e))
}

/// The commit `HEAD` of the repository at `workdir` points to, if it has one.
pub(crate) fn head_id(workdir: &Path) -> Option<String> {
    let repo = open_gix(workdir).ok()?;
    repo.head_id().ok().map(|id| id.to_string())
}

/// The tree of the commit `commit` in the repository at `path`.
pub(crate) fn tree_of(path: &Path, commit: &str) -> Result<String> {
    let repo = open_gix(path)?;
    let id = gix::ObjectId::from_hex(commit.as_bytes()).map_err(|e| failed("invalid id", e))?;
    let c = repo
        .find_commit(id)
        .map_err(|e| failed(&format!("cannot read the commit {commit}"), e))?;
    Ok(c.tree_id()
        .map_err(|e| failed("cannot read the commit's tree", e))?
        .to_string())
}

/// Stage-0 entries of an index: `(mode, id)` at a repository path (no leading `/`).
pub(crate) fn index_entry(index: &gix::index::State, path: &str) -> Option<(u32, String)> {
    index
        .entry_by_path_and_stage(path.as_bytes().as_bstr(), Stage::Unconflicted)
        .map(|e| (e.mode.bits(), e.id.to_string()))
}

/// Sets the index entries of `entries` (path → `(mode, id)` or removed) in the index of the
/// repository at `workdir`, keeping every other entry and its flags.
pub(crate) fn set_index_entries(
    workdir: &Path,
    entries: &[(String, Option<(u32, String)>)],
) -> Result<()> {
    let repo = open_gix(workdir)?;
    let mut index = repo
        .index_or_empty()
        .map_err(|e| failed("cannot read the index", e))?
        .into_owned_or_cloned();
    for (path, entry) in entries {
        let p: &BStr = path.as_bytes().as_bstr();
        index.remove_entries(|_, ep, _| ep == p);
        if let Some((mode, id)) = entry {
            let id = gix::ObjectId::from_hex(id.as_bytes()).map_err(|e| failed("invalid id", e))?;
            let mode = Mode::from_bits(*mode).ok_or_else(|| AppError::invalid("invalid mode"))?;
            index.dangerously_push_entry(Default::default(), id, Flags::empty(), mode, p);
        }
    }
    index.sort_entries();
    index.remove_tree();
    index
        .write(gix::index::write::Options::default())
        .map_err(|e| failed("cannot write the index", e))
}

/// Writes `bytes` as a blob into the repository at `workdir`.
pub(crate) fn write_blob(workdir: &Path, bytes: &[u8]) -> Result<String> {
    let repo = open_gix(workdir)?;
    Ok(repo
        .write_blob(bytes)
        .map_err(|e| failed("cannot write a blob", e))?
        .to_string())
}

/// Removes everything inside `dir` (the folder itself stays).
pub(crate) fn empty_dir(dir: &Path) -> Result<()> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for e in entries.flatten() {
        let p = e.path();
        let md = fs::symlink_metadata(&p)?;
        if md.is_dir() {
            fs::remove_dir_all(&p)?;
        } else {
            fs::remove_file(&p)?;
        }
    }
    Ok(())
}

/// The file stem used as a worktree or submodule folder name: no path separators.
pub(crate) fn plain_path(path: &str) -> Result<String> {
    let p = path.trim().trim_start_matches('/').trim_end_matches('/');
    if p.is_empty()
        || p.split('/')
            .any(|c| c.is_empty() || c == "." || c == ".." || c == ".git")
        || p.contains('\\')
    {
        return Err(AppError::invalid(format!(
            "{path:?} is not a path in the repository"
        )));
    }
    Ok(p.to_owned())
}
