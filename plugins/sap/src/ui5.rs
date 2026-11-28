// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! UI5 XML views and fragments (`*.view.xml`, `*.fragment.xml`): the tree of controls. A control
//! is addressed by its `id` (`#saveButton`), else by its path (`Button[2]` among the controls of
//! that name without an id). Prefixes are resolved to the library namespace, so `<m:Button>` and
//! `<Button>` with `xmlns="sap.m"` are the same control. Attributes (bindings included) are
//! children of their control; attribute order, quote style and layout are not changes.

use crate::model::{Item, dedupe, squash};
use crate::xml::{self, Elem};

pub fn parse(text: &str) -> Result<Vec<Item>, String> {
    let root = xml::parse(text)?;
    Ok(vec![control(&root, 1)])
}

/// `sap.m.Button` for a prefixed or default-namespace element; aggregations (`content`,
/// `items`) keep their local name.
fn resolve_element(e: &Elem) -> String {
    let (prefix, local) = e.name.split_once(':').unwrap_or(("", e.name.as_str()));
    if local.starts_with(|c: char| c.is_lowercase()) {
        return local.to_owned();
    }
    match e.namespace(prefix) {
        Some(ns) if !ns.is_empty() => qualify(ns, local, '.'),
        _ => e.name.clone(),
    }
}

fn qualify(ns: &str, local: &str, sep: char) -> String {
    if ns.contains([':', '/']) {
        format!("{{{ns}}}{local}")
    } else {
        format!("{ns}{sep}{local}")
    }
}

fn resolve_attribute(e: &Elem, name: &str) -> String {
    match name.split_once(':') {
        Some((p, local)) => match e.namespace(p) {
            Some(ns) => qualify(ns, local, ':'),
            None => name.to_owned(),
        },
        None => name.to_owned(),
    }
}

/// Drops the white space around the punctuation of a binding (`{ path : 'x' , y : 1 }`), keeping
/// quoted text as it is.
pub fn normalize_value(v: &str) -> String {
    let v = squash(v);
    if !v.starts_with('{') && !v.contains("{=") && !v.contains("{{") && !v.contains(" {") {
        return v;
    }
    let mut out = String::new();
    let mut quote: Option<char> = None;
    let chars: Vec<char> = v.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        match quote {
            Some(q) => {
                out.push(c);
                if c == q && chars.get(i.wrapping_sub(1)) != Some(&'\\') {
                    quote = None;
                }
            }
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                out.push(c);
            }
            None if c == ' ' => {
                let before = out.chars().last();
                let after = chars.get(i + 1).copied();
                let tight = |x: Option<char>| matches!(x, Some('{' | '}' | ',' | ':' | '[' | ']'));
                if !(tight(before) || tight(after)) {
                    out.push(c);
                }
            }
            None => out.push(c),
        }
    }
    out
}

fn control(e: &Elem, index: usize) -> Item {
    let label = resolve_element(e);
    let id = e
        .attrs
        .iter()
        .find(|(k, _)| k == "id")
        .map(|(_, v)| v.as_str());
    let key = match id {
        Some(id) => format!("#{id}"),
        None => format!("{label}[{index}]"),
    };
    let shown = match id {
        Some(id) => format!("{label} #{id}"),
        None => label.clone(),
    };
    let mut item = Item::new(key, shown);
    item.own = label;
    item.raw = e.raw.clone();
    item.lines = e.lines;

    let mut attrs: Vec<Item> = e
        .attrs
        .iter()
        .filter(|(k, _)| k != "id" && k != "xmlns" && !k.starts_with("xmlns:"))
        .map(|(k, v)| {
            let name = resolve_attribute(e, k);
            let mut a = Item::new(format!("@{name}"), name);
            a.own = normalize_value(v);
            a.raw = v.clone();
            a.lines = (e.lines.0, e.lines.0);
            a.ordered = false;
            a
        })
        .collect();
    dedupe(&mut attrs);
    item.children = attrs;
    if !e.text.is_empty() {
        let mut t = Item::new("#text", "text");
        t.own = squash(&e.text);
        t.raw = e.text.clone();
        t.lines = e.lines;
        item.children.push(t);
    }
    let mut seen: Vec<(String, usize)> = Vec::new();
    let mut kids = Vec::new();
    for child in &e.children {
        let has_id = child.attrs.iter().any(|(k, _)| k == "id");
        let name = resolve_element(child);
        let n = if has_id {
            0
        } else {
            match seen.iter_mut().find(|(l, _)| *l == name) {
                Some((_, n)) => {
                    *n += 1;
                    *n
                }
                None => {
                    seen.push((name, 1));
                    1
                }
            }
        };
        kids.push(control(child, n));
    }
    dedupe(&mut kids);
    item.children.extend(kids);
    item
}
