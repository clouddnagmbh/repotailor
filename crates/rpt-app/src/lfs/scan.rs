// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Finding pointers in what Git stores: the index (the LFS view) and the commits a push sends
//! (git-lfs `pre-push`). A blob is a pointer when it is small and parses as one.

use std::collections::HashSet;

use gix::ObjectId;
use gix::bstr::ByteSlice;

use super::{LfsPointer, pointer};
use crate::AppError;

fn git(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("cannot read the repository: {e}"),
    }
}

/// The pointer the blob `id` holds, if it is one.
pub fn pointer_blob(repo: &gix::Repository, id: ObjectId) -> Result<Option<LfsPointer>, AppError> {
    let header = repo.find_header(id).map_err(git)?;
    if header.kind() != gix::objs::Kind::Blob || header.size() as usize >= pointer::MAX_POINTER {
        return Ok(None);
    }
    let blob = repo.find_object(id).map_err(git)?;
    Ok(pointer::parse(&blob.data))
}

/// The stage-0 files of the index that hold pointers: path (no leading `/`), pointer, blob id.
pub fn index_pointers(
    repo: &gix::Repository,
) -> Result<Vec<(String, LfsPointer, ObjectId)>, AppError> {
    let index = repo.index_or_empty().map_err(git)?;
    let mut out = Vec::new();
    for entry in index.entries() {
        if entry.stage_raw() != 0
            || !matches!(
                entry.mode,
                gix::index::entry::Mode::FILE | gix::index::entry::Mode::FILE_EXECUTABLE
            )
        {
            continue;
        }
        if let Some(p) = pointer_blob(repo, entry.id)? {
            out.push((entry.path(&index).to_str_lossy().into_owned(), p, entry.id));
        }
    }
    Ok(out)
}

/// The pointers in the commits reachable from `tip` but from none of `known` (what a push of
/// `tip` sends to a remote that has `known`). Each tree is looked at once.
pub fn pushed_pointers(
    repo: &gix::Repository,
    tip: ObjectId,
    known: Vec<ObjectId>,
) -> Result<Vec<LfsPointer>, AppError> {
    let walk = repo.rev_walk([tip]).with_hidden(known).all().map_err(git)?;
    let mut seen_trees = HashSet::new();
    let mut seen_blobs = HashSet::new();
    let mut out = Vec::new();
    for info in walk {
        let info = info.map_err(git)?;
        let commit = repo.find_commit(info.id).map_err(git)?;
        let tree = commit.tree_id().map_err(git)?.detach();
        let mut stack = vec![tree];
        while let Some(id) = stack.pop() {
            if !seen_trees.insert(id) {
                continue;
            }
            let tree = repo.find_tree(id).map_err(git)?;
            for entry in tree.iter() {
                let entry = entry.map_err(git)?;
                let oid = entry.oid().to_owned();
                if entry.mode().is_tree() {
                    stack.push(oid);
                } else if entry.mode().is_blob()
                    && seen_blobs.insert(oid)
                    && let Some(p) = pointer_blob(repo, oid)?
                {
                    out.push(p);
                }
            }
        }
    }
    out.sort_by(|a, b| a.oid.cmp(&b.oid));
    out.dedup();
    Ok(out)
}
