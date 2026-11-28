// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The undo record of strand D's operations. What they change lives partly outside what the
//! operation log's snapshot holds (the checkout of each submodule, `.git/config`,
//! `config.worktree`, `.git/info/sparse-checkout`, linked worktrees), so each operation keeps a
//! [`Side`] next to the log: the [`Shape`] of exactly what it touches, before and after.
//! Undo sets the shape before (expecting the one after), redo the shape after; anything that
//! changed since makes it stale, and nothing is changed then. Kept as JSON in
//! `.git/repotailor/submodules/<snapshot>.json` (principle 1), keyed by the snapshot the log took
//! before the operation.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tk_git::state::RefValue;

use super::files::{self, Result};
use crate::AppError;

/// A submodule checkout: `head` `None` means nothing is checked out at `path`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Checkout {
    pub path: String,
    pub git_dir: String,
    #[serde(default)]
    pub head: Option<RefValue>,
    /// Its local changes as a snapshot of its own (taken before it was removed).
    #[serde(default)]
    pub snapshot: Option<String>,
}

/// A linked worktree: `head` `None` means it does not exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Linked {
    pub path: String,
    pub name: String,
    #[serde(default)]
    pub head: Option<RefValue>,
    #[serde(default)]
    pub snapshot: Option<String>,
}

/// Exactly what one operation touches.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Shape {
    /// Absolute path → content (`None`: absent).
    #[serde(default)]
    pub files: BTreeMap<String, Option<String>>,
    /// Index entries of the repository (path without `/` → mode and id).
    #[serde(default)]
    pub index: BTreeMap<String, Option<(u32, String)>>,
    #[serde(default)]
    pub checkouts: Vec<Checkout>,
    #[serde(default)]
    pub worktrees: Vec<Linked>,
    /// Refs of the repository (full name → id).
    #[serde(default)]
    pub refs: BTreeMap<String, Option<String>>,
    /// The sparse checkout follows the configuration in `files`.
    #[serde(default)]
    pub sparse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Side {
    pub before: Shape,
    pub after: Shape,
}

/// What a shape says, without the snapshots (they are how to get there, not where).
fn comparable(s: &Shape) -> Shape {
    let mut s = s.clone();
    for c in &mut s.checkouts {
        c.snapshot = None;
    }
    for w in &mut s.worktrees {
        w.snapshot = None;
    }
    s
}

pub(crate) fn head_of_git_dir(git_dir: &Path) -> Option<RefValue> {
    let text = fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let text = text.trim();
    Some(match text.strip_prefix("ref:") {
        Some(r) => RefValue::Symbolic(r.trim().to_owned()),
        None => RefValue::Id(text.to_owned()),
    })
}

/// The submodule at `path` has a checkout (a Git folder with `HEAD`).
fn checkout_head(path: &Path) -> Option<RefValue> {
    let git_dir = files::git_dir_of(path)?;
    head_of_git_dir(&git_dir)
}

/// The shape of the same things now.
pub(crate) fn measure(worktree: &Path, keys: &Shape) -> Result<Shape> {
    let mut out = Shape {
        sparse: keys.sparse,
        ..Shape::default()
    };
    for path in keys.files.keys() {
        out.files
            .insert(path.clone(), files::read_text(Path::new(path))?);
    }
    if !keys.index.is_empty() {
        let repo = files::open_gix(worktree)?;
        let index = repo
            .index_or_empty()
            .map_err(|e| files::failed("cannot read the index", e))?;
        for path in keys.index.keys() {
            out.index
                .insert(path.clone(), files::index_entry(&index, path));
        }
    }
    for c in &keys.checkouts {
        out.checkouts.push(Checkout {
            head: checkout_head(Path::new(&c.path)),
            ..c.clone()
        });
    }
    for w in &keys.worktrees {
        let admin = super::worktrees::admin_dir(worktree, &w.name)?;
        out.worktrees.push(Linked {
            head: admin.as_deref().and_then(head_of_git_dir),
            ..w.clone()
        });
    }
    if !keys.refs.is_empty() {
        let repo = files::open_gix(worktree)?;
        for name in keys.refs.keys() {
            let id = repo
                .try_find_reference(name.as_str())
                .ok()
                .flatten()
                .and_then(|mut r| r.peel_to_id().ok().map(|id| id.to_string()));
            out.refs.insert(name.clone(), id);
        }
    }
    Ok(out)
}

/// Where the side record of the operation whose snapshot before is `snapshot` lives.
fn record_path(worktree: &Path, snapshot: &str) -> Result<PathBuf> {
    let repo = crate::git::open(worktree)?;
    let key = snapshot
        .strip_prefix(crate::oplog::SNAPSHOT_PREFIX)
        .unwrap_or(snapshot)
        .replace(['/', '\\'], "-");
    Ok(repo
        .own_dir()
        .join("submodules")
        .join(format!("{key}.json")))
}

pub(crate) fn save(worktree: &Path, snapshot: &str, side: &Side) -> Result<()> {
    let text = serde_json::to_string_pretty(side).map_err(|e| files::failed("cannot write", e))?;
    files::write_atomic(&record_path(worktree, snapshot)?, text.as_bytes())
}

pub(crate) fn load(worktree: &Path, snapshot: &str) -> Result<Option<Side>> {
    match files::read_text(&record_path(worktree, snapshot)?)? {
        Some(t) => serde_json::from_str(&t)
            .map(Some)
            .map_err(|e| AppError::invalid(format!("the undo record is damaged: {e}"))),
        None => Ok(None),
    }
}

/// Why setting `target` from `expected` would lose work, in plain words; `None`: it can.
pub(crate) fn stale(worktree: &Path, target: &Shape, expected: &Shape) -> Result<Option<String>> {
    let now = measure(worktree, expected)?;
    let (a, b) = (comparable(&now), comparable(expected));
    let mut what: Vec<String> = Vec::new();
    for (p, v) in &b.files {
        if a.files.get(p) != Some(v) {
            what.push(short(p));
        }
    }
    for (p, v) in &b.index {
        if a.index.get(p) != Some(v) {
            what.push(format!("/{p}"));
        }
    }
    for (x, y) in a.checkouts.iter().zip(&b.checkouts) {
        if x.head != y.head {
            what.push(short(&x.path));
        }
    }
    for (x, y) in a.worktrees.iter().zip(&b.worktrees) {
        if x.head != y.head {
            what.push(format!("the worktree {}", x.name));
        }
    }
    for (n, v) in &b.refs {
        if a.refs.get(n) != Some(v) {
            what.push(n.trim_start_matches("refs/heads/").to_owned());
        }
    }
    // A checkout or a worktree that goes away (or moves) must have no local changes.
    for (now, want) in now.checkouts.iter().zip(&target.checkouts) {
        if now.head.is_some()
            && now.head != want.head
            && super::modules::dirty(Path::new(&now.path))?
        {
            what.push(format!("{} (local changes)", short(&now.path)));
        }
    }
    for (now, want) in now.worktrees.iter().zip(&target.worktrees) {
        if now.head.is_some() && want.head.is_none() && super::modules::dirty(Path::new(&now.path))?
        {
            what.push(format!("the worktree {} (local changes)", now.name));
        }
    }
    what.dedup();
    Ok((!what.is_empty()).then(|| {
        format!(
            "{} changed since, so undoing would lose newer work.",
            what.join(", ")
        )
    }))
}

fn short(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// Sets `target`, expecting the repository to be as `expected` says (checked first: refused
/// with nothing changed).
pub(crate) fn apply(worktree: &Path, target: &Shape, expected: &Shape) -> Result<()> {
    if let Some(why) = stale(worktree, target, expected)? {
        return Err(AppError::Git { message: why });
    }
    let now = measure(worktree, expected)?;
    // The sparse checkout first: it refuses local changes in the way before anything changed.
    if target.sparse {
        super::sparse::reapply_from(worktree, &target.files)?;
    }
    // Worktrees that go away.
    for (n, t) in now.worktrees.iter().zip(&target.worktrees) {
        if n.head.is_some() && t.head.is_none() {
            super::worktrees::delete(worktree, &n.name, Path::new(&n.path))?;
        }
    }
    if !target.refs.is_empty() {
        let repo = files::open_gix(worktree)?;
        for (name, id) in &target.refs {
            set_ref(&repo, name, id.as_deref())?;
        }
    }
    for (p, content) in &target.files {
        files::put(Path::new(p), content.as_deref())?;
    }
    if !target.index.is_empty() {
        let entries: Vec<_> = target
            .index
            .iter()
            .map(|(p, e)| (p.clone(), e.clone()))
            .collect();
        files::set_index_entries(worktree, &entries)?;
    }
    // Checkouts that go away, deepest first; then the others, outermost first.
    for (n, t) in now.checkouts.iter().zip(&target.checkouts).rev() {
        if n.head.is_some() && t.head.is_none() {
            super::checkout::unpopulate(Path::new(&n.path))?;
            let rel = Path::new(&n.path)
                .strip_prefix(files::normal(worktree))
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            if target.index.get(&rel).is_some_and(Option::is_none) {
                let _ = fs::remove_dir(&n.path);
            }
        }
    }
    for (n, t) in now.checkouts.iter().zip(&target.checkouts) {
        if let Some(head) = &t.head
            && n.head.as_ref() != Some(head)
        {
            super::checkout::set_head(Path::new(&t.path), Path::new(&t.git_dir), head)?;
        }
        if t.head.is_some()
            && let Some(snap) = &t.snapshot
        {
            restore_snapshot(Path::new(&t.path), snap)?;
        }
    }
    // Worktrees that come back.
    for (n, t) in now.worktrees.iter().zip(&target.worktrees) {
        if n.head.is_none()
            && let Some(head) = &t.head
        {
            super::worktrees::create(worktree, &t.name, Path::new(&t.path), head)?;
            if let Some(snap) = &t.snapshot {
                restore_snapshot(Path::new(&t.path), snap)?;
            }
        }
    }
    Ok(())
}

/// Brings the local changes of the snapshot `snap` (a ref of the repository at `path`) back.
fn restore_snapshot(path: &Path, snap: &str) -> Result<()> {
    let repo = crate::git::open(path)?;
    if repo.rev_parse(snap).is_err() {
        return Ok(());
    }
    let now = crate::timemachine::write_snapshot(
        &repo,
        path,
        crate::timemachine::SnapshotReason::BeforeAction,
        None,
        crate::timemachine::unix_now(),
    )?;
    crate::timemachine::restore_state(path, snap, &now.reference)?;
    Ok(())
}

pub(crate) fn set_ref(repo: &gix::Repository, name: &str, id: Option<&str>) -> Result<()> {
    use gix::refs::transaction::{Change, LogChange, PreviousValue, RefEdit, RefLog};
    let full: gix::refs::FullName = name
        .try_into()
        .map_err(|_| AppError::invalid(format!("invalid ref {name}")))?;
    let change = match id {
        Some(id) => Change::Update {
            log: LogChange {
                mode: RefLog::AndReference,
                force_create_reflog: false,
                message: "repotailor: undo".into(),
            },
            expected: PreviousValue::Any,
            new: gix::refs::Target::Object(
                gix::ObjectId::from_hex(id.as_bytes())
                    .map_err(|e| files::failed("invalid id", e))?,
            ),
        },
        None => {
            if repo.try_find_reference(name).ok().flatten().is_none() {
                return Ok(());
            }
            Change::Delete {
                expected: PreviousValue::Any,
                log: RefLog::AndReference,
            }
        }
    };
    // The reflog needs a committer; an isolated repository has none (RepoTailor's fallback).
    let mut repo = repo.clone();
    if repo.committer().is_none() {
        let mut cfg = repo.config_snapshot_mut();
        cfg.set_raw_value(gix::config::tree::Committer::NAME, "RepoTailor")
            .map_err(|e| files::failed("cannot set the committer", e))?;
        cfg.set_raw_value(gix::config::tree::Committer::EMAIL, "repotailor@localhost")
            .map_err(|e| files::failed("cannot set the committer", e))?;
    }
    repo.edit_reference(RefEdit {
        change,
        name: full,
        deref: false,
    })
    .map_err(|e| files::failed(&format!("cannot update {name}"), e))?;
    Ok(())
}
