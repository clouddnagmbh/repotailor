// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! XML, CSV, TOML and YAML read into the neutral model.

use saphyr::{LoadableYamlNode, MarkedYamlOwned, ScalarOwned, YamlDataOwned};

use crate::tree::{Kind, Lines, Tree};

pub fn toml(text: &str) -> Result<Tree, String> {
    let table: ::toml::Table = text
        .parse()
        .map_err(|e: ::toml::de::Error| format!("invalid TOML: {e}"))?;
    Ok(from_toml(&::toml::Value::Table(table)))
}

fn from_toml(v: &::toml::Value) -> Tree {
    use ::toml::Value as V;
    Tree::new(match v {
        V::String(s) => Kind::Str(s.clone()),
        V::Integer(i) => Kind::Num(i.to_string()),
        V::Float(f) => Kind::Num(f.to_string()),
        V::Boolean(b) => Kind::Bool(*b),
        V::Datetime(d) => Kind::Str(d.to_string()),
        V::Array(a) => Kind::Arr(a.iter().map(from_toml).collect()),
        V::Table(t) => Kind::Obj(t.iter().map(|(k, v)| (k.clone(), from_toml(v))).collect()),
    })
}

pub fn yaml(text: &str) -> Result<Tree, String> {
    let docs = MarkedYamlOwned::load_from_str(text).map_err(|e| format!("invalid YAML: {e}"))?;
    let mut docs: Vec<Tree> = docs.iter().map(from_yaml).collect();
    Ok(match docs.len() {
        0 => Tree::new(Kind::Null),
        1 => docs.remove(0),
        _ => Tree::new(Kind::Arr(docs)),
    })
}

fn from_yaml(node: &MarkedYamlOwned) -> Tree {
    let lines = (
        node.span.start.line() as u32,
        (node.span.end.line() as u32).max(node.span.start.line() as u32),
    );
    let kind = match &node.data {
        YamlDataOwned::Value(s) => match s {
            ScalarOwned::Null => Kind::Null,
            ScalarOwned::Boolean(b) => Kind::Bool(*b),
            ScalarOwned::Integer(i) => Kind::Num(i.to_string()),
            ScalarOwned::FloatingPoint(f) => Kind::Num(f.0.to_string()),
            ScalarOwned::String(s) => Kind::Str(s.clone()),
        },
        YamlDataOwned::Representation(s, _, _) => Kind::Str(s.clone()),
        YamlDataOwned::Sequence(items) => Kind::Arr(items.iter().map(from_yaml).collect()),
        YamlDataOwned::Mapping(map) => Kind::Obj(
            map.iter()
                .map(|(k, v)| {
                    let key = match from_yaml(k).scalar() {
                        Some(s) => s,
                        None => "?".to_owned(),
                    };
                    (key, from_yaml(v))
                })
                .collect(),
        ),
        YamlDataOwned::Tagged(_, inner) => return from_yaml(inner),
        YamlDataOwned::Alias(_) | YamlDataOwned::BadValue => Kind::Null,
    };
    Tree::at(kind, lines.0, lines.1)
}

pub fn csv(text: &str, delimiter: u8) -> Result<Tree, String> {
    let mut reader = ::csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(text.as_bytes());
    let headers: Vec<String> = reader
        .headers()
        .map_err(|e| format!("invalid CSV: {e}"))?
        .iter()
        .enumerate()
        .map(|(i, h)| {
            if h.is_empty() {
                format!("column {}", i + 1)
            } else {
                h.to_owned()
            }
        })
        .collect();
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|e| format!("invalid CSV: {e}"))?;
        let line = record.position().map_or(0, |p| p.line() as u32);
        let fields = record
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let name = headers
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| format!("column {}", i + 1));
                (name, Tree::new(Kind::Str(v.to_owned())))
            })
            .collect();
        rows.push(Tree::at(Kind::Obj(fields), line, line));
    }
    let mut tree = Tree::new(Kind::Arr(rows));
    tree.id_key = headers.first().cloned();
    Ok(tree)
}

pub fn xml(text: &str) -> Result<Tree, String> {
    use quick_xml::events::Event;
    let lines = Lines::new(text);
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().trim_text(true);

    struct Open {
        name: String,
        start: u32,
        attrs: Vec<(String, Tree)>,
        children: Vec<(String, Tree)>,
        text: String,
    }
    fn close(o: Open, end: u32) -> (String, Tree) {
        let mut fields = o.attrs;
        if !o.text.is_empty() {
            fields.push(("#text".into(), Tree::new(Kind::Str(o.text))));
        }
        // Siblings with the same name become one array.
        let mut grouped: Vec<(String, Vec<Tree>)> = Vec::new();
        for (name, tree) in o.children {
            match grouped.iter_mut().find(|(n, _)| *n == name) {
                Some((_, items)) => items.push(tree),
                None => grouped.push((name, vec![tree])),
            }
        }
        for (name, mut items) in grouped {
            if items.len() == 1 {
                fields.push((name, items.remove(0)));
            } else {
                let span = (
                    items[0].lines.map_or(0, |l| l.0),
                    items.last().and_then(|t| t.lines).map_or(0, |l| l.1),
                );
                let mut arr = Tree::at(Kind::Arr(items), span.0, span.1);
                arr.id_key = None;
                fields.push((name, arr));
            }
        }
        (o.name, Tree::at(Kind::Obj(fields), o.start, end))
    }
    fn attrs_of(
        e: &quick_xml::events::BytesStart<'_>,
        line: u32,
    ) -> Result<Vec<(String, Tree)>, String> {
        let mut out = Vec::new();
        for a in e.attributes() {
            let a = a.map_err(|e| format!("invalid XML: {e}"))?;
            let key = format!("@{}", a.key.as_ref());
            let value = a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(|e| format!("invalid XML: {e}"))?
                .into_owned();
            out.push((key, Tree::at(Kind::Str(value), line, line)));
        }
        Ok(out)
    }

    let mut stack: Vec<Open> = Vec::new();
    let mut root: Option<(String, Tree)> = None;
    loop {
        let pos = reader.buffer_position() as usize;
        let event = reader
            .read_event()
            .map_err(|e| format!("invalid XML at line {}: {e}", lines.line(pos)))?;
        let after = reader.buffer_position() as usize;
        let here = lines.line(pos);
        match event {
            Event::Start(e) => stack.push(Open {
                name: e.name().as_ref().to_owned(),
                start: here,
                attrs: attrs_of(&e, here)?,
                children: Vec::new(),
                text: String::new(),
            }),
            Event::Empty(e) => {
                let open = Open {
                    name: e.name().as_ref().to_owned(),
                    start: here,
                    attrs: attrs_of(&e, here)?,
                    children: Vec::new(),
                    text: String::new(),
                };
                let done = close(open, here);
                match stack.last_mut() {
                    Some(parent) => parent.children.push(done),
                    None => root = Some(done),
                }
            }
            Event::End(_) => {
                let open = stack.pop().ok_or("invalid XML: unbalanced end tag")?;
                let done = close(open, lines.line(after.saturating_sub(1)));
                match stack.last_mut() {
                    Some(parent) => parent.children.push(done),
                    None => root = Some(done),
                }
            }
            Event::Text(t) => {
                if let Some(top) = stack.last_mut() {
                    let s = t.xml10_content();
                    if !top.text.is_empty() && !top.text.ends_with(['&', '<', '>', '\'', '"']) {
                        top.text.push(' ');
                    }
                    top.text.push_str(&s);
                }
            }
            Event::CData(c) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&c.xml10_content());
                }
            }
            Event::GeneralRef(r) => {
                if let Some(top) = stack.last_mut() {
                    let resolved = match r.resolve_char_ref() {
                        Ok(Some(c)) => Some(c.to_string()),
                        _ => match &*r {
                            "lt" => Some("<".to_owned()),
                            "gt" => Some(">".to_owned()),
                            "amp" => Some("&".to_owned()),
                            "apos" => Some("'".to_owned()),
                            "quot" => Some("\"".to_owned()),
                            _ => None,
                        },
                    };
                    top.text.push_str(&resolved.unwrap_or_default());
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err("invalid XML: an element is not closed".into());
    }
    let (name, tree) = root.ok_or("invalid XML: no root element")?;
    Ok(Tree::new(Kind::Obj(vec![(name, tree)])))
}
