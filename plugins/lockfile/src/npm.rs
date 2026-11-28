// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! `package-lock.json` (and `npm-shrinkwrap.json`): a three-way merge of the JSON where the
//! entries of `packages` and `dependencies` are the units.

use serde_json::{Map, Value};

use crate::blocks::natural;

pub struct Outcome {
    pub text: String,
    pub conflicts: Vec<String>,
}

/// Where the merge looks inside a value instead of taking it whole.
fn recurse(path: &[String]) -> bool {
    let p: Vec<&str> = path.iter().map(String::as_str).collect();
    matches!(
        p.as_slice(),
        [] | ["packages"]
            | ["dependencies"]
            | ["packages", ""]
            | [
                "packages",
                "",
                "dependencies" | "devDependencies" | "peerDependencies" | "optionalDependencies"
            ]
    )
}

fn merge_value(
    path: &mut Vec<String>,
    b: Option<&Value>,
    o: Option<&Value>,
    t: Option<&Value>,
    conflicts: &mut Vec<String>,
) -> Option<Value> {
    if o == t || t == b {
        return o.cloned();
    }
    if o == b {
        return t.cloned();
    }
    if let (Some(Value::Object(om)), Some(Value::Object(tm))) = (o, t)
        && recurse(path)
    {
        let empty = Map::new();
        let bm = match b {
            Some(Value::Object(m)) => m,
            _ => &empty,
        };
        return Some(Value::Object(merge_objects(path, bm, om, tm, conflicts)));
    }
    conflicts.push(if path.is_empty() {
        "file".to_owned()
    } else {
        path.join("/")
    });
    o.cloned()
}

fn merge_objects(
    path: &mut Vec<String>,
    b: &Map<String, Value>,
    o: &Map<String, Value>,
    t: &Map<String, Value>,
    conflicts: &mut Vec<String>,
) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, ov) in o {
        path.push(k.clone());
        let merged = merge_value(path, b.get(k), Some(ov), t.get(k), conflicts);
        path.pop();
        if let Some(v) = merged {
            out.insert(k.clone(), v);
        }
    }
    for (k, tv) in t {
        if o.contains_key(k) {
            continue;
        }
        path.push(k.clone());
        let merged = merge_value(path, b.get(k), None, Some(tv), conflicts);
        path.pop();
        if let Some(v) = merged {
            // Next to its neighbours, in the order npm writes keys.
            let at = out
                .keys()
                .position(|x| natural(x, k).is_gt())
                .unwrap_or(out.len());
            let mut entries: Vec<(String, Value)> = std::mem::take(&mut out).into_iter().collect();
            entries.insert(at, (k.clone(), v));
            out = entries.into_iter().collect();
        }
    }
    out
}

/// The indentation of a JSON text (two spaces when it has none).
fn indent_of(text: &str) -> String {
    text.lines()
        .find(|l| l.starts_with(' ') || l.starts_with('\t'))
        .map(|l| l[..l.len() - l.trim_start().len()].to_owned())
        .unwrap_or_else(|| "  ".to_owned())
}

pub fn merge(base: &str, ours: &str, theirs: &str) -> Result<Outcome, String> {
    let parse = |t: &str, side: &str| -> Result<Value, String> {
        serde_json::from_str(t).map_err(|e| format!("{side} is not valid JSON: {e}"))
    };
    let (o, t) = (parse(ours, "ours")?, parse(theirs, "theirs")?);
    let b = if base.trim().is_empty() {
        None
    } else {
        Some(parse(base, "base")?)
    };
    let mut conflicts = Vec::new();
    let merged = merge_value(
        &mut Vec::new(),
        b.as_ref(),
        Some(&o),
        Some(&t),
        &mut conflicts,
    )
    .ok_or("nothing to write")?;
    let indent = indent_of(ours);
    let mut buf = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, formatter);
    serde::Serialize::serialize(&merged, &mut ser).map_err(|e| e.to_string())?;
    let mut text = String::from_utf8(buf).map_err(|e| e.to_string())?;
    if ours.ends_with('\n') {
        text.push('\n');
    }
    Ok(Outcome { text, conflicts })
}
