// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The history walk behind the statistics (wave 8, strand E). Reads only: objects are looked up,
//! nothing is written, no reflog entry, no `.git/repotailor` file.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering as Atomic};

use gix::ObjectId;
use gix::bstr::ByteSlice as _;

use super::{
    ActivityStats, AuthorCount, AuthorStats, CHURN_MAX_COMMITS, ChurnStats, DayCount, FileChurn,
    StatsQuery,
};
use crate::AppError;

/// Files above this size count no lines (a generated blob, not something to diff here).
const MAX_DIFF_BYTES: usize = 2 << 20;

fn gx(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("Cannot read the history: {e}"),
    }
}

fn cancelled() -> AppError {
    AppError::invalid("cancelled")
}

/// One commit as the walk sees it.
struct Info {
    id: ObjectId,
    parents: Vec<ObjectId>,
    name: String,
    email: String,
    /// Author time, seconds since the epoch.
    time: i64,
    committed: i64,
}

struct Node(Info);

impl PartialEq for Node {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Node {}
impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Node {
    /// The newest committer time first (a max-heap); the id breaks ties so the order is stable.
    fn cmp(&self, o: &Self) -> Ordering {
        (self.0.committed, self.0.id).cmp(&(o.0.committed, o.0.id))
    }
}

fn read(repo: &gix::Repository, id: ObjectId) -> Result<Info, AppError> {
    let commit = repo.find_commit(id).map_err(gx)?;
    let author = commit.author().map_err(gx)?;
    let committed = commit
        .committer()
        .map_err(gx)?
        .time()
        .map(|t| t.seconds)
        .unwrap_or(0);
    Ok(Info {
        id,
        parents: commit.parent_ids().map(|p| p.detach()).collect(),
        name: author.name.to_str_lossy().into_owned(),
        email: author.email.to_str_lossy().into_owned(),
        time: author.time().map(|t| t.seconds).unwrap_or(0),
        committed,
    })
}

/// The path of a query without the leading `/`; `None`: the whole repository.
fn restrict(query: &StatsQuery) -> Option<String> {
    query
        .path
        .as_deref()
        .map(|p| p.trim_matches('/').to_owned())
        .filter(|p| !p.is_empty())
}

/// What a commit has at the path: the object and its mode, `None` when it is not there.
type Entry = Option<(ObjectId, u16)>;

struct Filter<'r> {
    repo: &'r gix::Repository,
    path: String,
    cache: HashMap<ObjectId, Entry>,
}

impl Filter<'_> {
    fn entry(&mut self, commit: ObjectId) -> Result<Entry, AppError> {
        if let Some(e) = self.cache.get(&commit) {
            return Ok(*e);
        }
        let tree = self
            .repo
            .find_commit(commit)
            .map_err(gx)?
            .tree()
            .map_err(gx)?;
        let found = tree
            .lookup_entry_by_path(&self.path)
            .map_err(gx)?
            .map(|e| (e.object_id(), e.mode().value()));
        self.cache.insert(commit, found);
        Ok(found)
    }
}

/// Calls `visit` for every commit of `HEAD`'s history that the query keeps, newest committer
/// time first. With a path: `git log -- <path>`'s simplification (a commit that equals one of
/// its parents at the path is skipped and only that parent is followed).
fn walk(
    repo: &gix::Repository,
    query: &StatsQuery,
    cancel: &AtomicBool,
    mut visit: impl FnMut(&Info) -> Result<bool, AppError>,
) -> Result<(), AppError> {
    let Ok(head) = repo.head_id() else {
        return Ok(());
    };
    let mut filter = restrict(query).map(|path| Filter {
        repo,
        path,
        cache: HashMap::new(),
    });
    let mut seen: HashSet<ObjectId> = HashSet::new();
    let mut heap = BinaryHeap::new();
    seen.insert(head.detach());
    heap.push(Node(read(repo, head.detach())?));
    let mut n = 0u32;
    while let Some(Node(info)) = heap.pop() {
        n += 1;
        if n.is_multiple_of(128) && cancel.load(Atomic::Relaxed) {
            return Err(cancelled());
        }
        let (shown, follow): (bool, Vec<ObjectId>) = match filter.as_mut() {
            None => (true, info.parents.clone()),
            Some(f) if info.parents.is_empty() => (f.entry(info.id)?.is_some(), Vec::new()),
            Some(f) => {
                let here = f.entry(info.id)?;
                let mut same = None;
                for p in &info.parents {
                    if f.entry(*p)? == here {
                        same = Some(*p);
                        break;
                    }
                }
                match same {
                    Some(p) => (false, vec![p]),
                    None => (true, info.parents.clone()),
                }
            }
        };
        if shown && in_range(query, info.time) && !visit(&info)? {
            return Ok(());
        }
        for p in follow {
            if seen.insert(p) {
                heap.push(Node(read(repo, p)?));
            }
        }
    }
    Ok(())
}

fn in_range(q: &StatsQuery, time: i64) -> bool {
    q.since.is_none_or(|s| time >= s) && q.until.is_none_or(|u| time < u)
}

fn open(worktree: &Path) -> Result<gix::Repository, AppError> {
    gix::open(worktree).map_err(|e| AppError::not_found(format!("No repository here: {e}")))
}

/// `YYYY-MM-DD` of a day number (days since 1970-01-01), proleptic Gregorian.
fn civil(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{d:02}", if m <= 2 { y + 1 } else { y })
}

pub(super) fn activity(
    worktree: &Path,
    query: &StatsQuery,
    cancel: &AtomicBool,
) -> Result<ActivityStats, AppError> {
    let repo = open(worktree)?;
    let mut days: BTreeMap<i64, u32> = BTreeMap::new();
    let mut weekdays = [0u32; 7];
    let mut hours = [0u32; 24];
    let (mut total, mut first, mut last) = (0u32, None::<i64>, None::<i64>);
    walk(&repo, query, cancel, |c| {
        let day = c.time.div_euclid(86_400);
        *days.entry(day).or_default() += 1;
        // 1970-01-01 was a Thursday; Monday is 0.
        weekdays[(day + 3).rem_euclid(7) as usize] += 1;
        hours[(c.time.rem_euclid(86_400) / 3600) as usize] += 1;
        total += 1;
        first = Some(first.map_or(c.time, |f| f.min(c.time)));
        last = Some(last.map_or(c.time, |l| l.max(c.time)));
        Ok(true)
    })?;
    Ok(ActivityStats {
        total,
        days: days
            .into_iter()
            .map(|(d, commits)| DayCount {
                day: civil(d),
                commits,
            })
            .collect(),
        weekdays,
        hours,
        first,
        last,
    })
}

pub(super) fn authors(
    worktree: &Path,
    query: &StatsQuery,
    cancel: &AtomicBool,
) -> Result<AuthorStats, AppError> {
    let repo = open(worktree)?;
    let mut by: BTreeMap<(String, String), u32> = BTreeMap::new();
    let mut total = 0;
    walk(&repo, query, cancel, |c| {
        *by.entry((c.name.clone(), c.email.clone())).or_default() += 1;
        total += 1;
        Ok(true)
    })?;
    Ok(AuthorStats {
        total,
        authors: by
            .into_iter()
            .map(|((name, email), commits)| AuthorCount {
                name,
                email,
                commits,
            })
            .collect(),
    })
}

/// A file that differs between two trees: `None` on a side means it is not there.
struct Change {
    path: String,
    old: Option<ObjectId>,
    new: Option<ObjectId>,
}

type Listing = BTreeMap<String, (ObjectId, gix::object::tree::EntryMode)>;

fn list(repo: &gix::Repository, tree: Option<ObjectId>) -> Result<Listing, AppError> {
    let mut out = Listing::new();
    let Some(id) = tree else {
        return Ok(out);
    };
    let tree = repo.find_tree(id).map_err(gx)?;
    for entry in tree.iter() {
        let entry = entry.map_err(gx)?;
        out.insert(
            entry.filename().to_str_lossy().into_owned(),
            (entry.object_id(), entry.mode()),
        );
    }
    Ok(out)
}

fn diff_trees(
    repo: &gix::Repository,
    old: Option<ObjectId>,
    new: Option<ObjectId>,
    prefix: &str,
    out: &mut Vec<Change>,
) -> Result<(), AppError> {
    if old == new {
        return Ok(());
    }
    let (a, b) = (list(repo, old)?, list(repo, new)?);
    let names: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for name in names {
        let (x, y) = (a.get(name), b.get(name));
        let path = format!("{prefix}/{name}");
        let tree_of = |e: Option<&(ObjectId, gix::object::tree::EntryMode)>| {
            e.filter(|(_, m)| m.is_tree()).map(|(id, _)| *id)
        };
        let blob_of = |e: Option<&(ObjectId, gix::object::tree::EntryMode)>| {
            e.filter(|(_, m)| m.is_blob() || m.is_link())
                .map(|(id, _)| *id)
        };
        // A folder on either side: recurse (a file replaced by a folder is a delete and adds).
        if tree_of(x).is_some() || tree_of(y).is_some() {
            diff_trees(repo, tree_of(x), tree_of(y), &path, out)?;
        }
        let (bo, bn) = (blob_of(x), blob_of(y));
        if bo != bn {
            out.push(Change {
                path,
                old: bo,
                new: bn,
            });
        }
    }
    Ok(())
}

/// Lines added and removed from `old` to `new`; a binary or very large side counts nothing (git
/// prints `-` for those).
fn lines(
    repo: &gix::Repository,
    old: Option<ObjectId>,
    new: Option<ObjectId>,
) -> Result<(u64, u64), AppError> {
    let text = |id: Option<ObjectId>| -> Result<Option<String>, AppError> {
        let Some(id) = id else {
            return Ok(Some(String::new()));
        };
        let blob = repo.find_blob(id).map_err(gx)?;
        let data = &blob.data;
        if data.len() > MAX_DIFF_BYTES || data[..data.len().min(8000)].contains(&0) {
            return Ok(None);
        }
        Ok(Some(String::from_utf8_lossy(data).into_owned()))
    };
    let (Some(a), Some(b)) = (text(old)?, text(new)?) else {
        return Ok((0, 0));
    };
    let diff = similar::TextDiff::configure()
        .algorithm(similar::Algorithm::Myers)
        .diff_lines(&a, &b);
    let (mut added, mut removed) = (0u64, 0u64);
    for op in diff.ops() {
        match op {
            similar::DiffOp::Delete { old_len, .. } => removed += *old_len as u64,
            similar::DiffOp::Insert { new_len, .. } => added += *new_len as u64,
            similar::DiffOp::Replace {
                old_len, new_len, ..
            } => {
                removed += *old_len as u64;
                added += *new_len as u64;
            }
            similar::DiffOp::Equal { .. } => {}
        }
    }
    Ok((added, removed))
}

pub(super) fn churn(
    worktree: &Path,
    query: &StatsQuery,
    cancel: &AtomicBool,
) -> Result<ChurnStats, AppError> {
    let repo = open(worktree)?;
    let only = restrict(query).map(|p| format!("/{p}"));
    let under = |path: &str| {
        only.as_deref()
            .is_none_or(|p| path == p || path.strip_prefix(p).is_some_and(|r| r.starts_with('/')))
    };
    let mut files: BTreeMap<String, FileChurn> = BTreeMap::new();
    let (mut looked, mut truncated) = (0usize, false);
    walk(&repo, query, cancel, |c| {
        // A merge has no numstat; a commit beyond the limit ends the walk.
        if c.parents.len() > 1 {
            return Ok(true);
        }
        if looked == CHURN_MAX_COMMITS {
            truncated = true;
            return Ok(false);
        }
        looked += 1;
        if cancel.load(Atomic::Relaxed) {
            return Err(cancelled());
        }
        let tree = |id: ObjectId| -> Result<ObjectId, AppError> {
            Ok(repo
                .find_commit(id)
                .map_err(gx)?
                .tree_id()
                .map_err(gx)?
                .detach())
        };
        let new = tree(c.id)?;
        let old = c.parents.first().map(|p| tree(*p)).transpose()?;
        let mut changes = Vec::new();
        diff_trees(&repo, old, Some(new), "", &mut changes)?;
        for ch in changes.into_iter().filter(|ch| under(&ch.path)) {
            let (added, removed) = lines(&repo, ch.old, ch.new)?;
            let f = files.entry(ch.path.clone()).or_insert(FileChurn {
                path: ch.path,
                commits: 0,
                added: 0,
                removed: 0,
                last_change: i64::MIN,
            });
            f.commits += 1;
            f.added += added;
            f.removed += removed;
            f.last_change = f.last_change.max(c.time);
        }
        Ok(true)
    })?;
    Ok(ChurnStats {
        files: files.into_values().collect(),
        truncated,
    })
}
