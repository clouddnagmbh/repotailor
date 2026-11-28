// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! CDS models (`*.cds`, SAP CAP): `namespace`, `using`, `entity`, `type`, `aspect`, `service`,
//! `context`, `extend`, `annotate`, `action`, `function`, `event` and `view` as items, with their
//! annotations (`@Common.Label: '...'`) and elements (associations and compositions among them)
//! as children. There is no CDS grammar on crates.io, so this is a tolerant reader by hand: it
//! knows the shape of a model, not every expression, and never fails. What it does not understand
//! stays inside the text of the element it belongs to.

use crate::model::{Item, Lines, dedupe};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum K {
    Id,
    Str,
    Num,
    P,
}

#[derive(Debug, Clone)]
struct Tok {
    text: String,
    kind: K,
    start: usize,
    end: usize,
}

fn lex(src: &str) -> Vec<Tok> {
    let b: Vec<(usize, char)> = src.char_indices().collect();
    let at = |i: usize| b.get(i).map_or(src.len(), |&(o, _)| o);
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let (off, c) = b[i];
        if c.is_whitespace() || c == '\u{feff}' {
            i += 1;
        } else if c == '/' && b.get(i + 1).is_some_and(|x| x.1 == '/') {
            while i < b.len() && b[i].1 != '\n' {
                i += 1;
            }
        } else if c == '/' && b.get(i + 1).is_some_and(|x| x.1 == '*') {
            i += 2;
            while i < b.len() && !(b[i].1 == '*' && b.get(i + 1).is_some_and(|x| x.1 == '/')) {
                i += 1;
            }
            i += 2;
        } else if c == '\'' || c == '`' {
            let q = c;
            let mut j = i + 1;
            while j < b.len() {
                if b[j].1 == q {
                    if b.get(j + 1).is_some_and(|x| x.1 == q) {
                        j += 2;
                        continue;
                    }
                    break;
                }
                j += 1;
            }
            let end = at((j + 1).min(b.len()));
            out.push(Tok {
                text: src[off..end].to_owned(),
                kind: K::Str,
                start: off,
                end,
            });
            i = j + 1;
        } else if c == '"' || (c == '!' && b.get(i + 1).is_some_and(|x| x.1 == '[')) {
            // Delimited identifiers: "name" and ![name].
            let (open, close) = if c == '"' { (1, '"') } else { (2, ']') };
            let mut j = i + open;
            while j < b.len() && b[j].1 != close {
                j += 1;
            }
            let end = at((j + 1).min(b.len()));
            out.push(Tok {
                text: src[off..end].to_owned(),
                kind: K::Id,
                start: off,
                end,
            });
            i = j + 1;
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            let mut j = i;
            while j < b.len() && (b[j].1.is_alphanumeric() || b[j].1 == '_' || b[j].1 == '$') {
                j += 1;
            }
            let end = at(j);
            out.push(Tok {
                text: src[off..end].to_owned(),
                kind: K::Id,
                start: off,
                end,
            });
            i = j;
        } else if c.is_ascii_digit() {
            let mut j = i;
            while j < b.len() && (b[j].1.is_ascii_alphanumeric() || b[j].1 == '.') {
                j += 1;
            }
            let end = at(j);
            out.push(Tok {
                text: src[off..end].to_owned(),
                kind: K::Num,
                start: off,
                end,
            });
            i = j;
        } else {
            let end = at(i + 1);
            out.push(Tok {
                text: c.to_string(),
                kind: K::P,
                start: off,
                end,
            });
            i += 1;
        }
    }
    out
}

struct Parser<'a> {
    src: &'a str,
    toks: Vec<Tok>,
    pos: usize,
    lines: Lines,
}

/// Words that are modifiers of an element, not its name.
const MODIFIERS: [&str; 7] = [
    "key",
    "virtual",
    "localized",
    "masked",
    "element",
    "override",
    "abstract",
];

/// Clauses that can follow the body of a view (`{ ... } where ...;`).
const CLAUSES: [&str; 8] = [
    "where",
    "group",
    "having",
    "order",
    "limit",
    "excluding",
    "union",
    "on",
];

pub fn parse(src: &str) -> Vec<Item> {
    let mut p = Parser {
        src,
        toks: lex(src),
        pos: 0,
        lines: Lines::new(src),
    };
    let mut items = Vec::new();
    while p.pos < p.toks.len() {
        let before = p.pos;
        items.extend(p.definitions(false));
        if p.pos == before || p.is("}") {
            p.pos += 1; // a stray closing brace at top level
        }
    }
    dedupe(&mut items);
    items
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn is(&self, text: &str) -> bool {
        self.peek()
            .is_some_and(|t| t.kind != K::Str && t.text == text)
    }

    fn word(&self) -> Option<String> {
        self.peek()
            .filter(|t| t.kind == K::Id)
            .map(|t| t.text.to_lowercase())
    }

    /// Whether the next token follows the previous one without a gap.
    fn adjacent(&self) -> bool {
        self.pos > 0
            && self
                .toks
                .get(self.pos)
                .is_some_and(|t| t.start == self.toks[self.pos - 1].end)
    }

    fn slice(&self, from: usize, to: usize) -> String {
        self.src[from..to].to_owned()
    }

    fn span(&self, from: usize, to: usize) -> (u32, u32) {
        let first = self.lines.line(from);
        (first, self.lines.line(to.saturating_sub(1)).max(first))
    }

    /// Consumes a balanced `( )`, `[ ]` or `{ }` group; the cursor is on its opener.
    fn group(&mut self) {
        let mut depth = 0i32;
        while let Some(t) = self.peek() {
            if t.kind == K::P {
                match t.text.as_str() {
                    "(" | "[" | "{" => depth += 1,
                    ")" | "]" | "}" => depth -= 1,
                    _ => {}
                }
            }
            self.pos += 1;
            if depth <= 0 {
                break;
            }
        }
    }

    /// The source text of tokens `from..to`, white space squashed.
    fn text_of(&self, from: usize, to: usize) -> String {
        if from >= to || to > self.toks.len() {
            return String::new();
        }
        crate::model::squash(&self.src[self.toks[from].start..self.toks[to - 1].end])
    }

    fn joined(&self, from: usize, to: usize) -> String {
        self.toks[from..to]
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    // -- annotations --------------------------------------------------------------------------

    /// `@Name`, `@Name: value`, `@(Name: value, ...)`, one or many in a row.
    fn annotations(&mut self) -> Vec<Item> {
        let mut out = Vec::new();
        while self.is("@") {
            self.pos += 1;
            if self.is("(") {
                self.pos += 1;
                while self.peek().is_some() && !self.is(")") {
                    let before = self.pos;
                    out.extend(self.annotation());
                    if self.is(",") {
                        self.pos += 1;
                    }
                    if self.pos == before {
                        self.pos += 1;
                    }
                }
                self.pos += 1;
            } else {
                out.extend(self.annotation());
            }
        }
        out
    }

    fn annotation(&mut self) -> Option<Item> {
        let first = self.pos;
        let start = self.peek()?.start;
        // The name: tokens without a gap (`Common.Label`, `UI.Hidden`, `title#variant`).
        let mut name = String::new();
        while let Some(t) = self.peek() {
            let part =
                t.kind == K::Id || (t.kind == K::P && matches!(t.text.as_str(), "." | "#" | "/"));
            if !part || (!name.is_empty() && !self.adjacent()) {
                break;
            }
            name.push_str(&t.text);
            self.pos += 1;
        }
        if name.is_empty() {
            return None;
        }
        let mut own = String::new();
        if self.is(":") {
            self.pos += 1;
            let v = self.pos;
            self.value();
            own = self.joined(v, self.pos);
        }
        let end = self.toks[self.pos.max(first + 1) - 1].end;
        let mut item = Item::new(format!("@{name}"), format!("@{name}"));
        item.own = own;
        item.raw = self.slice(start, end);
        item.lines = self.span(start, end);
        item.ordered = false;
        Some(item)
    }

    /// One annotation value: a group, or a run of tokens without a gap (`-1`, `#Enum`, `a.b`).
    fn value(&mut self) {
        match self.peek() {
            Some(t) if t.kind == K::P && matches!(t.text.as_str(), "{" | "[" | "(") => self.group(),
            Some(t) if t.kind == K::Str => self.pos += 1,
            Some(_) => {
                self.pos += 1;
                while let Some(t) = self.peek() {
                    let part = matches!(t.kind, K::Id | K::Num)
                        || (t.kind == K::P && matches!(t.text.as_str(), "." | "#" | "-" | "/"));
                    if !part || !self.adjacent() {
                        break;
                    }
                    self.pos += 1;
                }
            }
            None => {}
        }
    }

    // -- definitions --------------------------------------------------------------------------

    /// The statements of a file, `context` or `service`.
    fn definitions(&mut self, nested: bool) -> Vec<Item> {
        let mut out = Vec::new();
        loop {
            if self.peek().is_none() || (nested && self.is("}")) {
                break;
            }
            if self.is("}") || self.is(";") {
                break;
            }
            let before = self.pos;
            if let Some(item) = self.definition() {
                out.push(item);
            }
            if self.pos == before {
                self.pos += 1;
            }
        }
        dedupe(&mut out);
        out
    }

    fn definition(&mut self) -> Option<Item> {
        let first = self.pos;
        let start = self.peek()?.start;
        let mut annos = self.annotations();
        // `define` and `abstract` only decorate the kind.
        while matches!(self.word().as_deref(), Some("define" | "abstract")) {
            self.pos += 1;
        }
        let kind = self.word()?;
        let kind_tok = self.pos;
        self.pos += 1;
        match kind.as_str() {
            "namespace" => {
                let from = self.pos;
                self.skip_to_semicolon();
                let name = self.text_of(from, self.pos.saturating_sub(1));
                let mut item = Item::new("namespace", format!("namespace {name}"));
                item.own = name;
                return Some(self.finish(item, annos, start));
            }
            "using" => {
                let from = self.pos;
                self.skip_to_semicolon();
                let to = self.pos.saturating_sub(1).max(from);
                let cut = (from..to)
                    .find(|&i| {
                        self.toks[i].kind == K::Id && self.toks[i].text.eq_ignore_ascii_case("from")
                    })
                    .unwrap_or(to);
                let key = format!("using {}", self.text_of(from, cut));
                let mut item = Item::new(key.clone(), key);
                item.own = self.text_of(cut, to);
                return Some(self.finish(item, annos, start));
            }
            _ => {}
        }
        // `extend entity X with ...`: the subkind is not part of the name.
        if matches!(kind.as_str(), "extend" | "annotate")
            && self.word().is_some_and(|w| {
                matches!(
                    w.as_str(),
                    "entity"
                        | "service"
                        | "context"
                        | "type"
                        | "aspect"
                        | "view"
                        | "projection"
                        | "element"
                )
            })
        {
            self.pos += 1;
        }
        let name = self.path();
        let head_from = self.pos;
        // The header runs to `{` or `;`.
        let mut body = false;
        while let Some(t) = self.peek() {
            if t.kind == K::P {
                match t.text.as_str() {
                    ";" => break,
                    "{" => {
                        body = true;
                        break;
                    }
                    "}" => break,
                    "@" => {
                        annos.extend(self.annotations());
                        continue;
                    }
                    "(" | "[" => {
                        self.group();
                        continue;
                    }
                    _ => {}
                }
            }
            self.pos += 1;
        }
        let head: Vec<&Tok> = self.toks[head_from..self.pos]
            .iter()
            .filter(|t| t.start >= self.toks[head_from.min(self.toks.len() - 1)].start)
            .collect();
        let head_text = head
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let key = format!("{kind} {name}");
        let mut item = Item::new(key.clone(), key);
        item.own = head_text.clone();
        let words: Vec<String> = head.iter().map(|t| t.text.to_lowercase()).collect();
        let _ = kind_tok;
        let mut children = Vec::new();
        if body {
            self.pos += 1;
            let defs = matches!(kind.as_str(), "service" | "context")
                || (kind == "extend" && words.iter().any(|w| w == "definitions"))
                || words.iter().any(|w| w == "actions");
            children.extend(if defs {
                self.definitions(true)
            } else {
                self.elements()
            });
            if self.is("}") {
                self.pos += 1;
            }
            // What follows the body: `actions { ... }`, view clauses, the closing `;`.
            loop {
                if self.is(";") {
                    self.pos += 1;
                    break;
                }
                match self.word().as_deref() {
                    Some("actions")
                        if self.toks.get(self.pos + 1).is_some_and(|t| t.text == "{") =>
                    {
                        self.pos += 2;
                        children.extend(self.definitions(true));
                        if self.is("}") {
                            self.pos += 1;
                        }
                    }
                    Some(w) if CLAUSES.contains(&w) => {
                        while let Some(t) = self.peek() {
                            if t.kind == K::P && matches!(t.text.as_str(), "(" | "[" | "{") {
                                self.group();
                                continue;
                            }
                            if t.kind == K::P && matches!(t.text.as_str(), ";" | "}") {
                                break;
                            }
                            self.pos += 1;
                        }
                    }
                    _ => break,
                }
            }
        } else if self.is(";") {
            self.pos += 1;
        }
        item.children = children;
        let _ = first;
        Some(self.finish(item, annos, start))
    }

    /// Puts the annotations first among the children and fills `raw` and the lines.
    fn finish(&self, mut item: Item, annos: Vec<Item>, start: usize) -> Item {
        let end = self.toks[self.pos.max(1) - 1].end;
        let mut children = annos;
        children.append(&mut item.children);
        dedupe(&mut children);
        item.children = children;
        item.raw = self.slice(start, end);
        item.lines = self.span(start, end);
        item
    }

    /// A dotted name; empty when the next token is not an identifier.
    fn path(&mut self) -> String {
        let mut name = String::new();
        while let Some(t) = self.peek() {
            let part = t.kind == K::Id || (t.kind == K::P && t.text == "." && !name.is_empty());
            if !part || (!name.is_empty() && !self.adjacent()) {
                break;
            }
            name.push_str(&t.text);
            self.pos += 1;
        }
        name
    }

    fn skip_to_semicolon(&mut self) {
        while let Some(t) = self.peek() {
            if t.kind == K::P {
                match t.text.as_str() {
                    ";" => {
                        self.pos += 1;
                        return;
                    }
                    "{" | "(" | "[" => {
                        self.group();
                        continue;
                    }
                    "}" => return,
                    _ => {}
                }
            }
            self.pos += 1;
        }
    }

    // -- elements -----------------------------------------------------------------------------

    /// The elements of an entity, aspect, structured type or view, up to (not including) `}`.
    fn elements(&mut self) -> Vec<Item> {
        let mut out = Vec::new();
        while self.peek().is_some() && !self.is("}") {
            let before = self.pos;
            if let Some(item) = self.element() {
                out.push(item);
            }
            if self.pos == before {
                self.pos += 1;
            }
        }
        dedupe(&mut out);
        out
    }

    fn element(&mut self) -> Option<Item> {
        let start = self.peek()?.start;
        let mut children = self.annotations();
        let mut tokens: Vec<usize> = Vec::new();
        let mut nested: Vec<Item> = Vec::new();
        while let Some(t) = self.peek() {
            if t.kind == K::P {
                match t.text.as_str() {
                    ";" | "," => {
                        self.pos += 1;
                        break;
                    }
                    "}" => break,
                    "@" => {
                        children.extend(self.annotations());
                        continue;
                    }
                    "{" => {
                        self.pos += 1;
                        nested.extend(self.elements());
                        if self.is("}") {
                            self.pos += 1;
                        }
                        continue;
                    }
                    "(" | "[" => {
                        let from = self.pos;
                        self.group();
                        tokens.extend(from..self.pos);
                        continue;
                    }
                    _ => {}
                }
            }
            tokens.push(self.pos);
            self.pos += 1;
        }
        if tokens.is_empty() {
            return None;
        }
        let end = self.toks[self.pos.max(1) - 1].end;
        let end = if self.toks[self.pos.max(1) - 1].text == ";"
            || self.toks[self.pos.max(1) - 1].text == ","
        {
            self.toks
                .get(self.pos.wrapping_sub(2))
                .map_or(end, |t| t.end.max(start))
        } else {
            end
        };
        let texts: Vec<&str> = tokens.iter().map(|&i| self.toks[i].text.as_str()).collect();
        let lower: Vec<String> = texts.iter().map(|t| t.to_lowercase()).collect();
        // Modifiers, then the name; a view column `a.b as c` is named by its alias.
        let mut at = 0;
        while at < texts.len() && MODIFIERS.contains(&lower[at].as_str()) {
            at += 1;
        }
        let alias = lower
            .iter()
            .position(|w| w == "as")
            .filter(|&i| i + 1 < texts.len());
        let (name, rest): (String, Vec<&str>) = match alias {
            Some(i) => (
                texts[i + 1].to_owned(),
                texts[..i]
                    .iter()
                    .chain(texts[i + 2..].iter())
                    .copied()
                    .collect(),
            ),
            None => {
                let mut name = String::new();
                let mut j = at;
                while j < texts.len() {
                    let t = &self.toks[tokens[j]];
                    let part = t.kind == K::Id || (t.text == "." && !name.is_empty());
                    let gap = j > at && t.start != self.toks[tokens[j - 1]].end;
                    if !part || gap {
                        break;
                    }
                    name.push_str(&t.text);
                    j += 1;
                }
                if name.is_empty() {
                    j = at;
                    name = texts.get(at).map_or_else(String::new, |t| (*t).to_owned());
                    j += usize::from(!name.is_empty());
                }
                let rest = texts[..at]
                    .iter()
                    .chain(texts[j..].iter())
                    .copied()
                    .collect();
                (name, rest)
            }
        };
        let rest: Vec<&str> = match rest.iter().position(|t| *t == ":") {
            Some(i)
                if i == 0
                    || MODIFIERS.contains(
                        &rest[..i]
                            .last()
                            .copied()
                            .unwrap_or("")
                            .to_lowercase()
                            .as_str(),
                    ) =>
            {
                rest[..i]
                    .iter()
                    .chain(rest[i + 1..].iter())
                    .copied()
                    .collect()
            }
            _ => rest,
        };
        let key = if name.is_empty() {
            texts.join(" ")
        } else {
            name.clone()
        };
        let is_link = rest.iter().take(4).any(|t| {
            t.eq_ignore_ascii_case("association") || t.eq_ignore_ascii_case("composition")
        });
        let label = if is_link {
            let which = rest
                .iter()
                .find(|t| {
                    t.eq_ignore_ascii_case("association") || t.eq_ignore_ascii_case("composition")
                })
                .map_or("association", |t| {
                    if t.eq_ignore_ascii_case("composition") {
                        "composition"
                    } else {
                        "association"
                    }
                });
            format!("{which} {key}")
        } else {
            key.clone()
        };
        let mut item = Item::new(key, label);
        item.own = rest.join(" ");
        children.extend(nested);
        dedupe(&mut children);
        item.children = children;
        item.raw = self.slice(start, end.max(start));
        item.lines = self.span(start, end.max(start + 1));
        Some(item)
    }
}
