// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The neutral model of the four SAP formats and the one diff over it.
//!
//! Every format is read into a list of [`Item`]s. An item has a `key` that identifies it among
//! its siblings, `own` (its own content, normalised so layout does not count), `raw` (its source
//! text, layout included) and children. Equal `own` with different `raw` is a `reformatted`
//! change; the same key in another place of the sibling order is `moved`.

use std::collections::HashMap;

use rpt_plugin_sdk::{LineRange, StructureChange as C, StructureNode};

/// Added and removed containers show this many children.
const EXPAND: usize = 50;
/// Longest text in `before` / `after`.
const PREVIEW: usize = 200;

#[derive(Debug, Clone, Default)]
pub struct Item {
    pub key: String,
    pub label: String,
    pub own: String,
    pub raw: String,
    pub lines: (u32, u32),
    /// Whether the position among siblings is meaningful (a different position is `moved`).
    pub ordered: bool,
    pub children: Vec<Item>,
}

impl Item {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        let key = key.into();
        Self {
            label: label.into(),
            key,
            ordered: true,
            lines: (1, 1),
            ..Self::default()
        }
    }
}

/// Makes the keys of a sibling list unique: a second `x` becomes `x#2`.
pub fn dedupe(items: &mut [Item]) {
    let mut seen: HashMap<String, u32> = HashMap::new();
    for item in items {
        let n = seen.entry(item.key.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            item.key = format!("{}#{n}", item.key);
        }
    }
}

fn range(i: &Item) -> Option<LineRange> {
    Some(LineRange {
        start: i.lines.0,
        end: i.lines.1.max(i.lines.0),
    })
}

fn preview(s: &str) -> Option<String> {
    if s.is_empty() {
        return None;
    }
    let mut out: String = s.chars().take(PREVIEW).collect();
    if s.chars().count() > PREVIEW {
        out.push('…');
    }
    Some(out)
}

fn pointer(addr: &str, key: &str) -> String {
    format!("{addr}/{}", key.replace('~', "~0").replace('/', "~1"))
}

fn node(change: C, i: &Item, addr: &str) -> StructureNode {
    StructureNode {
        change,
        label: i.label.clone(),
        address: addr.to_owned(),
        old: None,
        new: None,
        before: None,
        after: None,
        children: Vec::new(),
        hidden: false,
    }
}

fn whole(added: bool, i: &Item, addr: &str, depth: usize) -> StructureNode {
    let mut n = node(if added { C::Added } else { C::Removed }, i, addr);
    let text = preview(&i.own);
    if added {
        n.new = range(i);
        n.after = text;
    } else {
        n.old = range(i);
        n.before = text;
    }
    if depth > 0 {
        n.children = i
            .children
            .iter()
            .take(EXPAND)
            .map(|c| whole(added, c, &pointer(addr, &c.key), depth - 1))
            .collect();
    }
    n
}

/// The longest increasing subsequence of `seq`: which of the matched items kept their order.
fn stable(seq: &[usize]) -> Vec<bool> {
    let mut tails: Vec<usize> = Vec::new(); // index into seq
    let mut prev = vec![usize::MAX; seq.len()];
    for (i, &v) in seq.iter().enumerate() {
        let at = tails.partition_point(|&t| seq[t] < v);
        if at > 0 {
            prev[i] = tails[at - 1];
        }
        if at == tails.len() {
            tails.push(i);
        } else {
            tails[at] = i;
        }
    }
    let mut keep = vec![false; seq.len()];
    let mut cur = tails.last().copied();
    while let Some(i) = cur {
        keep[i] = true;
        cur = (prev[i] != usize::MAX).then_some(prev[i]);
    }
    keep
}

/// The structure diff of two sibling lists; unchanged items are left out.
pub fn diff_list(old: &[Item], new: &[Item], addr: &str) -> Vec<StructureNode> {
    let by_key: HashMap<&str, usize> = old
        .iter()
        .enumerate()
        .map(|(i, o)| (o.key.as_str(), i))
        .collect();
    let matched: Vec<(usize, Option<usize>)> = new
        .iter()
        .enumerate()
        .map(|(j, n)| (j, by_key.get(n.key.as_str()).copied()))
        .collect();
    let order: Vec<usize> = matched.iter().filter_map(|(_, o)| *o).collect();
    let keep = stable(&order);
    let mut seen = 0;
    let mut used = vec![false; old.len()];
    let mut out = Vec::new();
    for (j, o) in matched {
        let n = &new[j];
        let at = pointer(addr, &n.key);
        let Some(i) = o else {
            out.push(whole(true, n, &at, 1));
            continue;
        };
        used[i] = true;
        let in_order = keep[seen];
        seen += 1;
        let changed = diff_item(&old[i], n, addr);
        if !in_order && n.ordered && old[i].ordered {
            match changed {
                None => out.push(moved(&old[i], n, &at, addr)),
                Some(c) if c.change == C::Reformatted => out.push(moved(&old[i], n, &at, addr)),
                Some(c) => out.push(c),
            }
        } else {
            out.extend(changed);
        }
    }
    for (i, o) in old.iter().enumerate() {
        if !used[i] {
            out.push(whole(false, o, &pointer(addr, &o.key), 1));
        }
    }
    out
}

fn moved(o: &Item, n: &Item, at: &str, parent: &str) -> StructureNode {
    let mut m = node(C::Moved, n, at);
    m.before = Some(pointer(parent, &o.key));
    m.old = range(o);
    m.new = range(n);
    m.after = preview(&n.own);
    m
}

/// The change of one item present on both sides; `None` when nothing differs at all.
fn diff_item(o: &Item, n: &Item, parent: &str) -> Option<StructureNode> {
    let addr = pointer(parent, &n.key);
    let children = diff_list(&o.children, &n.children, &addr);
    let head = o.own != n.own;
    if !head && children.is_empty() {
        if o.raw == n.raw {
            return None;
        }
        return Some(reformatted(o, n, &addr));
    }
    if !head && children.iter().all(|c| c.change == C::Reformatted) {
        return Some(reformatted(o, n, &addr));
    }
    let mut c = node(C::Changed, n, &addr);
    c.old = range(o);
    c.new = range(n);
    if head {
        c.before = preview(&o.own);
        c.after = preview(&n.own);
    }
    c.children = children;
    Some(c)
}

fn reformatted(o: &Item, n: &Item, addr: &str) -> StructureNode {
    let mut c = node(C::Reformatted, n, addr);
    c.old = range(o);
    c.new = range(n);
    c
}

/// The diff of two files; `None` is a side where the file does not exist.
pub fn diff_files(old: &[Item], new: &[Item]) -> Vec<StructureNode> {
    diff_list(old, new, "")
}

/// Collapses runs of white space to one blank.
pub fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Line numbers of byte offsets.
pub struct Lines(Vec<usize>);

impl Lines {
    pub fn new(text: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Self(starts)
    }

    pub fn line(&self, offset: usize) -> u32 {
        self.0.partition_point(|&s| s <= offset) as u32
    }
}
