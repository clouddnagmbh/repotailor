// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The `FileMerger` (seam N1) of the enabled merger plugins. One group: the repository root.
//! A file is claimed when a merger's pattern matches its path; the rest merges as Git merges.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use tk_git_types::{FileMerger, GroupFiles, GroupMerge};

use crate::Registry;

pub struct PluginMerger {
    registry: Arc<Registry>,
}

impl PluginMerger {
    pub fn new(registry: Arc<Registry>) -> Self {
        Self { registry }
    }
}

impl FileMerger for PluginMerger {
    fn groups(&self, paths: &[&str]) -> BTreeSet<String> {
        if paths.iter().any(|p| self.registry.merger_claims(p)) {
            BTreeSet::from([String::new()])
        } else {
            BTreeSet::new()
        }
    }

    fn claims(&self, rel: &str) -> bool {
        self.registry.merger_claims(rel)
    }

    fn merge(
        &self,
        base: &GroupFiles,
        ours: &GroupFiles,
        theirs: &GroupFiles,
    ) -> Option<GroupMerge> {
        let paths: BTreeSet<&String> = base
            .keys()
            .chain(ours.keys())
            .chain(theirs.keys())
            .collect();
        let mut out = GroupMerge::default();
        for path in paths {
            let (b, o, t) = (base.get(path), ours.get(path), theirs.get(path));
            out.paths.insert(path.clone());
            // One side only agrees with the base: the other side's version wins, no plugin.
            if o == t {
                if let Some(o) = o {
                    out.files.insert(path.clone(), o.clone());
                }
                continue;
            }
            if o == b {
                if let Some(t) = t {
                    out.files.insert(path.clone(), t.clone());
                }
                continue;
            }
            if t == b {
                if let Some(o) = o {
                    out.files.insert(path.clone(), o.clone());
                }
                continue;
            }
            // Both sides changed it. A file that is gone on a side, or not text, is Git's.
            let (Some(o), Some(t)) = (o, t) else {
                out.paths.remove(path);
                out.whole_file.insert(path.clone());
                continue;
            };
            let text = |bytes: &Vec<u8>| std::str::from_utf8(bytes).ok().map(str::to_owned);
            let (Some(ot), Some(tt)) = (text(o), text(t)) else {
                out.paths.remove(path);
                out.whole_file.insert(path.clone());
                continue;
            };
            let bt = b.and_then(text);
            match self.registry.merge_file(path, bt.as_deref(), &ot, &tt) {
                Some(reply) => match reply.merged {
                    Some(merged) => {
                        if !reply.conflicts.is_empty() {
                            out.conflicts.insert(path.clone(), reply.conflicts);
                        }
                        if let Some(hint) = reply.hint {
                            self.registry.notice(format!("{path}: {hint}"));
                        }
                        out.files.insert(path.clone(), merged.into_bytes());
                    }
                    None => {
                        out.paths.remove(path);
                        out.whole_file.insert(path.clone());
                    }
                },
                None => {
                    out.paths.remove(path);
                    out.whole_file.insert(path.clone());
                }
            }
        }
        // `whole_file` paths are Git's: they are not "decided".
        let _: &BTreeMap<_, _> = &out.conflicts;
        Some(out)
    }
}
