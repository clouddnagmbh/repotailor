// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Submodules, sparse checkout and linked worktrees (wave 3, strand D; interface).
//!
//! Everything is Git's own format (principle 1): `.gitmodules`, gitlinks in the index,
//! `.git/modules/<name>` for the submodules' repositories, `.git/info/sparse-checkout` with
//! `core.sparseCheckout`/`core.sparseCheckoutCone`, `.git/worktrees/<name>`. Results equal those
//! of `git submodule update --init --recursive`, `git sparse-checkout set --cone` and
//! `git worktree add/remove` (compared in the tests). Every change is one operation with a
//! snapshot before it; a submodule or worktree with local changes in the way is never
//! overwritten. A submodule opens as a tab of its own (`tabs_open` on its path).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tk_git::state::RefValue;
use tk_git_types::actions::GitAction;

use crate::AppError;
use crate::oplog::{Operation, OperationResult};
use crate::sync::Writer;
use crate::workspace::WorktreeInfo;

mod checkout;
mod files;
mod modules;
mod side;
mod sparse;
mod worktrees;

type Res<T> = std::result::Result<T, AppError>;
use modules::Super;
use side::{Checkout, Linked, Shape, Side};

/// The operation-log tags.
pub const ACTION_UPDATE: &str = "submodule-update";
pub const ACTION_ADD: &str = "submodule-add";
pub const ACTION_REMOVE: &str = "submodule-remove";
pub const ACTION_SPARSE: &str = "sparse-set";
pub const ACTION_WORKTREE_ADD: &str = "worktree-add";
pub const ACTION_WORKTREE_REMOVE: &str = "worktree-remove";
/// Committing new submodule pointers (taken back through the kit's journal like any commit).
pub const ACTION_COMMIT: &str = "submodule-commit";

/// The operations taken back through their own undo record (`side`), not the kit's journal.
pub const ACTIONS: [&str; 6] = [
    ACTION_UPDATE,
    ACTION_ADD,
    ACTION_REMOVE,
    ACTION_SPARSE,
    ACTION_WORKTREE_ADD,
    ACTION_WORKTREE_REMOVE,
];

/// A submodule's state, as `git submodule status` and `git status` show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SubmoduleState {
    /// In `.gitmodules`, not cloned or not checked out (`-`).
    Uninitialized,
    /// Checked out at the recorded commit, no local changes.
    Current,
    /// Checked out at another commit (`+`): new commits or behind.
    OtherCommit,
    /// Local changes in its working tree.
    Modified,
    /// A merge conflict on the gitlink (`U`).
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmoduleInfo {
    pub name: String,
    /// Repository-relative, leading `/`.
    pub path: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The commit the parent records (index); `None`: not in the index yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded: Option<String>,
    /// The commit checked out in the submodule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_out: Option<String>,
    pub state: SubmoduleState,
    /// Submodules inside it (recursive).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nested: Vec<SubmoduleInfo>,
}

/// `git submodule update [--init] [--recursive] [-- <paths>]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmoduleUpdate {
    /// Repository-relative, leading `/`; empty: all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    #[serde(default)]
    pub init: bool,
    #[serde(default)]
    pub recursive: bool,
}

/// `git submodule add [-b <branch>] <url> <path>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmoduleAdd {
    pub url: String,
    /// Repository-relative, leading `/`.
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// The sparse checkout of the working tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SparseCheckout {
    pub enabled: bool,
    /// Cone mode (folders); non-cone patterns are shown, not edited.
    pub cone: bool,
    /// Cone: folders (repository-relative, no leading `/`), as `git sparse-checkout list`.
    pub patterns: Vec<String>,
}

/// `git worktree add [-b <new>] <path> [<branch>]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeAdd {
    /// Absolute folder of the new worktree.
    pub path: String,
    /// The branch to check out there (an existing one), or the start of `new_branch`.
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_branch: Option<String>,
}

/// What the app, the CLI and the MCP server call (strand D).
pub trait SubmoduleService: Send + Sync {
    fn list(&self, worktree: &Path) -> Result<Vec<SubmoduleInfo>, AppError>;
    fn update(
        &self,
        worktree: &Path,
        update: &SubmoduleUpdate,
    ) -> Result<OperationResult, AppError>;
    fn add(&self, worktree: &Path, add: &SubmoduleAdd) -> Result<OperationResult, AppError>;
    /// `git submodule deinit` plus `git rm`; its working tree is kept as a snapshot first.
    fn remove(&self, worktree: &Path, path: &str) -> Result<OperationResult, AppError>;
    fn sparse(&self, worktree: &Path) -> Result<SparseCheckout, AppError>;
    fn set_sparse(
        &self,
        worktree: &Path,
        sparse: &SparseCheckout,
    ) -> Result<OperationResult, AppError>;
    fn add_worktree(&self, worktree: &Path, add: &WorktreeAdd) -> Result<WorktreeInfo, AppError>;
    /// Its local changes are kept as a snapshot first; `force` removes one with changes.
    fn remove_worktree(
        &self,
        worktree: &Path,
        name: &str,
        force: bool,
    ) -> Result<Vec<WorktreeInfo>, AppError>;
}

// ---- the service (strand D) -------------------------------------------------------------------

/// The submodules of the repository at `worktree`, recursively, as `git submodule status
/// --recursive` lists them (nested ones inside their parent).
pub fn list(worktree: &Path) -> Res<Vec<SubmoduleInfo>> {
    modules::infos(&Super::of(worktree)?)
}

/// Strand D: `credentials` gives the HTTPS credentials of every clone and fetch (the app: the
/// keychain; SSH goes through the connector of the profile, `crate::ssh`).
pub struct GitSubmodules {
    pub credentials: fn() -> Box<dyn tk_git::CredentialSource>,
}

impl Default for GitSubmodules {
    fn default() -> Self {
        Self {
            credentials: || Box::new(tk_git::NoCredentials),
        }
    }
}

/// What an operation of strand D touches, measured as it goes (before each change).
struct Tracker<'w> {
    worktree: &'w Path,
    before: Shape,
}

impl<'w> Tracker<'w> {
    fn new(worktree: &'w Path) -> Self {
        Self {
            worktree,
            before: Shape::default(),
        }
    }

    fn add(&mut self, item: Shape) -> Res<()> {
        let m = side::measure(self.worktree, &item)?;
        for (k, v) in m.files {
            self.before.files.entry(k).or_insert(v);
        }
        for (k, v) in m.index {
            self.before.index.entry(k).or_insert(v);
        }
        for c in m.checkouts {
            if !self.before.checkouts.iter().any(|x| x.path == c.path) {
                self.before.checkouts.push(c);
            }
        }
        for w in m.worktrees {
            if !self.before.worktrees.iter().any(|x| x.name == w.name) {
                self.before.worktrees.push(w);
            }
        }
        for (k, v) in m.refs {
            self.before.refs.entry(k).or_insert(v);
        }
        self.before.sparse |= item.sparse;
        Ok(())
    }

    fn file(&mut self, path: &Path) -> Res<()> {
        let mut s = Shape::default();
        s.files
            .insert(files::normal(path).to_string_lossy().into_owned(), None);
        self.add(s)
    }

    fn index(&mut self, path: &str) -> Res<()> {
        let mut s = Shape::default();
        s.index.insert(path.to_owned(), None);
        self.add(s)
    }

    fn checkout(&mut self, path: &Path, git_dir: &Path) -> Res<()> {
        self.add(Shape {
            checkouts: vec![Checkout {
                path: files::normal(path).to_string_lossy().into_owned(),
                git_dir: files::normal(git_dir).to_string_lossy().into_owned(),
                head: None,
                snapshot: None,
            }],
            ..Shape::default()
        })
    }

    fn linked(&mut self, name: &str, path: &Path) -> Res<()> {
        self.add(Shape {
            worktrees: vec![Linked {
                path: files::normal(path).to_string_lossy().into_owned(),
                name: name.to_owned(),
                head: None,
                snapshot: None,
            }],
            ..Shape::default()
        })
    }

    fn reference(&mut self, name: &str) -> Res<()> {
        let mut s = Shape::default();
        s.refs.insert(name.to_owned(), None);
        self.add(s)
    }
}

/// Runs `run` as the operation `action` (snapshot before, log entry) and keeps its undo record.
fn operation<T>(
    worktree: &Path,
    action: &str,
    summary: &str,
    run: impl FnOnce(&mut Tracker<'_>) -> Res<T>,
    done: impl FnOnce(&T) -> String,
) -> Res<(T, Operation)> {
    if crate::undo::operation_log().is_none() {
        return Err(AppError::unsupported(
            "There is no operation log, so this could not be undone; nothing was changed.",
        ));
    }
    let (value, op) = crate::undo::record(
        worktree,
        action,
        summary,
        None,
        |rec| {
            let mut t = Tracker::new(worktree);
            let value = run(&mut t)?;
            let after = side::measure(worktree, &t.before)?;
            if let Some(snap) = rec.snapshot() {
                side::save(
                    worktree,
                    snap,
                    &Side {
                        before: t.before,
                        after,
                    },
                )?;
            }
            rec.step(None)?;
            Ok(value)
        },
        done,
    )?;
    let op = op.ok_or_else(|| AppError::Git {
        message: "the operation was not logged".into(),
    })?;
    Ok((value, op))
}

fn result(message: String, operation: Operation) -> OperationResult {
    OperationResult {
        message,
        operation,
        reload: true,
        outcome: None,
    }
}

fn rel_path(path: &str) -> Res<String> {
    files::plain_path(path)
}

/// Every submodule of `sup` that would move and has local changes (with its nested ones when
/// `recursive`), shown paths.
fn blocked(
    sup: &Super,
    wanted: &[String],
    recursive: bool,
    moving_above: bool,
) -> Res<Vec<String>> {
    let mut out = Vec::new();
    for m in modules::modules(sup)? {
        if !wanted.is_empty() && !wanted.contains(&m.path) {
            continue;
        }
        if m.conflict || !modules::populated(sup, &m) {
            continue;
        }
        let path = sup.workdir.join(&m.path);
        let moving = moving_above || files::head_id(&path) != m.recorded;
        if moving && modules::dirty(&path)? {
            out.push(sup.shown(&m.path));
        }
        if recursive {
            out.extend(blocked(&nested_of(sup, &m), &[], true, moving)?);
        }
    }
    Ok(out)
}

/// The submodule `m` of `sup` as a repository with submodules of its own.
fn nested_of(sup: &Super, m: &modules::Module) -> Super {
    let path = sup.workdir.join(&m.path);
    let mut n = sup.nested(m);
    if let Some(d) = files::git_dir_of(&path) {
        n.common = files::common_of(&d);
    }
    n
}

fn update_in(
    sup: &Super,
    wanted: &[String],
    update: &SubmoduleUpdate,
    creds: &dyn tk_git::CredentialSource,
    t: &mut Tracker<'_>,
    count: &mut usize,
) -> Res<()> {
    for m in modules::modules(sup)? {
        if !wanted.is_empty() && !wanted.contains(&m.path) {
            continue;
        }
        let Some(recorded) = m.recorded.clone() else {
            continue;
        };
        if !modules::is_active(sup, &m)? {
            if !update.init {
                continue;
            }
            let url = modules::resolve_url(sup, &m.url)?;
            if url.is_empty() {
                return Err(AppError::invalid(format!(
                    "{} has no URL in .gitmodules",
                    sup.shown(&m.path)
                )));
            }
            let config = sup.config_path();
            if config.exists() {
                t.file(&config)?;
            }
            files::set(&config, "submodule", Some(&m.name), "active", "true")?;
            files::set(&config, "submodule", Some(&m.name), "url", &url)?;
        }
        let path = sup.workdir.join(&m.path);
        let populated = modules::populated(sup, &m);
        let git_dir = match files::git_dir_of(&path) {
            Some(d) if populated => d,
            _ => sup.module_dir(&m.name),
        };
        t.checkout(&path, &git_dir)?;
        if !git_dir.join("HEAD").is_file() {
            let config = files::read_config(&sup.config_path())?;
            let url = files::get(&config, "submodule", Some(&m.name), "url")
                .map_or_else(|| modules::resolve_url(sup, &m.url), Ok)?;
            checkout::clone_into(&url, &git_dir, creds)?;
        }
        if !populated || files::head_id(&path).as_deref() != Some(recorded.as_str()) {
            checkout::link(&path, &git_dir)?;
            checkout::fetch_for(&path, &recorded, creds)?;
            checkout::set_head(&path, &git_dir, &RefValue::Id(recorded.clone()))?;
            *count += 1;
        }
        if update.recursive {
            update_in(&nested_of(sup, &m), &[], update, creds, t, count)?;
        }
    }
    Ok(())
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

impl SubmoduleService for GitSubmodules {
    fn list(&self, worktree: &Path) -> Res<Vec<SubmoduleInfo>> {
        list(worktree)
    }

    fn update(&self, worktree: &Path, update: &SubmoduleUpdate) -> Res<OperationResult> {
        let top = Super::of(worktree)?;
        let wanted = update
            .paths
            .iter()
            .map(|p| rel_path(p))
            .collect::<Res<Vec<_>>>()?;
        let known = modules::modules(&top)?;
        if let Some(missing) = wanted.iter().find(|w| !known.iter().any(|m| &m.path == *w)) {
            return Err(AppError::not_found(format!("/{missing} is no submodule")));
        }
        let stuck = blocked(&top, &wanted, update.recursive, false)?;
        if !stuck.is_empty() {
            return Err(AppError::invalid(format!(
                "Local changes in {} would be overwritten. Commit or discard them in the submodule first.",
                stuck.join(", ")
            )));
        }
        let summary = if update.init {
            "Initialize and update the submodules"
        } else {
            "Update the submodules"
        };
        let creds_box = (self.credentials)();
        let creds: &dyn tk_git::CredentialSource = creds_box.as_ref();
        let (count, op) = operation(
            worktree,
            ACTION_UPDATE,
            summary,
            |t| {
                let mut count = 0;
                update_in(&top, &wanted, update, creds, t, &mut count)?;
                Ok(count)
            },
            |n| {
                if *n == 0 {
                    "The submodules were already up to date".into()
                } else {
                    format!("Checked out {}", plural(*n, "submodule"))
                }
            },
        )?;
        let message = op.summary.clone();
        let _ = count;
        Ok(result(message, op))
    }

    fn add(&self, worktree: &Path, add: &SubmoduleAdd) -> Res<OperationResult> {
        let top = Super::of(worktree)?;
        let path = rel_path(&add.path)?;
        let raw = add.url.trim();
        if raw.is_empty() {
            return Err(AppError::invalid("Enter the address of the repository."));
        }
        {
            let repo = files::open_gix(worktree)?;
            let index = repo
                .index_or_empty()
                .map_err(|e| files::failed("cannot read the index", e))?;
            let below = format!("{path}/");
            if index.entries().iter().any(|e| {
                let p = e.path(&index);
                p == path.as_bytes() || p.starts_with(below.as_bytes())
            }) {
                return Err(AppError::invalid(format!(
                    "/{path} is already in the repository"
                )));
            }
        }
        let dir = top.workdir.join(&path);
        if dir.exists()
            && std::fs::read_dir(&dir)
                .map(|mut d| d.next().is_some())
                .unwrap_or(true)
        {
            return Err(AppError::invalid(format!(
                "/{path} exists and is not empty"
            )));
        }
        let name = path.clone();
        let url = modules::resolve_url(&top, raw)?;
        let git_dir = top.module_dir(&name);
        if git_dir.join("HEAD").is_file() {
            let config = files::read_config(&git_dir.join("config"))?;
            if files::get(&config, "remote", Some("origin"), "url").as_deref() != Some(url.as_str())
            {
                return Err(AppError::invalid(format!(
                    "A submodule repository named {name} exists already for another address."
                )));
            }
        }
        let creds_box = (self.credentials)();
        let creds: &dyn tk_git::CredentialSource = creds_box.as_ref();
        let (_, op) = operation(
            worktree,
            ACTION_ADD,
            &format!("Add the submodule /{path}"),
            |t| {
                t.file(&top.gitmodules_path())?;
                t.file(&top.config_path())?;
                t.index(".gitmodules")?;
                t.index(&path)?;
                t.checkout(&dir, &git_dir)?;
                if !git_dir.join("HEAD").is_file() {
                    checkout::clone_into(&url, &git_dir, creds)?;
                }
                checkout::link(&dir, &git_dir)?;
                let head = match &add.branch {
                    Some(b) if !b.trim().is_empty() => {
                        let b = b.trim();
                        let full = format!("refs/heads/{b}");
                        let sub = files::open_gix(&git_dir)?;
                        if sub
                            .try_find_reference(full.as_str())
                            .ok()
                            .flatten()
                            .is_none()
                        {
                            let id = sub
                                .try_find_reference(format!("refs/remotes/origin/{b}").as_str())
                                .ok()
                                .flatten()
                                .and_then(|mut r| r.peel_to_id().ok().map(|i| i.to_string()))
                                .ok_or_else(|| {
                                    AppError::not_found(format!(
                                        "The repository has no branch {b}."
                                    ))
                                })?;
                            side::set_ref(&sub, &full, Some(&id))?;
                            let cfg = git_dir.join("config");
                            files::set(&cfg, "branch", Some(b), "remote", "origin")?;
                            files::set(&cfg, "branch", Some(b), "merge", &full)?;
                        }
                        RefValue::Symbolic(full)
                    }
                    _ => side::head_of_git_dir(&git_dir)
                        .ok_or_else(|| AppError::invalid("the cloned repository has no HEAD"))?,
                };
                checkout::set_head(&dir, &git_dir, &head)?;
                let gm = top.gitmodules_path();
                files::set(&gm, "submodule", Some(&name), "path", &path)?;
                files::set(&gm, "submodule", Some(&name), "url", raw)?;
                if let Some(b) = add
                    .branch
                    .as_deref()
                    .map(str::trim)
                    .filter(|b| !b.is_empty())
                {
                    files::set(&gm, "submodule", Some(&name), "branch", b)?;
                }
                let config = top.config_path();
                files::set(&config, "submodule", Some(&name), "url", &url)?;
                files::set(&config, "submodule", Some(&name), "active", "true")?;
                let blob = files::write_blob(worktree, &std::fs::read(&gm)?)?;
                let commit = files::head_id(&dir)
                    .ok_or_else(|| AppError::invalid("the submodule has no commit"))?;
                files::set_index_entries(
                    worktree,
                    &[
                        (".gitmodules".into(), Some((0o100_644, blob))),
                        (path.clone(), Some((0o160_000, commit))),
                    ],
                )?;
                Ok(())
            },
            |_| format!("Added the submodule /{path}"),
        )?;
        Ok(result(op.summary.clone(), op))
    }

    fn remove(&self, worktree: &Path, path: &str) -> Res<OperationResult> {
        let top = Super::of(worktree)?;
        let path = rel_path(path)?;
        let m = modules::modules(&top)?
            .into_iter()
            .find(|m| m.path == path)
            .ok_or_else(|| AppError::not_found(format!("/{path} is no submodule")))?;
        let dir = top.workdir.join(&path);
        let populated = modules::populated(&top, &m);
        let git_dir = match files::git_dir_of(&dir) {
            Some(d) if populated => d,
            _ => top.module_dir(&m.name),
        };
        let (_, op) = operation(
            worktree,
            ACTION_REMOVE,
            &format!("Remove the submodule /{path}"),
            |t| {
                t.file(&top.gitmodules_path())?;
                t.file(&top.config_path())?;
                t.index(".gitmodules")?;
                t.index(&path)?;
                t.checkout(&dir, &git_dir)?;
                if populated {
                    // Its working tree is kept first (also untracked files).
                    let repo = crate::git::open(&dir)?;
                    let snap = crate::timemachine::write_snapshot(
                        &repo,
                        &dir,
                        crate::timemachine::SnapshotReason::BeforeAction,
                        None,
                        crate::timemachine::unix_now(),
                    )?;
                    if let Some(c) = t
                        .before
                        .checkouts
                        .iter_mut()
                        .find(|c| Path::new(&c.path) == files::normal(&dir))
                    {
                        c.snapshot = Some(snap.reference);
                    }
                    checkout::unpopulate(&dir)?;
                }
                let _ = std::fs::remove_dir(&dir);
                let gm = top.gitmodules_path();
                files::remove_section(&gm, "submodule", Some(&m.name))?;
                files::remove_section(&top.config_path(), "submodule", Some(&m.name))?;
                let gitmodules = match std::fs::read(&gm) {
                    Ok(bytes) => Some((0o100_644, files::write_blob(worktree, &bytes)?)),
                    Err(_) => None,
                };
                files::set_index_entries(
                    worktree,
                    &[(".gitmodules".into(), gitmodules), (path.clone(), None)],
                )?;
                Ok(())
            },
            |_| format!("Removed the submodule /{path}"),
        )?;
        Ok(result(op.summary.clone(), op))
    }

    fn sparse(&self, worktree: &Path) -> Res<SparseCheckout> {
        sparse::get(worktree)
    }

    fn set_sparse(&self, worktree: &Path, s: &SparseCheckout) -> Res<OperationResult> {
        if s.enabled && !s.cone {
            return Err(AppError::unsupported(
                "RepoTailor sets sparse checkouts in cone mode (folders) only.",
            ));
        }
        let contents = sparse::contents(worktree, s)?;
        let summary = if s.enabled {
            let dirs = sparse::normalize(&s.patterns)?;
            if dirs.is_empty() {
                "Check out only the files at the top".to_owned()
            } else {
                format!("Check out only {}", dirs.join(", "))
            }
        } else {
            "Check out all files".to_owned()
        };
        let (_, op) = operation(
            worktree,
            ACTION_SPARSE,
            &summary,
            |t| {
                for p in contents.keys() {
                    t.file(Path::new(p))?;
                }
                t.before.sparse = true;
                sparse::reapply_from(worktree, &contents)?;
                for (p, c) in &contents {
                    files::put(Path::new(p), c.as_deref())?;
                }
                Ok(())
            },
            |_| summary.clone(),
        )?;
        Ok(result(op.summary.clone(), op))
    }

    fn add_worktree(&self, worktree: &Path, add: &WorktreeAdd) -> Res<WorktreeInfo> {
        let path = PathBuf::from(add.path.trim());
        if !path.is_absolute() {
            return Err(AppError::invalid("Choose a folder for the new worktree."));
        }
        if path.exists()
            && std::fs::read_dir(&path)
                .map(|mut d| d.next().is_some())
                .unwrap_or(true)
        {
            return Err(AppError::invalid(format!(
                "{} already exists and is not empty",
                path.display()
            )));
        }
        let repo = crate::git::open(worktree)?;
        let name = worktrees::free_name(worktree, &path)?;
        let busy = worktrees::checked_out(worktree)?;
        let (head, new_ref) = match add
            .new_branch
            .as_deref()
            .map(str::trim)
            .filter(|b| !b.is_empty())
        {
            Some(b) => {
                let full = format!("refs/heads/{b}");
                if gix::refs::FullName::try_from(full.as_str()).is_err() || b.ends_with(".lock") {
                    return Err(AppError::invalid(format!(
                        "{b:?} is not a valid branch name"
                    )));
                }
                if repo.rev_parse(&full).is_ok() {
                    return Err(AppError::invalid(format!("The branch {b} exists already.")));
                }
                let start = repo.rev_parse(&format!("{}^{{commit}}", add.branch.trim()))?;
                (RefValue::Symbolic(full.clone()), Some((full, start)))
            }
            None => {
                let b = add.branch.trim();
                let full = format!("refs/heads/{b}");
                if repo.rev_parse(&full).is_ok() {
                    if busy.contains(&full) {
                        return Err(AppError::invalid(format!(
                            "{b} is checked out in another worktree already."
                        )));
                    }
                    (RefValue::Symbolic(full), None)
                } else {
                    (
                        RefValue::Id(repo.rev_parse(&format!("{b}^{{commit}}"))?),
                        None,
                    )
                }
            }
        };
        let (_, _op) = operation(
            worktree,
            ACTION_WORKTREE_ADD,
            &format!("Add the worktree {name}"),
            |t| {
                t.linked(&name, &path)?;
                if let Some((full, start)) = &new_ref {
                    t.reference(full)?;
                    side::set_ref(&files::open_gix(worktree)?, full, Some(start))?;
                }
                worktrees::create(worktree, &name, &path, &head)
            },
            |_| format!("Added the worktree {name}"),
        )?;
        let made = files::normal(&path).to_string_lossy().into_owned();
        crate::workspace::worktrees(worktree)?
            .into_iter()
            .find(|w| w.path == made)
            .ok_or_else(|| AppError::Git {
                message: format!("the worktree {name} was not created"),
            })
    }

    fn remove_worktree(&self, worktree: &Path, name: &str, force: bool) -> Res<Vec<WorktreeInfo>> {
        let admin = worktrees::admin_dir(worktree, name)?
            .ok_or_else(|| AppError::not_found(format!("There is no worktree {name}.")))?;
        let path = worktrees::folder_of(worktree, name)?
            .ok_or_else(|| AppError::not_found(format!("There is no worktree {name}.")))?;
        if files::normal(&path) == files::normal(worktree) {
            return Err(AppError::invalid(
                "A worktree cannot remove itself; open another one first.",
            ));
        }
        if admin.join("locked").exists() {
            return Err(AppError::invalid(format!("The worktree {name} is locked.")));
        }
        if admin.join("modules").exists() {
            return Err(AppError::invalid(format!(
                "The worktree {name} has submodules checked out; remove them there first."
            )));
        }
        let exists = path.exists();
        if exists && !force && modules::dirty(&path)? {
            return Err(AppError::invalid(format!(
                "The worktree {name} has local changes. Remove it anyway to keep them only in a snapshot."
            )));
        }
        operation(
            worktree,
            ACTION_WORKTREE_REMOVE,
            &format!("Remove the worktree {name}"),
            |t| {
                t.linked(name, &path)?;
                if exists {
                    let repo = crate::git::open(&path)?;
                    let snap = crate::timemachine::write_snapshot(
                        &repo,
                        &path,
                        crate::timemachine::SnapshotReason::BeforeAction,
                        None,
                        crate::timemachine::unix_now(),
                    )?;
                    if let Some(w) = t.before.worktrees.iter_mut().find(|w| w.name == name) {
                        w.snapshot = Some(snap.reference);
                    }
                }
                worktrees::delete(worktree, name, &path)
            },
            |_| format!("Removed the worktree {name}"),
        )?;
        crate::workspace::worktrees(worktree)
    }
}

/// Commits the checked-out commits of the submodules at `paths` as their new pointers (one
/// operation: staging the gitlinks and the commit, both journaled by the kit, so undo moves the
/// branch back and the pointers show as changes again).
pub fn commit_pointer(
    writer: &Writer<'_>,
    worktree: &Path,
    paths: &[String],
    message: &str,
) -> Res<OperationResult> {
    if crate::undo::operation_log().is_none() {
        return Err(AppError::unsupported(
            "There is no operation log, so this could not be undone; nothing was changed.",
        ));
    }
    let top = Super::of(worktree)?;
    let known = modules::modules(&top)?;
    let mut rels = Vec::new();
    for p in paths {
        let rel = rel_path(p)?;
        let m = known
            .iter()
            .find(|m| m.path == rel)
            .ok_or_else(|| AppError::not_found(format!("/{rel} is no submodule")))?;
        let head = files::head_id(&top.workdir.join(&rel));
        if !modules::populated(&top, m) || head.is_none() {
            return Err(AppError::invalid(format!("/{rel} is not checked out")));
        }
        if head == m.recorded {
            return Err(AppError::invalid(format!(
                "/{rel} has no new commits to record"
            )));
        }
        rels.push(format!("/{rel}"));
    }
    if rels.is_empty() {
        return Err(AppError::invalid(
            "Choose the submodules whose new commits to record.",
        ));
    }
    let staged: Vec<String> = crate::git::read::working_copy(worktree)?
        .files
        .into_iter()
        .filter(|f| f.staged.is_some() && !rels.contains(&f.path))
        .map(|f| f.path)
        .collect();
    if !staged.is_empty() {
        return Err(AppError::invalid(format!(
            "Other changes are staged ({}); commit or unstage them first.",
            staged.join(", ")
        )));
    }
    let summary = format!("Record the new commits of {}", rels.join(", "));
    let (done, op) = crate::undo::record(
        worktree,
        ACTION_COMMIT,
        &summary,
        None,
        |rec| {
            let repo = writer.open(worktree)?;
            let (_, entry) = repo.record("stage", &summary, false, |r| r.stage(&rels))?;
            rec.step(entry.as_ref())?;
            let done = writer.apply_unhooked(
                worktree,
                &GitAction::Commit {
                    message: message.to_owned(),
                    paths: Vec::new(),
                    staged: true,
                },
            )?;
            rec.step(done.undo.as_ref())?;
            Ok(done)
        },
        |d| d.message.clone(),
    )?;
    let operation = op.ok_or_else(|| AppError::Git {
        message: "the operation was not logged".into(),
    })?;
    Ok(OperationResult {
        message: done.message,
        operation,
        reload: true,
        outcome: None,
    })
}

// ---- undo and redo (the dispatch in `crate::undo`) ---------------------------------------------

/// The operation of strand D that `op` takes back in the end, and how many undos and redos lie
/// between (even: `op` brings the state after it; odd: the state before).
fn resolve(worktree: &Path, op: &Operation) -> Res<Option<(Operation, usize)>> {
    let mut cur = op.clone();
    let mut depth = 0;
    let log = crate::undo::operation_log();
    loop {
        if ACTIONS.contains(&cur.action.as_str()) {
            return Ok(Some((cur, depth)));
        }
        if cur.action != "undo" && cur.action != "redo" {
            return Ok(None);
        }
        let (Some(log), Some(prev)) = (&log, &cur.undoes) else {
            return Ok(None);
        };
        let Some(next) = log.get(worktree, prev)? else {
            return Ok(None);
        };
        cur = next;
        depth += 1;
        if depth > 64 {
            return Ok(None);
        }
    }
}

/// `(target, expected)` of taking `op` back, when it is (an undo or redo of) one of strand D.
fn plan(worktree: &Path, op: &Operation) -> Res<Option<(Shape, Shape)>> {
    let Some((orig, depth)) = resolve(worktree, op)? else {
        return Ok(None);
    };
    let side = match orig.snapshot.as_deref() {
        Some(s) => side::load(worktree, s)?,
        None => None,
    };
    let Some(side) = side else {
        return Err(AppError::Git {
            message: "Its undo record is gone, so it cannot be taken back.".into(),
        });
    };
    Ok(Some(if depth % 2 == 0 {
        (side.before, side.after)
    } else {
        (side.after, side.before)
    }))
}

/// Whether `op` is (an undo or redo of) an operation of strand D.
pub fn owns(worktree: &Path, op: &Operation) -> Res<bool> {
    Ok(resolve(worktree, op)?.is_some())
}

/// It changed something that can be taken back.
pub fn has_effect(worktree: &Path, op: &Operation) -> bool {
    matches!(plan(worktree, op), Ok(Some((a, b))) if a != b)
}

/// Why taking `op` back would be refused now (`Some(None)`: it can be); `None`: not ours.
pub fn staleness(worktree: &Path, op: &Operation) -> Res<Option<Option<String>>> {
    match plan(worktree, op) {
        Ok(Some((target, expected))) => Ok(Some(side::stale(worktree, &target, &expected)?)),
        Ok(None) => Ok(None),
        Err(e) if resolve(worktree, op)?.is_some() => Ok(Some(Some(e.to_string()))),
        Err(e) => Err(e),
    }
}

/// Takes `op` back (inside the running undo or redo operation).
pub fn take_back(worktree: &Path, op: &Operation) -> Res<()> {
    let (target, expected) = plan(worktree, op)?.ok_or_else(|| AppError::Git {
        message: "This is no submodule, sparse checkout or worktree operation.".into(),
    })?;
    side::apply(worktree, &target, &expected)
}
