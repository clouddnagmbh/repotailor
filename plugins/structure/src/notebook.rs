// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Jupyter notebooks (`.ipynb`, nbformat 4) as a tree of cells. A cell is a node; its source is
//! compared line by line (children), its outputs and execution count are summarised in one
//! hidden node ("outputs changed"), the metadata is ignored except the kernel and the language.

use rpt_plugin_sdk::{StructureChange as C, StructureNode};
use serde_json::Value;

/// Above this many comparisons lines and cells are paired by position.
const LCS_CELLS: usize = 4_000_000;
/// Added and removed cells show this many lines.
const EXPAND: usize = 50;
const SHOWN: usize = 200;

struct Cell {
    id: Option<String>,
    kind: String,
    lines: Vec<String>,
    outputs: Vec<Value>,
    exec: Option<i64>,
}

impl Cell {
    fn key(&self) -> (String, String) {
        (self.kind.clone(), self.lines.join("\n"))
    }
}

struct Notebook {
    cells: Vec<Cell>,
    kernel: Option<String>,
    language: Option<String>,
}

fn source(v: Option<&Value>) -> Vec<String> {
    let text = match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect::<String>(),
        _ => String::new(),
    };
    if text.is_empty() {
        return Vec::new();
    }
    text.strip_suffix('\n')
        .unwrap_or(&text)
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned())
        .collect()
}

fn parse(text: &str) -> Result<Notebook, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("invalid notebook JSON: {e}"))?;
    let obj = v.as_object().ok_or("a notebook is a JSON object")?;
    let cells = match obj.get("cells") {
        None => Vec::new(),
        Some(Value::Array(a)) => a.iter().map(cell).collect::<Result<_, _>>()?,
        Some(_) => return Err("\"cells\" is not a list".into()),
    };
    let meta = obj.get("metadata");
    let text_at = |a: &str, b: &str| {
        meta.and_then(|m| m.get(a))
            .and_then(|m| m.get(b))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    Ok(Notebook {
        cells,
        kernel: text_at("kernelspec", "name"),
        language: text_at("language_info", "name"),
    })
}

fn cell(v: &Value) -> Result<Cell, String> {
    let o = v.as_object().ok_or("a cell is not an object")?;
    Ok(Cell {
        id: o.get("id").and_then(Value::as_str).map(str::to_owned),
        kind: o
            .get("cell_type")
            .and_then(Value::as_str)
            .unwrap_or("code")
            .to_owned(),
        lines: source(o.get("source")),
        outputs: o
            .get("outputs")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
        exec: o.get("execution_count").and_then(Value::as_i64),
    })
}

fn lcs<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    if a.is_empty() || b.is_empty() || a.len().saturating_mul(b.len()) > LCS_CELLS {
        return Vec::new();
    }
    let w = b.len() + 1;
    let mut t = vec![0u32; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            t[i * w + j] = if a[i] == b[j] {
                t[(i + 1) * w + j + 1] + 1
            } else {
                t[(i + 1) * w + j].max(t[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// The gaps between matched pairs, as (old range, new range).
fn gaps(
    pairs: &[(usize, usize)],
    na: usize,
    nb: usize,
) -> Vec<(std::ops::Range<usize>, std::ops::Range<usize>)> {
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    for &(pi, pj) in pairs.iter().chain(std::iter::once(&(na, nb))) {
        out.push((i..pi, j..pj));
        (i, j) = (pi + 1, pj + 1);
    }
    out
}

fn bare(change: C, label: String, address: String) -> StructureNode {
    StructureNode {
        change,
        label,
        address,
        old: None,
        new: None,
        before: None,
        after: None,
        children: Vec::new(),
        hidden: false,
    }
}

fn shown(line: &str) -> String {
    if line.chars().count() > SHOWN {
        let cut: String = line.chars().take(SHOWN - 1).collect();
        format!("{cut}…")
    } else {
        line.to_owned()
    }
}

fn label(n: usize, c: &Cell) -> String {
    format!("cell {} ({})", n + 1, c.kind)
}

fn whole(added: bool, n: usize, c: &Cell) -> StructureNode {
    let change = if added { C::Added } else { C::Removed };
    let mut node = bare(change, label(n, c), format!("/cells/{n}"));
    let summary = Some(format!(
        "{} line{}",
        c.lines.len(),
        if c.lines.len() == 1 { "" } else { "s" }
    ));
    if added {
        node.after = summary;
    } else {
        node.before = summary;
    }
    for (k, line) in c.lines.iter().take(EXPAND).enumerate() {
        let mut l = bare(
            change,
            format!("line {}", k + 1),
            format!("/cells/{n}/source/{k}"),
        );
        if added {
            l.after = Some(shown(line));
        } else {
            l.before = Some(shown(line));
        }
        node.children.push(l);
    }
    node
}

fn line_diff(n: usize, a: &[String], b: &[String]) -> Vec<StructureNode> {
    let mut out = Vec::new();
    for (go, gn) in gaps(&lcs(a, b), a.len(), b.len()) {
        let (go, gn): (Vec<usize>, Vec<usize>) = (go.collect(), gn.collect());
        for k in 0..go.len().max(gn.len()) {
            match (go.get(k), gn.get(k)) {
                (Some(&i), Some(&j)) => {
                    let mut l = bare(
                        C::Changed,
                        format!("line {}", j + 1),
                        format!("/cells/{n}/source/{j}"),
                    );
                    l.before = Some(shown(&a[i]));
                    l.after = Some(shown(&b[j]));
                    out.push(l);
                }
                (None, Some(&j)) => {
                    let mut l = bare(
                        C::Added,
                        format!("line {}", j + 1),
                        format!("/cells/{n}/source/{j}"),
                    );
                    l.after = Some(shown(&b[j]));
                    out.push(l);
                }
                (Some(&i), None) => {
                    let mut l = bare(
                        C::Removed,
                        format!("line {}", i + 1),
                        format!("/cells/{n}/source/{i}"),
                    );
                    l.before = Some(shown(&a[i]));
                    out.push(l);
                }
                (None, None) => {}
            }
        }
    }
    out
}

fn run_summary(c: &Cell) -> String {
    let n = c.outputs.len();
    let run = c.exec.map_or("not run".to_owned(), |e| format!("run {e}"));
    format!("{n} output{}, {run}", if n == 1 { "" } else { "s" })
}

/// The changes inside one cell present on both sides (empty when nothing differs).
fn inside(n: usize, o: &Cell, c: &Cell) -> Vec<StructureNode> {
    let mut out = Vec::new();
    if o.kind != c.kind {
        let mut t = bare(C::Changed, "type".into(), format!("/cells/{n}/cell_type"));
        t.before = Some(o.kind.clone());
        t.after = Some(c.kind.clone());
        out.push(t);
    }
    if o.lines != c.lines {
        out.extend(line_diff(n, &o.lines, &c.lines));
    }
    if o.outputs != c.outputs || o.exec != c.exec {
        let mut h = bare(
            C::Changed,
            "outputs changed".into(),
            format!("/cells/{n}/outputs"),
        );
        h.before = Some(run_summary(o));
        h.after = Some(run_summary(c));
        h.hidden = true;
        out.push(h);
    }
    out
}

fn same_cell(o: &Cell, c: &Cell) -> bool {
    o.kind == c.kind && o.lines == c.lines && o.outputs == c.outputs && o.exec == c.exec
}

/// Cells are matched by id when every cell on both sides has a unique one (nbformat 4.5),
/// otherwise by content. Returns (in order pairs, moved pairs, positional pairs).
#[allow(clippy::type_complexity)]
fn pair(
    a: &[Cell],
    b: &[Cell],
) -> (
    Vec<(usize, usize)>,
    Vec<(usize, usize)>,
    Vec<(usize, usize)>,
) {
    let unique = |s: &[Cell]| {
        let mut seen = std::collections::BTreeSet::new();
        s.iter()
            .all(|c| c.id.as_ref().is_some_and(|i| seen.insert(i.clone())))
    };
    let by_id = unique(a) && unique(b);
    let eq = |x: &Cell, y: &Cell| {
        if by_id {
            x.id == y.id
        } else {
            x.key() == y.key()
        }
    };
    // `lcs` needs `PartialEq` on the items: wrap the cells' match key.
    #[derive(PartialEq)]
    struct K(Vec<u8>);
    let key = |c: &Cell| {
        K(if by_id {
            c.id.clone().unwrap_or_default().into_bytes()
        } else {
            let (k, s) = c.key();
            format!("{k}\u{0}{s}").into_bytes()
        })
    };
    let (ka, kb): (Vec<K>, Vec<K>) = (a.iter().map(key).collect(), b.iter().map(key).collect());
    let pairs = lcs(&ka, &kb);
    let mut left_old = Vec::new();
    let mut left_new = Vec::new();
    for (go, gn) in gaps(&pairs, a.len(), b.len()) {
        left_old.extend(go);
        left_new.extend(gn);
    }
    let mut moved = Vec::new();
    for &j in &left_new.clone() {
        if let Some(pos) = left_old.iter().position(|&i| eq(&a[i], &b[j])) {
            moved.push((left_old.remove(pos), j));
            left_new.retain(|&x| x != j);
        }
    }
    // What is left on both sides between the same matched pairs is the same cell, edited
    // (content mode only; with ids a new id is a new cell).
    let mut edited = Vec::new();
    if !by_id {
        for (go, gn) in gaps(&pairs, a.len(), b.len()) {
            let go: Vec<usize> = go.filter(|i| left_old.contains(i)).collect();
            let gn: Vec<usize> = gn.filter(|j| left_new.contains(j)).collect();
            for (&i, &j) in go.iter().zip(&gn) {
                edited.push((i, j));
            }
        }
    }
    (pairs, moved, edited)
}

fn kernel_nodes(o: Option<&Notebook>, n: Option<&Notebook>) -> Vec<StructureNode> {
    let mut out = Vec::new();
    for (name, addr, get) in [
        (
            "kernel",
            "/metadata/kernelspec/name",
            (|x: &Notebook| x.kernel.clone()) as fn(&Notebook) -> Option<String>,
        ),
        (
            "language",
            "/metadata/language_info/name",
            |x: &Notebook| x.language.clone(),
        ),
    ] {
        let (a, b) = (o.and_then(get), n.and_then(get));
        if a != b {
            let change = match (&a, &b) {
                (None, _) => C::Added,
                (_, None) => C::Removed,
                _ => C::Changed,
            };
            let mut k = bare(change, name.into(), addr.into());
            k.before = a.map(|s| format!("{s:?}"));
            k.after = b.map(|s| format!("{s:?}"));
            out.push(k);
        }
    }
    out
}

/// The structure diff of two notebooks; `None` is a side where the file does not exist.
pub fn diff(old: Option<&str>, new: Option<&str>) -> Result<Vec<StructureNode>, String> {
    let (o, n) = (
        old.map(parse)
            .transpose()
            .map_err(|e| format!("before: {e}"))?,
        new.map(parse)
            .transpose()
            .map_err(|e| format!("after: {e}"))?,
    );
    let empty = Notebook {
        cells: Vec::new(),
        kernel: None,
        language: None,
    };
    let (a, b) = (
        o.as_ref().map_or(&empty.cells[..], |x| &x.cells[..]),
        n.as_ref().map_or(&empty.cells[..], |x| &x.cells[..]),
    );
    let (pairs, moved, edited) = pair(a, b);
    let mut changed: Vec<(usize, StructureNode)> = Vec::new();
    let mut matched_old = std::collections::BTreeSet::new();
    let mut matched_new = std::collections::BTreeSet::new();
    for &(i, j) in pairs.iter().chain(&moved).chain(&edited) {
        matched_old.insert(i);
        matched_new.insert(j);
        let kids = inside(j, &a[i], &b[j]);
        let is_move = moved.contains(&(i, j));
        if kids.is_empty() && !is_move {
            continue;
        }
        if kids.is_empty() && same_cell(&a[i], &b[j]) {
            let mut m = bare(C::Moved, label(j, &b[j]), format!("/cells/{j}"));
            m.before = Some(format!("/cells/{i}"));
            changed.push((j, m));
            continue;
        }
        let mut c = bare(C::Changed, label(j, &b[j]), format!("/cells/{j}"));
        c.children = kids;
        changed.push((j, c));
    }
    for (j, c) in b.iter().enumerate() {
        if !matched_new.contains(&j) {
            changed.push((j, whole(true, j, c)));
        }
    }
    changed.sort_by_key(|(j, _)| *j);
    let mut out = kernel_nodes(o.as_ref(), n.as_ref());
    out.extend(changed.into_iter().map(|(_, n)| n));
    for (i, c) in a.iter().enumerate() {
        if !matched_old.contains(&i) {
            out.push(whole(false, i, c));
        }
    }
    Ok(out)
}
