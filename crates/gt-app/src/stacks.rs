// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Stacked branches (wave 3, strand C; interface).
//!
//! A stack is branches built on each other (`main` ← `feature/api` ← `feature/ui`). Each branch
//! knows its parent and the parent's tip it was last restacked onto (`base`); the commits after
//! `base` are the branch's own. The metadata lives in `.git/gittailor/config` (principle 1,
//! readable with `git config -f .git/gittailor/config --get-regexp '^stack\.'`):
//!
//! ```text
//! [stack "feature/ui"]
//!     parent = feature/api
//!     base = 3f2c…
//! ```
//!
//! Restacking after a change below rebases each branch above onto its parent
//! (`git rebase --onto <parent> <base> <branch>`, the kit's `GitAction::Rebase` with
//! `upstream`), all of it **one** operation with a dry run; pushing a stack force-pushes each
//! branch with a lease (strand B), bottom up, and stops at the first refusal; the PR chain opens
//! missing pull requests with the parent as target.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use gix::ObjectId;
use serde::{Deserialize, Serialize};
use tk_git::ActionOptions;
use tk_git_types::GitPullResult;
use tk_git_types::actions::{
    GitAction, GitActionResult, GitBlock, GitBlockReason, GitPlan, GitRefMove, GitUndoEntry,
};
use tk_git_types::graph::GitGraphQuery;

use crate::AppError;
use crate::dryrun::DryRun;
use crate::oplog::OperationResult;
use crate::sync::{NewPullRequest, SecretStore, Writer};

/// The git-config section of a stacked branch: `stack.<branch>.parent`, `stack.<branch>.base`.
pub const SECTION: &str = "stack";
pub const KEY_PARENT: &str = "parent";
pub const KEY_BASE: &str = "base";
/// The operation-log tags.
pub const ACTION_CREATE: &str = "stack-create";
pub const ACTION_RESTACK: &str = "stack-restack";
pub const ACTION_PUSH: &str = "stack-push";

/// The pull request of a stacked branch, as the host lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackPullRequest {
    pub number: u64,
    pub url: String,
    /// `open`, `closed`, `merged`.
    pub state: String,
    /// The branch it merges into (should be the parent).
    pub base: String,
}

/// One branch of a stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackBranch {
    pub name: String,
    /// `None`: the bottom of the stack sits on the trunk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// The parent's tip the branch was last restacked onto.
    pub base: String,
    pub tip: String,
    /// Own commits (after `base`).
    pub commits: u32,
    /// The parent moved past `base`: restacking would move this branch.
    pub needs_restack: bool,
    /// Has an upstream on a remote.
    pub published: bool,
    /// Commits the remote has that this branch has not (after a restack: needs a force push).
    pub behind_remote: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<StackPullRequest>,
}

/// A stack from the trunk up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stack {
    /// The branch the stack sits on (`main`).
    pub trunk: String,
    /// Bottom first; a branch with two children starts a second stack above it.
    pub branches: Vec<StackBranch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StackList {
    pub stacks: Vec<Stack>,
    /// Metadata that no longer fits (a parent that is gone), plain words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

/// What the app, the CLI and the MCP server call (strand C). No `Send + Sync`: an
/// implementation holds a `sync::Writer`, which is made for the call and used on one thread.
pub trait StackService {
    fn list(&self, worktree: &Path) -> Result<StackList, AppError>;
    /// Records `branch` as stacked on `parent` (`base` = the merge base now).
    fn track(&self, worktree: &Path, branch: &str, parent: &str) -> Result<StackList, AppError>;
    fn untrack(&self, worktree: &Path, branch: &str) -> Result<StackList, AppError>;
    /// A new branch on top of `parent`, checked out and tracked.
    fn create(
        &self,
        worktree: &Path,
        name: &str,
        parent: &str,
    ) -> Result<OperationResult, AppError>;
    /// The dry run of restacking everything above `from` (inclusive).
    fn restack_plan(&self, worktree: &Path, from: &str) -> Result<DryRun, AppError>;
    fn restack(&self, worktree: &Path, from: &str) -> Result<OperationResult, AppError>;
    /// Force-with-lease push of the stack that holds `branch`, bottom up.
    fn push(&self, worktree: &Path, branch: &str) -> Result<OperationResult, AppError>;
    /// Opens the missing pull requests of the stack that holds `branch` (target: the parent).
    fn pull_requests(
        &self,
        worktree: &Path,
        branch: &str,
    ) -> Result<Vec<StackPullRequest>, AppError>;
}

/// The git-config key of `branch`'s `field` in `.git/gittailor/config`
/// (`stack.feature/ui.parent`).
pub fn config_key(branch: &str, field: &str) -> String {
    format!("{SECTION}.{branch}.{field}")
}

/// Earlier values of `base` (newest first), kept so that an undo of a restack, which puts the
/// branches back but cannot put the metadata back, still finds the base the branch sits on.
pub const KEY_PREVIOUS: &str = "previous";
/// How many earlier bases are kept.
const KEEP_PREVIOUS: usize = 8;

fn review_error(e: tk_review::ReviewError, host: &str) -> AppError {
    use tk_review::ReviewError as E;
    match e {
        E::NoToken(h) => AppError::GitAuth { message: h },
        E::Auth(_) => AppError::GitAuth {
            message: host.to_owned(),
        },
        E::NotFound(m) => AppError::not_found(m),
        other => AppError::Git {
            message: other.to_string(),
        },
    }
}

fn gx(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("Git failed: {e}"),
    }
}

// ---- reading the repository -------------------------------------------------------------------

/// An open repository with the little this module reads of it.
struct Env {
    repo: gix::Repository,
    dir: PathBuf,
}

impl Env {
    fn open(worktree: &Path) -> Result<Self, AppError> {
        let repo = gix::open(worktree).map_err(gx)?;
        let dir = repo.common_dir().join(crate::git::NAMESPACE.name());
        Ok(Self { repo, dir })
    }

    fn config_path(&self) -> PathBuf {
        self.dir.join(crate::oplog::SETTINGS_FILE)
    }

    fn tip(&self, branch: &str) -> Result<Option<ObjectId>, AppError> {
        let name = format!("refs/heads/{branch}");
        match self.repo.try_find_reference(name.as_str()).map_err(gx)? {
            Some(mut r) => Ok(Some(r.peel_to_id().map_err(gx)?.detach())),
            None => Ok(None),
        }
    }

    fn branches(&self) -> Result<BTreeSet<String>, AppError> {
        let mut out = BTreeSet::new();
        let refs = self.repo.references().map_err(gx)?;
        for r in refs.local_branches().map_err(gx)? {
            let r = r.map_err(gx)?;
            out.insert(r.name().shorten().to_string());
        }
        Ok(out)
    }

    /// `a` is `b` or one of its ancestors.
    fn is_ancestor(&self, a: ObjectId, b: ObjectId) -> bool {
        a == b || matches!(self.repo.merge_base(a, b), Ok(Some(m)) if m.detach() == a)
    }

    /// Commits reachable from `tip` and not from `hidden`.
    fn count(&self, tip: ObjectId, hidden: &[ObjectId]) -> Result<u32, AppError> {
        let walk = self
            .repo
            .rev_walk([tip])
            .with_hidden(hidden.iter().copied())
            .all()
            .map_err(gx)?;
        let mut n = 0;
        for c in walk {
            c.map_err(gx)?;
            n += 1;
        }
        Ok(n)
    }

    /// The remote and branch name `branch` is set to push to, and what the tracking ref holds.
    fn upstream(&self, branch: &str) -> Option<Upstream> {
        let cfg = self.repo.config_snapshot();
        let remote = cfg
            .string(format!("branch.{branch}.remote").as_str())?
            .to_string();
        let merge = cfg
            .string(format!("branch.{branch}.merge").as_str())?
            .to_string();
        let remote_branch = merge.strip_prefix("refs/heads/")?.to_owned();
        let tracking = format!("refs/remotes/{remote}/{remote_branch}");
        let tip = self
            .repo
            .try_find_reference(tracking.as_str())
            .ok()
            .flatten()
            .and_then(|mut r| r.peel_to_id().ok())
            .map(|i| i.detach());
        Some(Upstream { remote, tip })
    }
}

struct Upstream {
    remote: String,
    /// `None`: the tracking ref does not exist (never fetched or pushed).
    tip: Option<ObjectId>,
}

// ---- the metadata -----------------------------------------------------------------------------

/// What `.git/gittailor/config` says of one stacked branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Link {
    parent: String,
    base: String,
    previous: Vec<String>,
}

type Meta = BTreeMap<String, Link>;

fn read_meta(path: &Path) -> Result<Meta, AppError> {
    if !path.is_file() {
        return Ok(Meta::new());
    }
    let file =
        gix::config::File::from_path_no_includes(path.to_path_buf(), gix::config::Source::Local)
            .map_err(|e| AppError::invalid(format!("cannot read .git/gittailor/config: {e}")))?;
    let mut meta = Meta::new();
    for section in file.sections_by_name(SECTION).into_iter().flatten() {
        let Some(name) = section.header().subsection_name() else {
            continue;
        };
        let Some(parent) = section.value(KEY_PARENT) else {
            continue;
        };
        meta.insert(
            name.to_string(),
            Link {
                parent: parent.to_string(),
                base: section
                    .value(KEY_BASE)
                    .map(|b| b.to_string())
                    .unwrap_or_default(),
                previous: section
                    .values(KEY_PREVIOUS)
                    .into_iter()
                    .map(|v| v.to_string())
                    .collect(),
            },
        );
    }
    Ok(meta)
}

/// Writes the `[stack "…"]` sections; every other section stays as it is. Atomic.
fn write_meta(path: &Path, meta: &Meta) -> Result<(), AppError> {
    let mut file = if path.is_file() {
        gix::config::File::from_path_no_includes(path.to_path_buf(), gix::config::Source::Local)
            .map_err(|e| AppError::invalid(format!("cannot read .git/gittailor/config: {e}")))?
    } else {
        gix::config::File::new(gix::config::file::Metadata::from(
            gix::config::Source::Local,
        ))
    };
    let old: Vec<String> = file
        .sections_by_name(SECTION)
        .into_iter()
        .flatten()
        .filter_map(|s| s.header().subsection_name().map(|n| n.to_string()))
        .collect();
    for name in old {
        while file
            .remove_section(SECTION, Some(gix::bstr::BStr::new(name.as_bytes())))
            .is_some()
        {}
    }
    for (name, link) in meta {
        let mut section = file
            .new_section(SECTION, Some(gix::bstr::BString::from(name.as_str())))
            .map_err(gx)?;
        let mut put = |key: &'static str, value: &str| -> Result<(), AppError> {
            section
                .push(key, Some(gix::bstr::BStr::new(value.as_bytes())))
                .map_err(gx)?;
            Ok(())
        };
        put(KEY_PARENT, &link.parent)?;
        put(KEY_BASE, &link.base)?;
        for p in &link.previous {
            put(KEY_PREVIOUS, p)?;
        }
    }
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, file.to_bstring())?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// The nearest parent of `branch` that still exists as a branch (a deleted one is skipped, its
/// own parent takes over), `None` when the chain ends in something that is gone.
fn effective_parent(meta: &Meta, branches: &BTreeSet<String>, branch: &str) -> Option<String> {
    let mut at = meta.get(branch)?.parent.clone();
    let mut hops = 0;
    loop {
        if branches.contains(&at) {
            return Some(at);
        }
        at = meta.get(&at)?.parent.clone();
        hops += 1;
        if hops > meta.len() {
            return None;
        }
    }
}

/// The parent's tip `branch` was last restacked onto: `base`, else the newest earlier base the
/// branch still contains (after an undo), else where the branch left the parent.
fn effective_base(
    env: &Env,
    link: &Link,
    tip: ObjectId,
    parent_tip: ObjectId,
) -> Result<ObjectId, AppError> {
    for text in std::iter::once(&link.base).chain(link.previous.iter()) {
        if let Ok(id) = ObjectId::from_hex(text.as_bytes())
            && env.repo.has_object(id)
            && env.is_ancestor(id, tip)
        {
            return Ok(id);
        }
    }
    merge_base(env, tip, parent_tip)
}

fn merge_base(env: &Env, a: ObjectId, b: ObjectId) -> Result<ObjectId, AppError> {
    env.repo
        .merge_base(a, b)
        .map_err(gx)?
        .map(|m| m.detach())
        .ok_or_else(|| AppError::invalid("the two branches have no history in common"))
}

fn children(meta: &Meta, branches: &BTreeSet<String>, of: &str) -> Vec<String> {
    meta.keys()
        .filter(|b| {
            branches.contains(*b) && effective_parent(meta, branches, b).as_deref() == Some(of)
        })
        .cloned()
        .collect()
}

fn preorder(meta: &Meta, branches: &BTreeSet<String>, from: &str, out: &mut Vec<String>) {
    out.push(from.to_owned());
    for c in children(meta, branches, from) {
        preorder(meta, branches, &c, out);
    }
}

fn build_list(env: &Env, meta: &Meta) -> Result<StackList, AppError> {
    let branches = env.branches()?;
    let mut list = StackList::default();
    let tracked: BTreeSet<&String> = meta.keys().filter(|b| branches.contains(*b)).collect();
    let mut roots: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for b in &tracked {
        match effective_parent(meta, &branches, b) {
            Some(p) if tracked.contains(&p) => {}
            Some(p) => roots.entry((*b).clone()).or_default().push(p),
            None => list.problems.push(format!(
                "{b} is stacked on a branch that no longer exists; track it again on a branch that does."
            )),
        }
    }
    for (root, trunk) in roots {
        let trunk = trunk.into_iter().next().unwrap_or_default();
        let mut names = Vec::new();
        preorder(meta, &branches, &root, &mut names);
        let mut out: Vec<StackBranch> = Vec::new();
        for name in names {
            let parent = effective_parent(meta, &branches, &name);
            let Some(tip) = env.tip(&name)? else { continue };
            let parent_tip = match &parent {
                Some(p) => env.tip(p)?,
                None => None,
            };
            let link = &meta[&name];
            let (base, commits, needs_restack) = match parent_tip {
                Some(pt) => {
                    let base = effective_base(env, link, tip, pt)?;
                    (
                        base.to_string(),
                        env.count(tip, &[base])?,
                        !env.is_ancestor(pt, tip),
                    )
                }
                None => (link.base.clone(), 0, false),
            };
            // A branch whose parent has to move needs a restack too: it is rebased after it.
            let needs_restack = needs_restack
                || parent
                    .as_ref()
                    .is_some_and(|p| out.iter().any(|b| &b.name == p && b.needs_restack));
            let up = env.upstream(&name);
            let (published, behind_remote) = match &up {
                Some(u) => match u.tip {
                    Some(rt) => (true, env.count(rt, &[tip])?),
                    None => (false, 0),
                },
                None => (false, 0),
            };
            out.push(StackBranch {
                name,
                parent: parent.filter(|p| tracked.contains(p)),
                base,
                tip: tip.to_string(),
                commits,
                needs_restack,
                published,
                behind_remote,
                pull_request: None,
            });
        }
        list.stacks.push(Stack {
            trunk,
            branches: out,
        });
    }
    Ok(list)
}

/// Keeps the metadata consistent after the kit renamed or deleted a branch (seam in
/// `Writer::apply_unhooked`): a renamed branch keeps its place, the children of a deleted one
/// hang on its parent. Nothing is written when the branch is no part of a stack. Errors are
/// not the action's: it has happened already, and the metadata heals itself when read.
pub fn after_action(worktree: &Path, action: &GitAction) {
    let _ = (|| -> Result<(), AppError> {
        let env = Env::open(worktree)?;
        let path = env.config_path();
        let mut meta = read_meta(&path)?;
        let changed = match action {
            GitAction::RenameBranch { from, to } => {
                let mut changed = false;
                if let Some(link) = meta.remove(from) {
                    meta.insert(to.clone(), link);
                    changed = true;
                }
                for link in meta.values_mut() {
                    if &link.parent == from {
                        link.parent = to.clone();
                        changed = true;
                    }
                }
                changed
            }
            GitAction::DeleteBranch { name, .. } => {
                let removed = meta.remove(name);
                let mut changed = removed.is_some();
                if let Some(gone) = removed {
                    for link in meta.values_mut() {
                        if &link.parent == name {
                            link.parent = gone.parent.clone();
                            changed = true;
                        }
                    }
                } else {
                    // Not tracked itself, but others may hang on it: they sit on the trunk now.
                    let any = meta.values().any(|l| &l.parent == name);
                    changed = any;
                }
                changed
            }
            _ => false,
        };
        if changed {
            write_meta(&path, &meta)?;
        }
        Ok(())
    })();
}

// ---- the metadata in undo and redo --------------------------------------------------------------

/// The directory of the metadata undo records in `.git/gittailor/`.
const RECORDS: &str = "stacks";

/// What an operation changed of the metadata, per branch: `(before, after)`, `None` = no entry.
/// Kept as JSON in `.git/gittailor/stacks/<snapshot>.json` (principle 1), keyed by the snapshot
/// the log took before the operation, like strand D's undo records.
#[derive(Debug, Default, Serialize, Deserialize)]
struct MetaChange {
    branches: BTreeMap<String, (Option<Link>, Option<Link>)>,
}

/// The metadata before an operation ([`crate::undo::record`]).
pub(crate) struct MetaBefore {
    config: PathBuf,
    record: PathBuf,
    meta: Meta,
}

fn record_path(env: &Env, snapshot: &str) -> PathBuf {
    let key = snapshot
        .strip_prefix(crate::oplog::SNAPSHOT_PREFIX)
        .unwrap_or(snapshot)
        .replace(['/', '\\'], "-");
    env.dir.join(RECORDS).join(format!("{key}.json"))
}

/// Reads the metadata before the operation whose snapshot before is `snapshot` (none: nothing
/// to keep).
pub(crate) fn before_operation(worktree: &Path, snapshot: Option<&str>) -> Option<MetaBefore> {
    let env = Env::open(worktree).ok()?;
    let config = env.config_path();
    Some(MetaBefore {
        record: record_path(&env, snapshot?),
        meta: read_meta(&config).ok()?,
        config,
    })
}

/// Keeps what the operation changed of the metadata (a deleted branch's entry, a restack's
/// bases), so its undo puts it back and the redo of that undo takes it away again. Errors are
/// not the operation's: it has happened already, and the metadata heals itself when read.
pub(crate) fn after_operation(before: Option<MetaBefore>) {
    let Some(b) = before else { return };
    let Ok(after) = read_meta(&b.config) else {
        return;
    };
    if after == b.meta {
        return;
    }
    let mut change = MetaChange::default();
    for name in b.meta.keys().chain(after.keys()) {
        let (x, y) = (b.meta.get(name), after.get(name));
        if x != y {
            change
                .branches
                .insert(name.clone(), (x.cloned(), y.cloned()));
        }
    }
    let _ = (|| -> Result<(), AppError> {
        let text = serde_json::to_string_pretty(&change)
            .map_err(|e| AppError::invalid(format!("cannot write the undo record: {e}")))?;
        std::fs::create_dir_all(b.record.parent().unwrap_or(Path::new(".")))?;
        let tmp = b.record.with_extension("tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &b.record)?;
        Ok(())
    })();
}

/// Takes back what the operation `id` changed of the metadata (inside the running undo or
/// redo): each entry that is still as the operation left it gets its value from before; one
/// changed since stays.
pub(crate) fn take_back_meta(worktree: &Path, id: &str) -> Result<(), AppError> {
    let Some(log) = crate::undo::operation_log() else {
        return Ok(());
    };
    let Some(snapshot) = log.get(worktree, id)?.and_then(|op| op.snapshot) else {
        return Ok(());
    };
    let snapshot = snapshot.as_str();
    let env = Env::open(worktree)?;
    let text = match std::fs::read_to_string(record_path(&env, snapshot)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let change: MetaChange = serde_json::from_str(&text)
        .map_err(|e| AppError::invalid(format!("the undo record is damaged: {e}")))?;
    let config = env.config_path();
    let mut meta = read_meta(&config)?;
    let mut changed = false;
    for (name, (before, after)) in change.branches {
        if meta.get(&name) != after.as_ref() {
            continue;
        }
        match before {
            Some(link) => meta.insert(name, link),
            None => meta.remove(&name),
        };
        changed = true;
    }
    if changed {
        write_meta(&config, &meta)?;
    }
    Ok(())
}

// ---- restacking ---------------------------------------------------------------------------------

/// How a run of restack steps ended.
struct Restacked {
    /// Branch, tip before, tip after, in the order they moved.
    moved: Vec<(String, ObjectId, ObjectId)>,
    /// The step that stopped on conflicts: branch and files.
    stopped: Option<(String, Vec<String>)>,
}

/// The one loop behind the dry run and the real run: every branch from `from` upwards whose
/// parent moved on is rebased onto it (`rebase --onto <parent> <base> <branch>`, the kit's
/// `Rebase` with `upstream`); `exec` does a kit action, `check` plans one, `persist` keeps the
/// metadata after each step. Reads at `path`, which is the repository the actions run on.
fn restack_run(
    path: &Path,
    from: &str,
    meta: &mut Meta,
    exec: &mut dyn FnMut(&GitAction) -> Result<GitActionResult, AppError>,
    check: &mut dyn FnMut(&GitAction) -> Result<GitPlan, AppError>,
    persist: &mut dyn FnMut(&Meta) -> Result<(), AppError>,
) -> Result<Restacked, AppError> {
    let branches = Env::open(path)?.branches()?;
    let mut order = Vec::new();
    preorder(meta, &branches, from, &mut order);
    let mut run = Restacked {
        moved: Vec::new(),
        stopped: None,
    };
    for name in order {
        // Fresh every time: the step before moved refs.
        let env = Env::open(path)?;
        let (Some(parent), Some(tip)) = (effective_parent(meta, &branches, &name), env.tip(&name)?)
        else {
            continue;
        };
        let Some(parent_tip) = env.tip(&parent)? else {
            continue;
        };
        if env.is_ancestor(parent_tip, tip) {
            continue;
        }
        let link = meta[&name].clone();
        let base = effective_base(&env, &link, tip, parent_tip)?;
        let published = env.upstream(&name).is_some_and(|u| u.tip.is_some());
        let action = GitAction::Rebase {
            branch: Some(name.clone()),
            onto: parent_tip.to_string(),
            upstream: Some(base.to_string()),
            steps: Vec::new(),
            autosquash: false,
            allow_published: published,
        };
        let plan = check(&action)?;
        if let Some(b) = &plan.blocked {
            if b.reason == GitBlockReason::NothingToDo {
                continue;
            }
            return Err(AppError::Git {
                message: format!("{name} cannot be restacked: {}", b.message),
            });
        }
        let done = exec(&action)?;
        if let Some(GitPullResult::Conflicts { paths }) = &done.outcome {
            run.stopped = Some((name, paths.clone()));
            break;
        }
        let after = Env::open(path)?.tip(&name)?.unwrap_or(tip);
        run.moved.push((name.clone(), tip, after));
        let new_base = parent_tip.to_string();
        let entry = meta.get_mut(&name).expect("tracked");
        if entry.base != new_base {
            let old = std::mem::replace(&mut entry.base, new_base);
            entry.previous.retain(|p| p != &old);
            entry.previous.insert(0, old);
            entry.previous.truncate(KEEP_PREVIOUS);
        }
        persist(meta)?;
    }
    Ok(run)
}

/// A copy of the repository's refs with the objects borrowed (alternates), in a temporary
/// folder: restacking there changes nothing in the real repository, not even a loose object.
struct Scratch {
    dir: PathBuf,
}

impl Scratch {
    fn new(common_dir: &Path) -> Result<Self, AppError> {
        static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "gittailor-stacks-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let git = dir.join(".git");
        std::fs::create_dir_all(git.join("objects/info"))?;
        let scratch = Self { dir };
        std::fs::write(git.join("HEAD"), "ref: refs/heads/gittailor-scratch\n")?;
        for file in ["config", "packed-refs", "shallow"] {
            let from = common_dir.join(file);
            if from.is_file() {
                std::fs::copy(&from, git.join(file))?;
            }
        }
        let objects = std::fs::canonicalize(common_dir.join("objects"))?;
        std::fs::write(
            git.join("objects/info/alternates"),
            format!("{}\n", objects.display()),
        )?;
        copy_refs(&common_dir.join("refs"), &git.join("refs"))?;
        Ok(scratch)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Copies loose refs, leaving out GitTailor's own (backups, snapshots): the copy is only read.
fn copy_refs(from: &Path, to: &Path) -> Result<(), AppError> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == crate::git::NAMESPACE.name() || name == "requesttailor" {
            continue;
        }
        let (src, dst) = (entry.path(), to.join(&name));
        if entry.file_type()?.is_dir() {
            copy_refs(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// The restack run in the scratch copy: what the real run would move to.
struct Simulation {
    scratch: Scratch,
    run: Restacked,
}

fn simulate(
    writer: &Writer<'_>,
    worktree: &Path,
    from: &str,
    meta: &Meta,
) -> Result<Simulation, AppError> {
    let env = Env::open(worktree)?;
    let scratch = Scratch::new(env.repo.common_dir())?;
    let repo = crate::git::open(&scratch.dir)?.with_author(writer.identity(worktree)?);
    let opts = ActionOptions {
        unsaved: false,
        credentials: &tk_git::NoCredentials,
        identity: writer.identity.as_ref(),
    };
    let mut meta = meta.clone();
    let run = restack_run(
        &scratch.dir,
        from,
        &mut meta,
        &mut |a| repo.apply(a, &opts).map_err(AppError::from),
        &mut |a| repo.plan(a, false).map_err(AppError::from),
        &mut |_| Ok(()),
    )?;
    Ok(Simulation { scratch, run })
}

/// The restack preview as a [`DryRun`] (not kept: a restack is run by `restack`, it has its
/// own steps, so there is nothing to accept).
fn dry_run_of(sim: &Simulation, steps: usize) -> Result<DryRun, AppError> {
    let run = &sim.run;
    let env = Env::open(&sim.scratch.dir)?;
    let refs: Vec<GitRefMove> = run
        .moved
        .iter()
        .map(|(b, before, after)| GitRefMove {
            name: format!("refs/heads/{b}"),
            before: Some(before.to_string()),
            after: Some(after.to_string()),
        })
        .collect();
    let graph = crate::git::read::graph(
        &sim.scratch.dir,
        &GitGraphQuery {
            skip: 0,
            limit: 50,
            refs: Some(refs.iter().map(|r| r.name.clone()).collect()),
        },
    )?;
    // Commits no ref reaches afterwards: the old versions of the restacked commits.
    let mut hidden = Vec::new();
    let all = env.repo.references().map_err(gx)?;
    for r in all.all().map_err(gx)? {
        let mut r = r.map_err(gx)?;
        // The kit's backup refs keep the old commits alive, which is the point of leaving them
        // out here: these are the commits only a backup holds.
        if r.name().as_bstr().starts_with(b"refs/gittailor/") {
            continue;
        }
        if let Ok(id) = r.peel_to_id() {
            hidden.push(id.detach());
        }
    }
    let mut left_behind = Vec::new();
    for (_, before, _) in &run.moved {
        let walk = env
            .repo
            .rev_walk([*before])
            .with_hidden(hidden.iter().copied())
            .all()
            .map_err(gx)?;
        for c in walk {
            let id = c.map_err(gx)?.id.to_string();
            if !left_behind.contains(&id) {
                left_behind.push(id);
            }
        }
    }
    let mut files: Vec<tk_git_types::graph::GitChangedFile> = Vec::new();
    for (_, before, after) in &run.moved {
        for f in crate::git::read::changes(
            &sim.scratch.dir,
            Some(&before.to_string()),
            &after.to_string(),
        )? {
            if !files.iter().any(|g| g.path == f.path) {
                files.push(f);
            }
        }
    }
    let conflicts = run
        .stopped
        .as_ref()
        .map(|(_, p)| p.clone())
        .unwrap_or_default();
    let mut warnings = Vec::new();
    if let Some((b, p)) = &run.stopped {
        warnings.push(format!(
            "Restacking stops at {b}: {} need your decision. The branches above it follow when you restack again.",
            plural(p.len(), "file")
        ));
    }
    let blocked = (steps == 0).then(|| GitBlock {
        reason: GitBlockReason::NothingToDo,
        message: "Nothing to restack: every branch already sits on its parent.".into(),
    });
    let n = run.moved.len();
    Ok(DryRun {
        id: String::new(),
        summary: if steps == 0 {
            "Every branch already sits on its parent.".into()
        } else {
            format!(
                "Restacks {} onto their parents; each moves once, the backups keep the old commits for Undo.",
                plural(n + usize::from(run.stopped.is_some()), "branch")
            )
        },
        plan: None,
        refs,
        graph,
        left_behind,
        files,
        conflicts,
        warnings,
        blocked,
        exact: false,
    })
}

fn plural(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else if what == "branch" {
        format!("{n} branches")
    } else {
        format!("{n} {what}s")
    }
}

// ---- pushing ------------------------------------------------------------------------------------

/// How the stack push sends one branch (the real one is [`LeasePusher`]; tests fake it).
pub trait StackPusher {
    /// First push of a branch that has no upstream: no lease, nothing to overwrite.
    fn publish(
        &self,
        worktree: &Path,
        branch: &str,
        remote: &str,
    ) -> Result<Option<GitUndoEntry>, AppError>;
    /// Replaces the remote branch while it still holds `expect` (`--force-with-lease`).
    fn force_push(
        &self,
        worktree: &Path,
        branch: &str,
        expect: &str,
    ) -> Result<Option<GitUndoEntry>, AppError>;
}

/// The kit's `Publish` and `ForcePush` (lease against `expect`, `force-if-includes`, backup
/// ref, undo with lease).
pub struct LeasePusher<'a, 'w> {
    pub writer: &'a Writer<'w>,
}

impl StackPusher for LeasePusher<'_, '_> {
    fn publish(
        &self,
        worktree: &Path,
        branch: &str,
        remote: &str,
    ) -> Result<Option<GitUndoEntry>, AppError> {
        let action = GitAction::Publish {
            branch: branch.to_owned(),
            remote: remote.to_owned(),
        };
        Ok(self.writer.apply_unhooked(worktree, &action)?.undo)
    }

    fn force_push(
        &self,
        worktree: &Path,
        branch: &str,
        expect: &str,
    ) -> Result<Option<GitUndoEntry>, AppError> {
        let action = GitAction::ForcePush {
            branch: Some(branch.to_owned()),
            expect: expect.to_owned(),
        };
        let repo = self.writer.open(worktree)?.with_force_push(true);
        let plan = repo.plan(&action, false)?;
        if let Some(b) = plan.blocked {
            return Err(AppError::Git { message: b.message });
        }
        let opts = ActionOptions {
            unsaved: false,
            credentials: self.writer.credentials,
            identity: self.writer.identity.as_ref(),
        };
        Ok(repo.apply(&action, &opts)?.undo)
    }
}

// ---- the service --------------------------------------------------------------------------------

/// [`StackService`] on the kit, the operation log and (for the PR chain) the Git host.
pub struct GitStacks<'a, 'w> {
    pub writer: &'a Writer<'w>,
    /// Where the host token lives (the keychain in the app).
    pub store: &'a dyn SecretStore,
    /// `None`: [`LeasePusher`].
    pub pusher: Option<&'a dyn StackPusher>,
}

fn require_log() -> Result<(), AppError> {
    if crate::undo::operation_log().is_none() {
        return Err(AppError::unsupported(
            "There is no operation log, so this action would have no undo.",
        ));
    }
    Ok(())
}

fn operation_result(
    op: Option<crate::oplog::Operation>,
    message: String,
    reload: bool,
    outcome: Option<GitPullResult>,
) -> Result<OperationResult, AppError> {
    let operation = op.ok_or_else(|| AppError::unsupported("the operation was not logged"))?;
    Ok(OperationResult {
        message,
        operation,
        reload,
        outcome,
    })
}

impl GitStacks<'_, '_> {
    fn load(&self, worktree: &Path) -> Result<(Env, Meta), AppError> {
        let env = Env::open(worktree)?;
        let meta = read_meta(&env.config_path())?;
        Ok((env, meta))
    }

    /// The names of the stack that holds `branch`, bottom first.
    fn stack_of(&self, worktree: &Path, branch: &str) -> Result<Stack, AppError> {
        let (env, meta) = self.load(worktree)?;
        build_list(&env, &meta)?
            .stacks
            .into_iter()
            .find(|s| s.branches.iter().any(|b| b.name == branch))
            .ok_or_else(|| AppError::not_found(format!("{branch} is no part of a stack")))
    }

    /// The change of the current branch's files a restack of `order` would make: refused while
    /// the working files are not clean (the kit's rule for a rebase of the checked-out branch).
    fn check_clean(
        &self,
        worktree: &Path,
        env: &Env,
        meta: &Meta,
        from: &str,
    ) -> Result<(), AppError> {
        let branches = env.branches()?;
        let mut order = Vec::new();
        preorder(meta, &branches, from, &mut order);
        let current = crate::git::read::status(worktree)?;
        let Some(cur) = current.branch else {
            return Ok(());
        };
        if order.contains(&cur)
            && current
                .files
                .iter()
                .any(|f| f.state != tk_git_types::GitFileState::Untracked)
        {
            return Err(AppError::Git {
                message: format!(
                    "{cur} has changes that are not committed. Commit or park them first; restacking would move the branch you are on."
                ),
            });
        }
        Ok(())
    }

    fn tracked(&self, meta: &Meta, branch: &str) -> Result<(), AppError> {
        if meta.contains_key(branch) {
            return Ok(());
        }
        Err(AppError::invalid(format!(
            "{branch} is not stacked on another branch; track it first."
        )))
    }

    /// Opens the missing pull requests of `branch`'s stack on `repo` (the Git host of the
    /// remote), each with the parent as target, and returns the PRs of the stack, bottom first.
    pub fn pull_requests_on(
        &self,
        worktree: &Path,
        repo: &tk_review::ReviewRepo,
        branch: &str,
    ) -> Result<Vec<StackPullRequest>, AppError> {
        let stack = self.stack_of(worktree, branch)?;
        let env = Env::open(worktree)?;
        let token = self
            .store
            .get(&tk_review::token_slot(&repo.host))
            .map_err(|e| AppError::Git {
                message: format!("the keychain refused: {e}"),
            })?
            .filter(|t| !t.trim().is_empty())
            .ok_or_else(|| AppError::GitAuth {
                message: repo.host.clone(),
            })?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            let transport = tk_net::transport::native::NativeTransport::new().map_err(|e| AppError::Git {
                message: format!("the Git host could not be reached: {e}"),
            })?;
            let provider = crate::hosts::provider(&transport, repo, &token);
            let open = provider
                .list()
                .await
                .map_err(|e| review_error(e, &repo.host))?;
            // Which branches need a PR, and where each goes: refused as a whole before anything
            // is opened, so a half-published stack is not left behind.
            let mut chain: Vec<(String, String, Option<tk_review::PullRequest>)> = Vec::new();
            for b in &stack.branches {
                let target = b.parent.clone().unwrap_or_else(|| stack.trunk.clone());
                let existing = open.iter().find(|p| p.source == b.name).cloned();
                if existing.is_none() && !b.published {
                    return Err(AppError::Git {
                        message: format!(
                            "{} is not on the server yet: push the stack first, then open the pull requests.",
                            b.name
                        ),
                    });
                }
                chain.push((b.name.clone(), target, existing));
            }
            let mut numbers: BTreeMap<String, u64> = chain
                .iter()
                .filter_map(|(b, _, p)| p.as_ref().map(|p| (b.clone(), p.number)))
                .collect();
            let mut out = Vec::new();
            for i in 0..chain.len() {
                let (name, target, existing) = chain[i].clone();
                let made = match existing {
                    Some(p) => p,
                    None => {
                        let pull = NewPullRequest {
                            title: title_of(&env, &stack.branches[i]).unwrap_or_else(|| name.clone()),
                            body: chain_body(&chain, &numbers, i),
                            head: name.clone(),
                            base: target.clone(),
                            draft: false,
                        };
                        provider
                            .create(&pull)
                            .await
                            .map_err(|e| review_error(e, &repo.host))?
                    }
                };
                numbers.insert(name, made.number);
                out.push(StackPullRequest {
                    number: made.number,
                    url: made.url.clone(),
                    state: match made.state {
                        tk_review::PullState::Open => "open",
                        tk_review::PullState::Closed => "closed",
                        tk_review::PullState::Merged => "merged",
                    }
                    .into(),
                    base: made.target.clone(),
                });
            }
            Ok(out)
        })
    }
}

/// The subject of the oldest commit the branch adds, as the PR title.
fn title_of(env: &Env, b: &StackBranch) -> Option<String> {
    let tip = ObjectId::from_hex(b.tip.as_bytes()).ok()?;
    let base = ObjectId::from_hex(b.base.as_bytes()).ok()?;
    let walk = env.repo.rev_walk([tip]).with_hidden([base]).all().ok()?;
    let last = walk.filter_map(Result::ok).last()?;
    let commit = env.repo.find_commit(last.id).ok()?;
    let message = commit.message().ok()?;
    Some(message.summary().to_string())
}

/// The description of the PR of `chain[at]`: the whole chain, this one marked.
fn chain_body(
    chain: &[(String, String, Option<tk_review::PullRequest>)],
    numbers: &BTreeMap<String, u64>,
    at: usize,
) -> String {
    let mut text = String::from("Part of a stack of pull requests (bottom first):\n\n");
    for (i, (name, _, _)) in chain.iter().enumerate() {
        let label = match numbers.get(name) {
            Some(n) => format!("#{n} `{name}`"),
            None => format!("`{name}`"),
        };
        let here = if i == at { " (this one)" } else { "" };
        text.push_str(&format!("{}. {label}{here}\n", i + 1));
    }
    text.push_str(&format!(
        "\nThis pull request targets `{}`, the branch below it.\n",
        chain[at].1
    ));
    text
}

impl StackService for GitStacks<'_, '_> {
    fn list(&self, worktree: &Path) -> Result<StackList, AppError> {
        let (env, meta) = self.load(worktree)?;
        build_list(&env, &meta)
    }

    fn track(&self, worktree: &Path, branch: &str, parent: &str) -> Result<StackList, AppError> {
        let (env, mut meta) = self.load(worktree)?;
        if branch == parent {
            return Err(AppError::invalid("a branch cannot be stacked on itself"));
        }
        let tip = env
            .tip(branch)?
            .ok_or_else(|| AppError::not_found(format!("There is no branch \"{branch}\".")))?;
        let parent_tip = env
            .tip(parent)?
            .ok_or_else(|| AppError::not_found(format!("There is no branch \"{parent}\".")))?;
        // The parent must not sit on the branch (a loop).
        let branches = env.branches()?;
        let mut at = Some(parent.to_owned());
        let mut hops = 0;
        while let Some(p) = at {
            if p == branch || hops > meta.len() + 1 {
                return Err(AppError::invalid(format!(
                    "{parent} is stacked on {branch} already; that would make a loop."
                )));
            }
            at = effective_parent(&meta, &branches, &p);
            hops += 1;
        }
        let base = merge_base(&env, tip, parent_tip)?;
        meta.insert(
            branch.to_owned(),
            Link {
                parent: parent.to_owned(),
                base: base.to_string(),
                previous: Vec::new(),
            },
        );
        write_meta(&env.config_path(), &meta)?;
        build_list(&env, &meta)
    }

    fn untrack(&self, worktree: &Path, branch: &str) -> Result<StackList, AppError> {
        let (env, mut meta) = self.load(worktree)?;
        if let Some(gone) = meta.remove(branch) {
            for link in meta.values_mut() {
                if link.parent == branch {
                    link.parent = gone.parent.clone();
                }
            }
            write_meta(&env.config_path(), &meta)?;
        }
        build_list(&env, &meta)
    }

    fn create(
        &self,
        worktree: &Path,
        name: &str,
        parent: &str,
    ) -> Result<OperationResult, AppError> {
        require_log()?;
        let (env, mut meta) = self.load(worktree)?;
        let parent_tip = env
            .tip(parent)?
            .ok_or_else(|| AppError::not_found(format!("There is no branch \"{parent}\".")))?;
        let action = GitAction::CreateBranch {
            name: name.to_owned(),
            start: parent.to_owned(),
            switch: true,
        };
        let plan = self.writer.plan(worktree, &action)?;
        if let Some(b) = plan.blocked {
            return Err(AppError::Git { message: b.message });
        }
        let summary = format!("Create {name} on top of {parent}");
        let (done, op) = crate::undo::record(
            worktree,
            ACTION_CREATE,
            &summary,
            None,
            |rec| {
                let done = self.writer.apply_unhooked(worktree, &action)?;
                rec.step(done.undo.as_ref())?;
                meta.insert(
                    name.to_owned(),
                    Link {
                        parent: parent.to_owned(),
                        base: parent_tip.to_string(),
                        previous: Vec::new(),
                    },
                );
                write_meta(&env.config_path(), &meta)?;
                Ok(done)
            },
            |_| summary.clone(),
        )?;
        operation_result(op, done.message, done.reload, None)
    }

    fn restack_plan(&self, worktree: &Path, from: &str) -> Result<DryRun, AppError> {
        let (env, meta) = self.load(worktree)?;
        self.tracked(&meta, from)?;
        let branches = env.branches()?;
        let mut order = Vec::new();
        preorder(&meta, &branches, from, &mut order);
        let sim = simulate(self.writer, worktree, from, &meta)?;
        // Every branch of the order that would not move counts as a step that is not needed.
        let needed = sim.run.moved.len() + usize::from(sim.run.stopped.is_some());
        dry_run_of(&sim, needed)
    }

    fn restack(&self, worktree: &Path, from: &str) -> Result<OperationResult, AppError> {
        require_log()?;
        let (env, mut meta) = self.load(worktree)?;
        self.tracked(&meta, from)?;
        self.check_clean(worktree, &env, &meta, from)?;
        // Dry first, in the scratch copy: a branch the kit refuses stops everything before
        // anything moves.
        let sim = simulate(self.writer, worktree, from, &meta)?;
        if sim.run.moved.is_empty() && sim.run.stopped.is_none() {
            return Err(AppError::Git {
                message: "Nothing to restack: every branch already sits on its parent.".into(),
            });
        }
        drop(sim);
        let path = env.config_path();
        let summary = format!("Restack {from} and the branches above it");
        let (run, op) = crate::undo::record(
            worktree,
            ACTION_RESTACK,
            &summary,
            None,
            |rec| {
                let rec = std::cell::RefCell::new(rec);
                restack_run(
                    worktree,
                    from,
                    &mut meta,
                    &mut |a| {
                        let done = self.writer.apply_unhooked(worktree, a)?;
                        rec.borrow_mut().step(done.undo.as_ref())?;
                        Ok(done)
                    },
                    &mut |a| self.writer.plan(worktree, a),
                    &mut |m| write_meta(&path, m),
                )
            },
            |run| match &run.stopped {
                Some((b, _)) => format!("Restack stopped at {b}"),
                None => format!("Restacked {}", plural(run.moved.len(), "branch")),
            },
        )?;
        let (message, outcome) = match &run.stopped {
            Some((b, paths)) => (
                format!(
                    "Restacked {}; stopped at {b}, where {} need your decision. Finish that step, then restack again.",
                    plural(run.moved.len(), "branch"),
                    plural(paths.len(), "file")
                ),
                Some(GitPullResult::Conflicts {
                    paths: paths.clone(),
                }),
            ),
            None => (
                format!("Restacked {}.", plural(run.moved.len(), "branch")),
                None,
            ),
        };
        operation_result(op, message, true, outcome)
    }

    fn push(&self, worktree: &Path, branch: &str) -> Result<OperationResult, AppError> {
        require_log()?;
        let stack = self.stack_of(worktree, branch)?;
        let env = Env::open(worktree)?;
        let default = LeasePusher {
            writer: self.writer,
        };
        let pusher: &dyn StackPusher = self.pusher.unwrap_or(&default);
        // What each branch needs, decided before the first is sent.
        enum Send {
            Publish(String),
            Force(String),
        }
        let mut todo: Vec<(String, Send)> = Vec::new();
        for b in &stack.branches {
            let tip = ObjectId::from_hex(b.tip.as_bytes()).map_err(gx)?;
            match env.upstream(&b.name) {
                Some(Upstream {
                    tip: Some(remote), ..
                }) if remote == tip => {}
                Some(Upstream {
                    tip: Some(remote), ..
                }) => todo.push((b.name.clone(), Send::Force(remote.to_string()))),
                Some(Upstream { remote, .. }) => todo.push((b.name.clone(), Send::Publish(remote))),
                None => todo.push((b.name.clone(), Send::Publish("origin".into()))),
            }
        }
        if todo.is_empty() {
            return Err(AppError::Git {
                message: "Everything is on the server already.".into(),
            });
        }
        let summary = format!("Push the stack of {branch}");
        let (sent, op) = crate::undo::record(
            worktree,
            ACTION_PUSH,
            &summary,
            None,
            |rec| {
                let mut sent: Vec<String> = Vec::new();
                for (name, how) in &todo {
                    let entry = match how {
                        Send::Publish(remote) => pusher.publish(worktree, name, remote),
                        Send::Force(expect) => pusher.force_push(worktree, name, expect),
                    }
                    .map_err(|e| {
                        let told = match &e {
                            AppError::Git { message } | AppError::Unsupported { message } => message.clone(),
                            other => other.to_string(),
                        };
                        let first = if sent.is_empty() {
                            "Nothing was sent.".to_owned()
                        } else {
                            format!("Sent: {}.", sent.join(", "))
                        };
                        AppError::Git {
                            message: format!(
                                "{name} was not sent: {told} {first} Nothing above {name} was sent either."
                            ),
                        }
                    })?;
                    rec.step(entry.as_ref())?;
                    sent.push(name.clone());
                }
                Ok(sent)
            },
            |sent| format!("Pushed {}", plural(sent.len(), "branch")),
        )?;
        operation_result(
            op,
            format!(
                "Pushed {}: {}.",
                plural(sent.len(), "branch"),
                sent.join(", ")
            ),
            false,
            None,
        )
    }

    fn pull_requests(
        &self,
        worktree: &Path,
        branch: &str,
    ) -> Result<Vec<StackPullRequest>, AppError> {
        let repo = crate::sync::review_repo(worktree)?.ok_or_else(|| {
            AppError::not_found(
                "the origin of this repository is on no Git host the app knows (add it under Settings, Hosts)",
            )
        })?;
        self.pull_requests_on(worktree, &repo, branch)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys_are_git_config_subsections() {
        assert_eq!(
            super::config_key("feature/ui", super::KEY_PARENT),
            "stack.feature/ui.parent"
        );
    }
}
