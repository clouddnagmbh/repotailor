// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! abapGit objects. Two shapes live in a repository: the object metadata `*.<type>.xml`
//! (`asx:abap` / `asx:values`, read as a structure with speaking names) and ABAP source `*.abap`
//! (blocks `CLASS`, `INTERFACE`, `METHOD`, `FORM`, `FUNCTION`, `MODULE` with their statements).
//!
//! ABAP is not case sensitive and the Pretty Printer changes case, spacing and indentation, so
//! statements are compared by their upper-cased words; text in literals stays as written.

use crate::model::{Item, Lines, dedupe, squash};
use crate::xml::{self, Elem};

// ---------------------------------------------------------------------------------------------
// Metadata XML

const WRAPPERS: [&str; 3] = ["abapGit", "asx:abap", "asx:values"];

/// Child elements that name a list entry, in the order they are tried.
const IDENTIFIERS: [&str; 14] = [
    "CMPNAME",
    "SCONAME",
    "FIELDNAME",
    "FUNCNAME",
    "PARAMETER",
    "NAME",
    "ID",
    "CLSNAME",
    "MSGNR",
    "TABNAME",
    "DOMNAME",
    "ROLLNAME",
    "OBJ_NAME",
    "KEY",
];

/// Speaking names for the common tags of abapGit's serializers; other tags keep their own name.
const NAMES: &[(&str, &str)] = &[
    ("VSEOCLASS", "Class properties"),
    ("VSEOINTERF", "Interface properties"),
    ("CLSNAME", "Class name"),
    ("CMPNAME", "Component name"),
    ("SCONAME", "Parameter name"),
    ("VERSION", "Version"),
    ("LANGU", "Original language"),
    ("DESCRIPT", "Description"),
    ("STATE", "State"),
    ("CLSCCINCL", "Has local classes"),
    ("CLSFINAL", "Final"),
    ("EXPOSURE", "Exposure"),
    ("FIXPT", "Fixed point arithmetic"),
    ("UNICODE", "Unicode checks"),
    ("REFCLSNAME", "Referenced class"),
    ("SEOCOMPODF", "Components"),
    ("SEOSUBCODF", "Parameters"),
    ("TPOOL", "Text pool"),
    ("PROGDIR", "Program attributes"),
    ("SUBC", "Program type"),
    ("RLOAD", "Language"),
    ("DEVCLASS", "Package"),
    ("CTEXT", "Short text"),
    ("PARENTCL", "Parent package"),
    ("MASTER_LANGUAGE", "Master language"),
    ("STARTING_FOLDER", "Starting folder"),
    ("FOLDER_LOGIC", "Folder logic"),
    ("TABNAME", "Table name"),
    ("DD02V", "Table header"),
    ("DD03P_TABLE", "Fields"),
    ("FIELDNAME", "Field name"),
    ("DATATYPE", "Data type"),
    ("LENG", "Length"),
    ("ROLLNAME", "Data element"),
    ("DOMNAME", "Domain"),
    ("DD04V", "Data element header"),
    ("DD01V", "Domain header"),
    ("DD07V_TAB", "Fixed values"),
    ("DD40V", "Table type header"),
    ("T100", "Messages"),
    ("ARBGB", "Message class"),
    ("MSGNR", "Message number"),
    ("TEXT", "Text"),
    ("FUNCNAME", "Function module"),
    ("AREAT", "Short text"),
    ("FUNCTIONS", "Function modules"),
    ("INCLUDES", "Includes"),
    ("SHORTTEXT", "Short text"),
    ("PARAMETER", "Parameter"),
];

fn speaking(tag: &str) -> &str {
    NAMES
        .iter()
        .find(|(t, _)| *t == tag)
        .map_or(tag, |(_, n)| n)
}

pub fn parse_xml(text: &str) -> Result<Vec<Item>, String> {
    let mut root = xml::parse(text)?;
    // abapGit > asx:abap > asx:values > <content>: descend while one wrapper is the only child.
    loop {
        if !WRAPPERS.contains(&root.name.as_str()) {
            return Ok(vec![element(&root, 1)]);
        }
        match root.children.len() {
            1 => root = root.children.remove(0),
            _ => return Ok(elements(&root.children)),
        }
    }
}

fn elements(list: &[Elem]) -> Vec<Item> {
    let mut items: Vec<Item> = list
        .iter()
        .map(|c| element(c, list.iter().filter(|o| o.name == c.name).count()))
        .collect();
    dedupe(&mut items);
    items
}

/// The text that names a list entry: its identifying fields, else its first plain field.
fn identity(e: &Elem) -> Option<String> {
    let ids: Vec<String> = IDENTIFIERS
        .iter()
        .filter_map(|tag| {
            e.children
                .iter()
                .find(|c| c.name == *tag && !c.text.is_empty())
        })
        .map(|c| squash(&c.text))
        .collect();
    if !ids.is_empty() {
        return Some(ids.join("/"));
    }
    e.children
        .iter()
        .find(|c| c.children.is_empty() && !c.text.is_empty())
        .map(|c| squash(&c.text))
}

fn element(e: &Elem, same_name: usize) -> Item {
    let ident = (same_name > 1 || e.name == "item")
        .then(|| identity(e))
        .flatten();
    let key = match &ident {
        Some(i) => format!("{}:{i}", e.name),
        None => e.name.clone(),
    };
    let name = speaking(&e.name);
    let label = match &ident {
        Some(i) => format!("{name} {i}"),
        None => name.to_owned(),
    };
    let mut item = Item::new(key, label);
    item.raw = e.raw.clone();
    item.lines = e.lines;
    item.ordered = false;
    if e.children.is_empty() {
        item.own = squash(&e.text);
    } else {
        item.children = elements(&e.children);
    }
    item
}

// ---------------------------------------------------------------------------------------------
// Source

struct Stmt {
    words: Vec<String>,
    start: usize,
    end: usize,
}

/// Cuts the source into statements (ended by a period outside literals and comments).
fn statements(text: &str) -> Vec<Stmt> {
    let b: Vec<(usize, char)> = text.char_indices().collect();
    let at = |i: usize| b.get(i).map_or(text.len(), |&(o, _)| o);
    let mut out = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut start: Option<usize> = None;
    let mut i = 0;
    let mut line_start = true;
    while i < b.len() {
        let (off, c) = b[i];
        if c == '\n' {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            line_start = true;
            i += 1;
            continue;
        }
        if line_start && c == '*' {
            while i < b.len() && b[i].1 != '\n' {
                i += 1;
            }
            continue;
        }
        line_start = false;
        match c {
            '"' => {
                while i < b.len() && b[i].1 != '\n' {
                    i += 1;
                }
                continue;
            }
            c if c.is_whitespace() => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            '\'' | '`' | '|' => {
                start.get_or_insert(off);
                word.push(c);
                i += 1;
                while i < b.len() && b[i].1 != '\n' {
                    let d = b[i].1;
                    word.push(d);
                    i += 1;
                    if d == '\\' && c == '|' && i < b.len() && b[i].1 != '\n' {
                        word.push(b[i].1);
                        i += 1;
                    } else if d == c {
                        // A doubled quote continues the literal.
                        if c != '|' && i < b.len() && b[i].1 == c {
                            word.push(c);
                            i += 1;
                        } else {
                            break;
                        }
                    }
                }
                continue;
            }
            '.' if b.get(i + 1).is_none_or(|&(_, n)| n.is_whitespace()) => {
                start.get_or_insert(off);
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                out.push(Stmt {
                    words: std::mem::take(&mut words),
                    start: start.take().unwrap_or(off),
                    end: at(i + 1),
                });
            }
            c => {
                start.get_or_insert(off);
                word.extend(c.to_uppercase());
            }
        }
        i += 1;
    }
    if !word.is_empty() {
        words.push(word);
    }
    if let Some(s) = start.filter(|_| !words.is_empty()) {
        out.push(Stmt {
            words,
            start: s,
            end: text.trim_end().len(),
        });
    }
    out
}

/// The word that closes a block opened by `words`, if the statement opens one, and its key.
fn opens(words: &[String]) -> Option<(&'static str, String)> {
    let first = words.first()?.as_str();
    let has = |w: &str| words.iter().any(|x| x == w);
    let second = words.get(1).cloned().unwrap_or_default();
    match first {
        "CLASS"
            if words
                .get(2)
                .is_some_and(|w| w == "DEFINITION" || w == "IMPLEMENTATION") =>
        {
            if has("DEFERRED") || has("LOAD") {
                None
            } else {
                Some(("ENDCLASS", format!("CLASS {second} {}", words[2])))
            }
        }
        "INTERFACE" if !has("DEFERRED") && !has("LOAD") && words.len() >= 2 => {
            Some(("ENDINTERFACE", format!("INTERFACE {second}")))
        }
        "METHOD" if words.len() >= 2 => Some(("ENDMETHOD", format!("METHOD {second}"))),
        "FORM" if words.len() >= 2 => Some(("ENDFORM", format!("FORM {second}"))),
        "FUNCTION" if words.len() >= 2 => Some(("ENDFUNCTION", format!("FUNCTION {second}"))),
        "MODULE" if words.len() >= 2 => {
            let kind = if has("INPUT") {
                " INPUT"
            } else if has("OUTPUT") {
                " OUTPUT"
            } else {
                ""
            };
            Some(("ENDMODULE", format!("MODULE {second}{kind}")))
        }
        _ => None,
    }
}

struct Frame {
    closer: &'static str,
    item: Item,
    from: usize,
}

pub fn parse_source(text: &str) -> Vec<Item> {
    let lines = Lines::new(text);
    let mut top: Vec<Item> = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let span = |s: usize, e: usize| {
        let first = lines.line(s);
        (first, lines.line(e.saturating_sub(1)).max(first))
    };
    let finish = |stack: &mut Vec<Frame>, top: &mut Vec<Item>, end: usize| {
        let Some(Frame { mut item, from, .. }) = stack.pop() else {
            return;
        };
        item.raw = text[from..end].to_owned();
        item.lines = span(from, end);
        dedupe(&mut item.children);
        match stack.last_mut() {
            Some(f) => f.item.children.push(item),
            None => top.push(item),
        }
    };
    let mut last_end = 0;
    for s in statements(text) {
        last_end = s.end;
        let own = s.words.join(" ");
        if let Some(f) = stack.last()
            && s.words.first().is_some_and(|w| w == f.closer)
        {
            finish(&mut stack, &mut top, s.end);
            continue;
        }
        if let Some((closer, key)) = opens(&s.words) {
            let mut item = Item::new(key.clone(), key);
            item.own = own;
            stack.push(Frame {
                closer,
                item,
                from: s.start,
            });
            continue;
        }
        let mut item = Item::new(own.clone(), shorten(&own));
        item.own = own;
        item.raw = text[s.start..s.end].to_owned();
        item.lines = span(s.start, s.end);
        match stack.last_mut() {
            Some(f) => f.item.children.push(item),
            None => top.push(item),
        }
    }
    while !stack.is_empty() {
        finish(&mut stack, &mut top, last_end);
    }
    dedupe(&mut top);
    top
}

fn shorten(s: &str) -> String {
    const MAX: usize = 80;
    if s.chars().count() <= MAX {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(MAX).collect();
    out.push('…');
    out
}
