// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The three-way merge of keyed blocks, the shape of every lock file: a list of entries that
//! are added, removed or changed independently of each other.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// One entry of a lock file: what identifies it and its text (without blank lines around).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub key: String,
    pub text: String,
}

/// The result of merging one list of blocks.
pub struct Merged {
    pub blocks: Vec<Block>,
    /// Keys both sides changed differently; `blocks` holds ours for each.
    pub conflicts: Vec<String>,
}

/// Merges `ours` and `theirs` against `base`. The order is ours; entries only theirs has are
/// inserted where `order` puts them among their neighbours.
pub fn merge(
    base: &[Block],
    ours: &[Block],
    theirs: &[Block],
    order: fn(&str, &str) -> Ordering,
) -> Merged {
    fn map(v: &[Block]) -> BTreeMap<&str, &str> {
        v.iter()
            .map(|b| (b.key.as_str(), b.text.as_str()))
            .collect()
    }
    let (bm, om, tm) = (map(base), map(ours), map(theirs));
    let mut conflicts = Vec::new();
    let mut decided: BTreeMap<&str, Option<&str>> = BTreeMap::new();
    let keys: BTreeSet<&str> = bm
        .keys()
        .chain(om.keys())
        .chain(tm.keys())
        .copied()
        .collect();
    for key in keys {
        let (b, o, t) = (
            bm.get(key).copied(),
            om.get(key).copied(),
            tm.get(key).copied(),
        );
        let value = if o == t || t == b {
            o
        } else if o == b {
            t
        } else {
            conflicts.push(key.to_owned());
            o
        };
        decided.insert(key, value);
    }
    // Ours first, in ours' order, minus what theirs deleted.
    let mut blocks: Vec<Block> = ours
        .iter()
        .filter_map(|b| {
            decided
                .get(b.key.as_str())
                .copied()
                .flatten()
                .map(|text| Block {
                    key: b.key.clone(),
                    text: text.to_owned(),
                })
        })
        .collect();
    // Then what only theirs has (added or changed-by-them keys that ours lacks).
    for b in theirs {
        if om.contains_key(b.key.as_str()) {
            continue;
        }
        if let Some(Some(text)) = decided.get(b.key.as_str()) {
            let at = blocks
                .iter()
                .position(|x| order(&x.key, &b.key) == Ordering::Greater)
                .unwrap_or(blocks.len());
            blocks.insert(
                at,
                Block {
                    key: b.key.clone(),
                    text: (*text).to_owned(),
                },
            );
        }
    }
    Merged { blocks, conflicts }
}

/// A single value (a preamble, a section header) merged three ways; `Err` is a conflict and
/// holds ours.
pub fn merge_atom<'a>(base: &'a str, ours: &'a str, theirs: &'a str) -> Result<&'a str, &'a str> {
    if ours == theirs || theirs == base {
        Ok(ours)
    } else if ours == base {
        Ok(theirs)
    } else {
        Err(ours)
    }
}

pub fn natural(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}
