// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The structure diff of two [`Tree`]s: keys, elements and rows added, removed, changed and
//! moved. Unchanged nodes are left out.

use rpt_plugin_sdk::{LineRange, StructureChange as C, StructureNode};

use crate::tree::{Kind, Tree};

/// What was added and removed whole, to find what only moved to another place.
#[derive(Default)]
struct Cx<'a> {
    added: Vec<(String, &'a Tree)>,
    removed: Vec<(String, &'a Tree)>,
}

const ID_KEYS: [&str; 6] = ["id", "name", "key", "path", "@id", "@name"];
/// Above this many comparisons the middle of an array is paired by position.
const LCS_CELLS: usize = 4_000_000;
/// Added and removed containers show this many children.
const EXPAND: usize = 50;

fn range(t: &Tree) -> Option<LineRange> {
    t.lines.map(|(start, end)| LineRange { start, end })
}

fn pointer(addr: &str, key: &str) -> String {
    format!("{addr}/{}", key.replace('~', "~0").replace('/', "~1"))
}

fn bare(change: C, label: &str, addr: &str) -> StructureNode {
    StructureNode {
        change,
        label: label.to_owned(),
        address: addr.to_owned(),
        old: None,
        new: None,
        before: None,
        after: None,
        children: Vec::new(),
        hidden: false,
    }
}

fn kids<'a>(t: &'a Tree, addr: &str) -> Vec<(String, String, &'a Tree)> {
    match &t.kind {
        Kind::Obj(f) => f
            .iter()
            .map(|(k, v)| (k.clone(), pointer(addr, k), v))
            .collect(),
        Kind::Arr(a) => a
            .iter()
            .enumerate()
            .map(|(i, v)| (format!("[{i}]"), format!("{addr}/{i}"), v))
            .collect(),
        _ => Vec::new(),
    }
}

/// An added (`added`) or removed key, element or row, with its first children.
fn whole<'a>(cx: &mut Cx<'a>, added: bool, label: &str, addr: &str, t: &'a Tree) -> StructureNode {
    if added {
        cx.added.push((addr.to_owned(), t));
    } else {
        cx.removed.push((addr.to_owned(), t));
    }
    let mut n = bare(if added { C::Added } else { C::Removed }, label, addr);
    let text = Some(t.preview());
    if added {
        n.new = range(t);
        n.after = text;
    } else {
        n.old = range(t);
        n.before = text;
    }
    for (l, a, child) in kids(t, addr).into_iter().take(EXPAND) {
        if added {
            cx.added.push((a.clone(), child));
        } else {
            cx.removed.push((a.clone(), child));
        }
        let mut c = bare(n.change, &l, &a);
        if added {
            c.new = range(child);
            c.after = Some(child.preview());
        } else {
            c.old = range(child);
            c.before = Some(child.preview());
        }
        n.children.push(c);
    }
    n
}

fn moved(label: &str, addr: &str, from: &str, old: &Tree, new: &Tree) -> StructureNode {
    let mut n = bare(C::Moved, label, addr);
    n.before = Some(from.to_owned());
    n.old = range(old);
    n.new = range(new);
    n.after = Some(new.preview());
    n
}

/// The structure diff of a file; `None` is a side where the file does not exist.
pub fn diff(old: Option<&Tree>, new: Option<&Tree>) -> Vec<StructureNode> {
    let mut cx = Cx::default();
    let nodes = match (old, new) {
        (None, None) => Vec::new(),
        (None, Some(n)) => vec![whole(&mut cx, true, "(file)", "", n)],
        (Some(o), None) => vec![whole(&mut cx, false, "(file)", "", o)],
        (Some(o), Some(n)) => match node(&mut cx, "(file)", "", o, n) {
            Some(top)
                if matches!(o.kind, Kind::Obj(_) | Kind::Arr(_))
                    && matches!(n.kind, Kind::Obj(_) | Kind::Arr(_)) =>
            {
                top.children
            }
            Some(top) => vec![top],
            None => Vec::new(),
        },
    };
    pair_moves(&cx, nodes)
}

/// Something removed in one place and added in another, equal, only moved.
fn pair_moves(cx: &Cx<'_>, nodes: Vec<StructureNode>) -> Vec<StructureNode> {
    let significant = |t: &Tree| match &t.kind {
        Kind::Obj(_) | Kind::Arr(_) => true,
        Kind::Str(s) => s.chars().count() >= 12,
        _ => false,
    };
    let mut free: Vec<&(String, &Tree)> =
        cx.removed.iter().filter(|(_, t)| significant(t)).collect();
    let mut as_moved = std::collections::BTreeMap::new();
    let mut drop = std::collections::BTreeSet::new();
    for (addr, t) in cx.added.iter().filter(|(_, t)| significant(t)) {
        if let Some(pos) = free.iter().position(|(_, r)| r.same(t)) {
            let (from, old) = free.remove(pos);
            as_moved.insert(addr.clone(), (from.clone(), range(old)));
            drop.insert(from.clone());
        }
    }
    if as_moved.is_empty() {
        return nodes;
    }
    fn apply(
        nodes: Vec<StructureNode>,
        as_moved: &std::collections::BTreeMap<String, (String, Option<LineRange>)>,
        drop: &std::collections::BTreeSet<String>,
    ) -> Vec<StructureNode> {
        nodes
            .into_iter()
            .filter_map(|mut n| {
                match n.change {
                    C::Added => {
                        if let Some((from, old)) = as_moved.get(&n.address) {
                            n.change = C::Moved;
                            n.before = Some(from.clone());
                            n.old = *old;
                            n.children.clear();
                        }
                    }
                    C::Removed if drop.contains(&n.address) => return None,
                    _ => {}
                }
                let had_children = !n.children.is_empty();
                n.children = apply(std::mem::take(&mut n.children), as_moved, drop);
                if had_children && n.children.is_empty() && n.change == C::Changed {
                    return None;
                }
                Some(n)
            })
            .collect()
    }
    apply(nodes, &as_moved, &drop)
}

fn node<'a>(
    cx: &mut Cx<'a>,
    label: &str,
    addr: &str,
    o: &'a Tree,
    n: &'a Tree,
) -> Option<StructureNode> {
    let children = match (&o.kind, &n.kind) {
        (Kind::Obj(a), Kind::Obj(b)) => object(cx, addr, a, b),
        (Kind::Arr(a), Kind::Arr(b)) => array(cx, addr, o, n, a, b),
        _ => {
            if o.same(n) {
                return None;
            }
            let mut c = bare(C::Changed, label, addr);
            c.old = range(o);
            c.new = range(n);
            c.before = Some(o.preview());
            c.after = Some(n.preview());
            return Some(c);
        }
    };
    if children.is_empty() {
        return None;
    }
    let mut c = bare(C::Changed, label, addr);
    c.old = range(o);
    c.new = range(n);
    c.children = children;
    Some(c)
}

/// Key order is layout, not a change: keys are matched by name.
fn object<'a>(
    cx: &mut Cx<'a>,
    addr: &str,
    a: &'a [(String, Tree)],
    b: &'a [(String, Tree)],
) -> Vec<StructureNode> {
    let find = |list: &[(String, Tree)], k: &str| list.iter().position(|(x, _)| x == k);
    let mut out = Vec::new();
    for (key, nv) in b {
        let at = pointer(addr, key);
        match find(a, key) {
            Some(i) => out.extend(node(cx, key, &at, &a[i].1, nv)),
            None => out.push(whole(cx, true, key, &at, nv)),
        }
    }
    for (key, ov) in a {
        if find(b, key).is_none() {
            out.push(whole(cx, false, key, &pointer(addr, key), ov));
        }
    }
    out
}

/// Which field identifies the records of both arrays, if one does.
fn identity(ot: &Tree, nt: &Tree, a: &[Tree], b: &[Tree]) -> Option<String> {
    let unique = |k: &str, side: &[Tree]| {
        let mut seen = std::collections::BTreeSet::new();
        side.iter()
            .all(|t| t.field(k).is_some_and(|v| seen.insert(v)))
    };
    if a.is_empty() && b.is_empty() {
        return None;
    }
    let hinted = nt.id_key.iter().chain(ot.id_key.iter()).map(String::as_str);
    hinted
        .chain(ID_KEYS)
        .find(|k| unique(k, a) && unique(k, b))
        .map(str::to_owned)
}

fn array<'a>(
    cx: &mut Cx<'a>,
    addr: &str,
    ot: &Tree,
    nt: &Tree,
    a: &'a [Tree],
    b: &'a [Tree],
) -> Vec<StructureNode> {
    if let Some(key) = identity(ot, nt, a, b) {
        return by_identity(cx, addr, &key, a, b);
    }
    let (ha, hb): (Vec<u64>, Vec<u64>) = (
        a.iter().map(Tree::key).collect(),
        b.iter().map(Tree::key).collect(),
    );
    let pairs = lcs(&ha, &hb);
    // Leftovers between the matched pairs, as (old range, new range).
    let mut gaps = Vec::new();
    let (mut i, mut j) = (0, 0);
    for &(pi, pj) in pairs.iter().chain(std::iter::once(&(a.len(), b.len()))) {
        gaps.push((i..pi, j..pj));
        (i, j) = (pi + 1, pj + 1);
    }
    let mut left_old: Vec<usize> = gaps.iter().flat_map(|(o, _)| o.clone()).collect();
    let mut left_new: Vec<usize> = gaps.iter().flat_map(|(_, n)| n.clone()).collect();
    // The same element on both leftover lists moved.
    let mut moves = Vec::new();
    for &j in &left_new.clone() {
        if let Some(pos) = left_old.iter().position(|&i| a[i].same(&b[j])) {
            moves.push((left_old.remove(pos), j));
        }
    }
    left_new.retain(|j| !moves.iter().any(|&(_, m)| m == *j));
    let mut out = Vec::new();
    for (go, gn) in gaps {
        let go: Vec<usize> = go.filter(|i| left_old.contains(i)).collect();
        let gn: Vec<usize> = gn.filter(|j| left_new.contains(j)).collect();
        for k in 0..go.len().max(gn.len()) {
            match (go.get(k), gn.get(k)) {
                (Some(&i), Some(&j)) => {
                    out.extend(node(
                        cx,
                        &format!("[{j}]"),
                        &format!("{addr}/{j}"),
                        &a[i],
                        &b[j],
                    ));
                }
                (None, Some(&j)) => out.push(whole(
                    cx,
                    true,
                    &format!("[{j}]"),
                    &format!("{addr}/{j}"),
                    &b[j],
                )),
                (Some(&i), None) => out.push(whole(
                    cx,
                    false,
                    &format!("[{i}]"),
                    &format!("{addr}/{i}"),
                    &a[i],
                )),
                (None, None) => {}
            }
        }
    }
    for (i, j) in moves {
        out.push(moved(
            &format!("[{j}]"),
            &format!("{addr}/{j}"),
            &format!("{addr}/{i}"),
            &a[i],
            &b[j],
        ));
    }
    out.sort_by_key(|n| {
        n.address
            .rsplit('/')
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(usize::MAX)
    });
    out
}

fn by_identity<'a>(
    cx: &mut Cx<'a>,
    addr: &str,
    key: &str,
    a: &'a [Tree],
    b: &'a [Tree],
) -> Vec<StructureNode> {
    let id = |t: &Tree| t.field(key).unwrap_or_default();
    let label = |t: &Tree| format!("[{key}={}]", id(t));
    let mut out = Vec::new();
    // Order of the records both sides have, to find moves.
    let common_old: Vec<usize> = (0..a.len())
        .filter(|&i| b.iter().any(|t| id(t) == id(&a[i])))
        .collect();
    let common_new: Vec<usize> = (0..b.len())
        .filter(|&j| a.iter().any(|t| id(t) == id(&b[j])))
        .collect();
    let (ha, hb): (Vec<u64>, Vec<u64>) = (
        common_old.iter().map(|&i| str_key(&id(&a[i]))).collect(),
        common_new.iter().map(|&j| str_key(&id(&b[j]))).collect(),
    );
    let pairs = lcs(&ha, &hb);
    let stays: std::collections::BTreeSet<String> =
        pairs.iter().map(|&(x, _)| id(&a[common_old[x]])).collect();
    for (j, nv) in b.iter().enumerate() {
        let at = format!("{addr}/{j}");
        match a.iter().position(|t| id(t) == id(nv)) {
            Some(i) => {
                let ov = &a[i];
                if !stays.contains(&id(nv)) && ov.same(nv) {
                    out.push(moved(&label(nv), &at, &format!("{addr}/{i}"), ov, nv));
                } else {
                    out.extend(node(cx, &label(nv), &at, ov, nv));
                }
            }
            None => out.push(whole(cx, true, &label(nv), &at, nv)),
        }
    }
    for (i, ov) in a.iter().enumerate() {
        if !b.iter().any(|t| id(t) == id(ov)) {
            out.push(whole(cx, false, &label(ov), &format!("{addr}/{i}"), ov));
        }
    }
    out
}

fn str_key(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Longest common subsequence of two sequences (by key) as index pairs. Long middles (after
/// trimming equal ends) are lined up on the keys that occur once on both sides (patience
/// diff) and the stretches between them are done the same way.
fn lcs(a: &[u64], b: &[u64]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    lcs_range(a, b, 0..a.len(), 0..b.len(), &mut out);
    out
}

fn lcs_range(
    a: &[u64],
    b: &[u64],
    mut ra: std::ops::Range<usize>,
    mut rb: std::ops::Range<usize>,
    out: &mut Vec<(usize, usize)>,
) {
    while !ra.is_empty() && !rb.is_empty() && a[ra.start] == b[rb.start] {
        out.push((ra.start, rb.start));
        ra.start += 1;
        rb.start += 1;
    }
    let mut tail = Vec::new();
    while !ra.is_empty() && !rb.is_empty() && a[ra.end - 1] == b[rb.end - 1] {
        ra.end -= 1;
        rb.end -= 1;
        tail.push((ra.end, rb.end));
    }
    let (n, m) = (ra.len(), rb.len());
    if n > 0 && m > 0 {
        if n.saturating_mul(m) <= LCS_CELLS {
            dp(a, b, &ra, &rb, out);
        } else {
            patience(a, b, ra, rb, out);
        }
    }
    out.extend(tail.into_iter().rev());
}

fn dp(
    a: &[u64],
    b: &[u64],
    ra: &std::ops::Range<usize>,
    rb: &std::ops::Range<usize>,
    out: &mut Vec<(usize, usize)>,
) {
    let (n, m) = (ra.len(), rb.len());
    let w = m + 1;
    let mut table = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i * w + j] = if a[ra.start + i] == b[rb.start + j] {
                table[(i + 1) * w + j + 1] + 1
            } else {
                table[(i + 1) * w + j].max(table[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[ra.start + i] == b[rb.start + j] {
            out.push((ra.start + i, rb.start + j));
            i += 1;
            j += 1;
        } else if table[(i + 1) * w + j] >= table[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
}

fn patience(
    a: &[u64],
    b: &[u64],
    ra: std::ops::Range<usize>,
    rb: std::ops::Range<usize>,
    out: &mut Vec<(usize, usize)>,
) {
    use std::collections::HashMap;
    let mut count: HashMap<u64, (u32, usize, u32, usize)> = HashMap::new();
    for i in ra.clone() {
        let e = count.entry(a[i]).or_insert((0, i, 0, 0));
        e.0 += 1;
    }
    for j in rb.clone() {
        if let Some(e) = count.get_mut(&b[j]) {
            e.2 += 1;
            e.3 = j;
        }
    }
    // Anchors in old order, as (old, new), then the longest run that is also rising in new.
    let anchors: Vec<(usize, usize)> = ra
        .clone()
        .filter_map(|i| {
            let (ca, _, cb, j) = count[&a[i]];
            (ca == 1 && cb == 1).then_some((i, j))
        })
        .collect();
    let mut tails: Vec<usize> = Vec::new(); // index into anchors of the smallest tail per length
    let mut prev: Vec<Option<usize>> = vec![None; anchors.len()];
    for (k, &(_, j)) in anchors.iter().enumerate() {
        let pos = tails.partition_point(|&t| anchors[t].1 < j);
        prev[k] = pos.checked_sub(1).map(|p| tails[p]);
        if pos == tails.len() {
            tails.push(k);
        } else {
            tails[pos] = k;
        }
    }
    let mut chain = Vec::new();
    let mut cur = tails.last().copied();
    while let Some(k) = cur {
        chain.push(anchors[k]);
        cur = prev[k];
    }
    chain.reverse();
    if chain.is_empty() {
        return;
    }
    let (mut ia, mut ib) = (ra.start, rb.start);
    for (i, j) in chain {
        lcs_range(a, b, ia..i, ib..j, out);
        out.push((i, j));
        ia = i + 1;
        ib = j + 1;
    }
    lcs_range(a, b, ia..ra.end, ib..rb.end, out);
}
