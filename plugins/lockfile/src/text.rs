// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The text lock files: `yarn.lock`, `Cargo.lock`, `pnpm-lock.yaml`.

use std::cmp::Ordering;

use crate::blocks::{self, Block, merge_atom, natural};

pub struct Outcome {
    pub text: String,
    pub conflicts: Vec<String>,
}

fn lines_of(text: &str) -> Vec<&str> {
    text.trim_end_matches('\n').split('\n').collect()
}

fn trim_blank(mut v: Vec<&str>) -> Vec<&str> {
    while v.last().is_some_and(|l| l.trim().is_empty()) {
        v.pop();
    }
    while v.first().is_some_and(|l| l.trim().is_empty()) {
        v.remove(0);
    }
    v
}

/// Version strings as numbers where they are numbers: `1.10.0` after `1.9.0`.
fn version_order(a: &str, b: &str) -> Ordering {
    let parts = |s: &str| -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    parts(a).cmp(&parts(b)).then_with(|| a.cmp(b))
}

// ---- Cargo.lock -----------------------------------------------------------------------------

struct Parsed {
    preamble: String,
    blocks: Vec<Block>,
}

fn toml_value(block: &[&str], key: &str) -> String {
    block
        .iter()
        .find_map(|l| {
            l.strip_prefix(key)
                .and_then(|r| r.trim_start().strip_prefix('='))
        })
        .map(|v| v.trim().trim_matches('"').to_owned())
        .unwrap_or_default()
}

fn parse_cargo(text: &str) -> Parsed {
    let lines = lines_of(text);
    let mut preamble = Vec::new();
    let mut chunks: Vec<Vec<&str>> = Vec::new();
    for l in lines {
        if l.starts_with('[') {
            chunks.push(vec![l]);
        } else if let Some(c) = chunks.last_mut() {
            c.push(l);
        } else {
            preamble.push(l);
        }
    }
    let blocks = chunks
        .into_iter()
        .map(|c| {
            let c = trim_blank(c);
            let key = if c[0] == "[[package]]" {
                // Sorted by name, then version; the source tells two crates of one name apart.
                format!(
                    "{}\u{0}{}\u{0}{}",
                    toml_value(&c, "name"),
                    toml_value(&c, "version"),
                    toml_value(&c, "source")
                )
            } else {
                format!("\u{ffff}{}", c[0])
            };
            Block {
                key,
                text: c.join("\n"),
            }
        })
        .collect();
    Parsed {
        preamble: trim_blank(preamble).join("\n"),
        blocks,
    }
}

fn cargo_order(a: &str, b: &str) -> Ordering {
    let mut pa = a.split('\u{0}');
    let mut pb = b.split('\u{0}');
    let (na, nb) = (pa.next().unwrap_or(""), pb.next().unwrap_or(""));
    na.cmp(nb)
        .then_with(|| version_order(pa.next().unwrap_or(""), pb.next().unwrap_or("")))
}

fn join_blocks(preamble: &str, blocks: &[Block]) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if !preamble.is_empty() {
        parts.push(preamble);
    }
    parts.extend(blocks.iter().map(|b| b.text.as_str()));
    format!("{}\n", parts.join("\n\n"))
}

fn show_key(key: &str) -> String {
    let mut p = key.trim_start_matches('\u{ffff}').split('\u{0}');
    match (p.next(), p.next()) {
        (Some(n), Some(v)) if !v.is_empty() => format!("{n} {v}"),
        (Some(n), _) => n.to_owned(),
        _ => key.to_owned(),
    }
}

pub fn cargo(base: &str, ours: &str, theirs: &str) -> Outcome {
    let (b, o, t) = (parse_cargo(base), parse_cargo(ours), parse_cargo(theirs));
    let mut conflicts = Vec::new();
    let pre = merge_atom(&b.preamble, &o.preamble, &t.preamble).unwrap_or_else(|ours| {
        conflicts.push("file header".to_owned());
        ours
    });
    let mut m = blocks::merge(&b.blocks, &o.blocks, &t.blocks, cargo_order);
    conflicts.extend(m.conflicts.iter().map(|k| show_key(k)));
    // A crate both sides moved to a different version is not two crates: keep ours.
    let names = |v: &[Block], name: &str| {
        v.iter()
            .filter(|b| b.key.split('\u{0}').next() == Some(name))
            .count()
    };
    let moved: Vec<String> = t
        .blocks
        .iter()
        .filter_map(|tb| {
            tb.key
                .split('\u{0}')
                .next()
                .filter(|n| !n.starts_with('\u{ffff}'))
        })
        .filter(|n| {
            names(&b.blocks, n) == 1 && names(&o.blocks, n) == 1 && names(&t.blocks, n) == 1
        })
        .filter(|n| {
            let key = |v: &[Block]| {
                v.iter()
                    .find(|x| x.key.split('\u{0}').next() == Some(*n))
                    .map(|x| x.key.clone())
            };
            let (bk, ok, tk) = (key(&b.blocks), key(&o.blocks), key(&t.blocks));
            bk != ok && bk != tk && ok != tk
        })
        .map(str::to_owned)
        .collect();
    for name in moved {
        let theirs_key = t
            .blocks
            .iter()
            .find(|x| x.key.split('\u{0}').next() == Some(name.as_str()))
            .map(|x| x.key.clone());
        m.blocks.retain(|x| Some(&x.key) != theirs_key.as_ref());
        conflicts.push(name);
    }
    Outcome {
        text: join_blocks(pre, &m.blocks),
        conflicts,
    }
}

// ---- yarn.lock ------------------------------------------------------------------------------

/// The first specifier of an entry's header: `"@scope/a@^1", a@^2:` → `@scope/a@^1`.
fn yarn_key(header: &str) -> String {
    header
        .trim_end_matches(':')
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('"')
        .to_owned()
}

fn parse_yarn(text: &str) -> Parsed {
    let mut blocks = Vec::new();
    let mut chunks: Vec<(usize, Vec<&str>)> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    let (mut offset, mut start) = (0usize, 0usize);
    for l in text.trim_end_matches('\n').split('\n') {
        if l.trim().is_empty() {
            if !cur.is_empty() {
                chunks.push((start, std::mem::take(&mut cur)));
            }
        } else {
            if cur.is_empty() {
                start = offset;
            }
            cur.push(l);
        }
        offset += l.len() + 1;
    }
    if !cur.is_empty() {
        chunks.push((start, cur));
    }
    // Everything before the first entry (the comment lines and the blank lines after them)
    // stays as it was.
    let mut preamble = String::new();
    for (at, c) in chunks {
        if blocks.is_empty() && c.iter().all(|l| l.starts_with('#')) {
            continue;
        }
        if blocks.is_empty() {
            preamble = text[..at].to_owned();
        }
        let key = if c[0].starts_with(' ') {
            format!("\u{ffff}{}", c[0])
        } else {
            yarn_key(c[0])
        };
        blocks.push(Block {
            key,
            text: c.join("\n"),
        });
    }
    Parsed { preamble, blocks }
}

pub fn yarn(base: &str, ours: &str, theirs: &str) -> Outcome {
    let (b, o, t) = (parse_yarn(base), parse_yarn(ours), parse_yarn(theirs));
    let mut conflicts = Vec::new();
    let pre = merge_atom(&b.preamble, &o.preamble, &t.preamble).unwrap_or_else(|ours| {
        conflicts.push("file header".to_owned());
        ours
    });
    let m = blocks::merge(&b.blocks, &o.blocks, &t.blocks, natural);
    conflicts.extend(
        m.conflicts
            .iter()
            .map(|k| k.trim_start_matches('\u{ffff}').trim().to_owned()),
    );
    let body: Vec<&str> = m.blocks.iter().map(|b| b.text.as_str()).collect();
    Outcome {
        text: format!("{pre}{}\n", body.join("\n\n")),
        conflicts,
    }
}

// ---- pnpm-lock.yaml -------------------------------------------------------------------------

const NESTED: [&str; 3] = ["importers", "packages", "snapshots"];

struct Chunk {
    key: String,
    /// The whole chunk, trailing blank lines trimmed.
    text: String,
    lines: Vec<String>,
}

fn parse_pnpm(text: &str) -> (String, Vec<Chunk>) {
    let mut preamble = Vec::new();
    let mut chunks: Vec<Vec<&str>> = Vec::new();
    for l in lines_of(text) {
        let top = !l.is_empty() && !l.starts_with(' ') && !l.starts_with('#');
        if top {
            chunks.push(vec![l]);
        } else if let Some(c) = chunks.last_mut() {
            c.push(l);
        } else {
            preamble.push(l);
        }
    }
    let chunks = chunks
        .into_iter()
        .map(|c| {
            let c = trim_blank(c);
            Chunk {
                key: c[0].split(':').next().unwrap_or("").trim().to_owned(),
                text: c.join("\n"),
                lines: c.iter().map(|s| (*s).to_owned()).collect(),
            }
        })
        .collect();
    (trim_blank(preamble).join("\n"), chunks)
}

/// The entries of a nested section: lines of indent 2 start one each.
fn pnpm_entries(c: &Chunk) -> Vec<Block> {
    let mut out: Vec<Vec<&str>> = Vec::new();
    for l in c.lines.iter().skip(1) {
        let indent = l.len() - l.trim_start().len();
        if !l.trim().is_empty() && indent == 2 {
            out.push(vec![l]);
        } else if let Some(e) = out.last_mut() {
            e.push(l);
        }
    }
    out.into_iter()
        .map(|e| {
            let e = trim_blank(e);
            Block {
                key: e[0].trim().to_owned(),
                text: e.join("\n"),
            }
        })
        .collect()
}

fn render_section(header: &str, entries: &[Block], blank_after_header: bool) -> String {
    let mut s = header.to_owned();
    for (i, e) in entries.iter().enumerate() {
        if blank_after_header || i > 0 {
            s.push('\n');
        }
        s.push('\n');
        s.push_str(&e.text);
    }
    s
}

pub fn pnpm(base: &str, ours: &str, theirs: &str) -> Outcome {
    let ((bp, bc), (op, oc), (tp, tc)) = (parse_pnpm(base), parse_pnpm(ours), parse_pnpm(theirs));
    let mut conflicts = Vec::new();
    let pre = merge_atom(&bp, &op, &tp).unwrap_or_else(|o| {
        conflicts.push("file header".to_owned());
        o
    });
    let find = |v: &'_ [Chunk], k: &str| v.iter().position(|c| c.key == k);
    let as_blocks = |v: &[Chunk]| {
        v.iter()
            .map(|c| Block {
                key: c.key.clone(),
                text: c.text.clone(),
            })
            .collect::<Vec<_>>()
    };
    let top = blocks::merge(&as_blocks(&bc), &as_blocks(&oc), &as_blocks(&tc), |_, _| {
        Ordering::Less
    });
    let mut parts = Vec::new();
    for block in top.blocks {
        let key = block.key.as_str();
        let conflicted = top.conflicts.iter().any(|k| k == key);
        if conflicted && NESTED.contains(&key) {
            let (b, o, t) = (find(&bc, key), find(&oc, key), find(&tc, key));
            if let (Some(o), Some(t)) = (o, t) {
                let be = b.map(|i| pnpm_entries(&bc[i])).unwrap_or_default();
                let m = blocks::merge(&be, &pnpm_entries(&oc[o]), &pnpm_entries(&tc[t]), natural);
                conflicts.extend(
                    m.conflicts
                        .iter()
                        .map(|k| format!("{key}: {}", k.trim_matches(['\'', '"', ':']))),
                );
                let blank = oc[o].lines.get(1).is_some_and(|l| l.trim().is_empty());
                parts.push(render_section(&oc[o].lines[0], &m.blocks, blank));
                continue;
            }
        }
        if conflicted {
            conflicts.push(key.to_owned());
        }
        parts.push(block.text);
    }
    let mut text = String::new();
    if !pre.is_empty() {
        text.push_str(pre);
        text.push_str("\n\n");
    }
    text.push_str(&parts.join("\n\n"));
    text.push('\n');
    Outcome { text, conflicts }
}
