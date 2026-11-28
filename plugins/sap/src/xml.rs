// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! A small XML element tree with source lines and source text, for the UI5 and abapGit differs.

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};

use crate::model::Lines;

#[derive(Debug, Clone, Default)]
pub struct Elem {
    /// The qualified name as written (`core:Icon`).
    pub name: String,
    /// Attributes as written, in source order (`xmlns` declarations included).
    pub attrs: Vec<(String, String)>,
    /// Namespace declarations in scope: (prefix, uri); the default namespace has prefix `""`.
    pub scope: Vec<(String, String)>,
    pub children: Vec<Elem>,
    /// Trimmed text content (all text pieces joined by a blank).
    pub text: String,
    pub lines: (u32, u32),
    pub raw: String,
}

impl Elem {
    /// The namespace URI a prefix resolves to in this element's scope.
    pub fn namespace(&self, prefix: &str) -> Option<&str> {
        self.scope
            .iter()
            .rev()
            .find(|(p, _)| p == prefix)
            .map(|(_, u)| u.as_str())
    }
}

struct Open {
    elem: Elem,
    from: usize,
}

fn open(e: &BytesStart<'_>, parent: &[(String, String)], line: u32) -> Result<Elem, String> {
    let mut attrs = Vec::new();
    let mut scope = parent.to_vec();
    for a in e.attributes() {
        let a = a.map_err(|e| format!("invalid XML at line {line}: {e}"))?;
        let key = a.key.as_ref().to_owned();
        let value = a
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|e| format!("invalid XML at line {line}: {e}"))?
            .into_owned();
        if key == "xmlns" {
            scope.push((String::new(), value.clone()));
        } else if let Some(p) = key.strip_prefix("xmlns:") {
            scope.push((p.to_owned(), value.clone()));
        }
        attrs.push((key, value));
    }
    Ok(Elem {
        name: e.name().as_ref().to_owned(),
        attrs,
        scope,
        lines: (line, line),
        ..Elem::default()
    })
}

/// Reads the document element.
pub fn parse(text: &str) -> Result<Elem, String> {
    let lines = Lines::new(text);
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut stack: Vec<Open> = Vec::new();
    let mut root: Option<Elem> = None;
    loop {
        let pos = reader.buffer_position() as usize;
        let event = reader
            .read_event()
            .map_err(|e| format!("invalid XML at line {}: {e}", lines.line(pos)))?;
        let after = reader.buffer_position() as usize;
        match event {
            Event::Start(e) => {
                let parent = stack.last().map_or(&[][..], |o| &o.elem.scope[..]);
                let mut elem = open(&e, parent, lines.line(pos))?;
                // `pos` can sit on white space before the tag; the element starts at `<`.
                let from = pos + text[pos..].find('<').unwrap_or(0);
                elem.lines.0 = lines.line(from);
                stack.push(Open { elem, from });
            }
            Event::Empty(e) => {
                let parent = stack.last().map_or(&[][..], |o| &o.elem.scope[..]);
                let from = pos + text[pos..].find('<').unwrap_or(0);
                let mut elem = open(&e, parent, lines.line(from))?;
                elem.lines = (lines.line(from), lines.line(after.saturating_sub(1)));
                elem.raw = text[from..after].to_owned();
                match stack.last_mut() {
                    Some(p) => p.elem.children.push(elem),
                    None => root = Some(elem),
                }
            }
            Event::End(_) => {
                let Open { mut elem, from } =
                    stack.pop().ok_or("invalid XML: unbalanced end tag")?;
                elem.lines.1 = lines.line(after.saturating_sub(1));
                elem.raw = text[from..after].to_owned();
                match stack.last_mut() {
                    Some(p) => p.elem.children.push(elem),
                    None => root = Some(elem),
                }
            }
            Event::Text(t) => {
                if let Some(top) = stack.last_mut() {
                    push_text(&mut top.elem.text, &t.xml10_content());
                }
            }
            Event::CData(c) => {
                if let Some(top) = stack.last_mut() {
                    push_text(&mut top.elem.text, &c.xml10_content());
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
                    top.elem.text.push_str(&resolved.unwrap_or_default());
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err("invalid XML: an element is not closed".into());
    }
    root.ok_or_else(|| "invalid XML: no root element".into())
}

fn push_text(into: &mut String, piece: &str) {
    if !into.is_empty() && !into.ends_with(['&', '<', '>', '\'', '"']) {
        into.push(' ');
    }
    into.push_str(piece);
}
