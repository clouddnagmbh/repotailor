// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Large files in the history: every blob over the threshold that a ref outside
//! `refs/repotailor/` reaches, with the path and the commit it first appeared under. Reads only.

use std::collections::HashSet;
use std::path::Path;

use gix::ObjectId;
use gix::bstr::ByteSlice as _;

use super::branches::{open, other_tips};
use super::{DEFAULT_LARGE_BYTES, DEFAULT_LARGE_LIMIT, LargeBlob, LargeFileQuery, LargeFiles, gx};
use crate::AppError;

/// Walks `tree` (path prefix `prefix`), calling `blob(oid, path)` for every file whose id has
/// not been seen and descending into trees not seen before. Gitlinks are skipped.
pub(super) fn walk_tree(
    repo: &gix::Repository,
    tree: ObjectId,
    prefix: &str,
    seen: &mut HashSet<ObjectId>,
    blob: &mut dyn FnMut(ObjectId, &str) -> Result<(), AppError>,
) -> Result<(), AppError> {
    if !seen.insert(tree) {
        return Ok(());
    }
    let obj = repo.find_tree(tree).map_err(gx)?;
    let decoded = obj.decode().map_err(gx)?;
    let mut subtrees = Vec::new();
    for e in &decoded.entries {
        let name = e.filename.to_str_lossy();
        let path = format!("{prefix}/{name}");
        let id = e.oid.to_owned();
        if e.mode.is_tree() {
            subtrees.push((id, path));
        } else if e.mode.is_commit() {
            continue;
        } else if seen.insert(id) {
            blob(id, &path)?;
        }
    }
    drop(obj);
    for (id, path) in subtrees {
        walk_tree(repo, id, &path, seen, blob)?;
    }
    Ok(())
}

/// The blob ids in the tree of `HEAD`.
fn head_blobs(repo: &gix::Repository) -> Result<HashSet<ObjectId>, AppError> {
    let mut out = HashSet::new();
    let Ok(id) = repo.head_commit() else {
        return Ok(out);
    };
    let tree = id.tree_id().map_err(gx)?.detach();
    let mut seen = HashSet::new();
    walk_tree(repo, tree, "", &mut seen, &mut |id, _| {
        out.insert(id);
        Ok(())
    })?;
    Ok(out)
}

/// The patterns of `.gitattributes` at the root of `HEAD` that route files through LFS.
fn lfs_patterns(repo: &gix::Repository) -> Vec<String> {
    let text = repo
        .head_commit()
        .ok()
        .and_then(|c| c.tree().ok())
        .and_then(|t| t.find_entry(".gitattributes").map(|e| e.object_id()))
        .and_then(|id| repo.find_blob(id).ok())
        .map(|b| String::from_utf8_lossy(&b.data).into_owned())
        .unwrap_or_default();
    crate::lfs::attributes::patterns(&text)
        .into_iter()
        .map(|p| p.replace("[[:space:]]", " ").replace("\\#", "#"))
        .collect()
}

/// A `.gitattributes` pattern against a repository path (`*` and `?` stay inside a name, `**`
/// crosses folders; a pattern without `/` matches the file name anywhere).
pub(super) fn attr_matches(pattern: &str, path: &str) -> bool {
    let path = path.trim_start_matches('/');
    match pattern.trim_start_matches('/') {
        p if !pattern.contains('/') => glob(
            p.as_bytes(),
            path.rsplit('/').next().unwrap_or("").as_bytes(),
        ),
        p => glob(p.as_bytes(), path.as_bytes()),
    }
}

fn glob(p: &[u8], s: &[u8]) -> bool {
    match p.split_first() {
        None => s.is_empty(),
        Some((b'*', rest)) => {
            if let Some(rest) = rest.strip_prefix(b"*") {
                let rest = rest.strip_prefix(b"/").unwrap_or(rest);
                return (0..=s.len()).any(|i| glob(rest, &s[i..]));
            }
            (0..=s.len())
                .take_while(|i| *i == 0 || s[i - 1] != b'/')
                .any(|i| glob(rest, &s[i..]))
        }
        Some((b'?', rest)) => s.first().is_some_and(|c| *c != b'/') && glob(rest, &s[1..]),
        Some((c, rest)) => s.first() == Some(c) && glob(rest, &s[1..]),
    }
}

pub fn find(worktree: &Path, query: &LargeFileQuery) -> Result<LargeFiles, AppError> {
    let min = query.min_bytes.unwrap_or(DEFAULT_LARGE_BYTES);
    let limit = query.limit.unwrap_or(DEFAULT_LARGE_LIMIT) as usize;
    let repo = open(worktree)?;
    let tips = other_tips(&repo, &Default::default())?;
    if tips.is_empty() {
        return Ok(LargeFiles::default());
    }
    // Oldest first, so that the first commit a blob is met in is the one that added it.
    let mut commits = Vec::new();
    let walk = repo
        .rev_walk(tips)
        .sorting(gix::revision::walk::Sorting::ByCommitTime(
            gix::traverse::commit::simple::CommitTimeOrder::NewestFirst,
        ))
        .all()
        .map_err(gx)?;
    for info in walk {
        let info = info.map_err(gx)?;
        commits.push((info.id, info.commit_time.unwrap_or(0)));
    }
    commits.reverse();

    let mut found: Vec<LargeBlob> = Vec::new();
    let mut seen = HashSet::new();
    for (id, time) in &commits {
        let tree = repo
            .find_commit(*id)
            .map_err(gx)?
            .tree_id()
            .map_err(gx)?
            .detach();
        walk_tree(&repo, tree, "", &mut seen, &mut |oid, path| {
            let size = repo.find_header(oid).map_err(gx)?.size();
            if size >= min {
                found.push(LargeBlob {
                    oid: oid.to_string(),
                    path: path.to_owned(),
                    size,
                    commit: id.to_string(),
                    time: *time,
                    in_head: false,
                    lfs: false,
                });
            }
            Ok(())
        })?;
    }
    let head = head_blobs(&repo)?;
    let lfs = lfs_patterns(&repo);
    for b in &mut found {
        b.in_head = ObjectId::from_hex(b.oid.as_bytes()).is_ok_and(|o| head.contains(&o));
        b.lfs = lfs.iter().any(|p| attr_matches(p, &b.path));
    }
    found.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    let truncated = found.len() > limit;
    found.truncate(limit);
    Ok(LargeFiles {
        blobs: found,
        scanned_commits: commits.len() as u32,
        truncated,
    })
}
