// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! `i18n*.properties`: Java properties, one item per key. Logical lines (a trailing odd number
//! of backslashes continues the line), `#` and `!` comments, `\uXXXX` and the other escapes are
//! read the way `java.util.Properties` reads them. A comment block belongs to the entry below it.

use crate::model::{Item, Lines};

/// Reads the entries; the last of two equal keys wins (as in Java) and keeps its place.
pub fn parse(text: &str) -> Vec<Item> {
    let lines = Lines::new(text);
    let mut items: Vec<Item> = Vec::new();
    let mut offset = 0;
    let mut comment_start: Option<usize> = None;
    let text = text.strip_prefix('\u{feff}').map_or(text, |t| {
        offset = 3;
        t
    });
    let rows: Vec<(usize, &str)> = text
        .split_inclusive('\n')
        .scan(offset, |at, l| {
            let s = *at;
            *at += l.len();
            Some((s, l))
        })
        .collect();
    let mut i = 0;
    while i < rows.len() {
        let (start, row) = rows[i];
        let trimmed = row.trim_start_matches([' ', '\t', '\u{c}']);
        if trimmed.trim_end_matches(['\r', '\n']).is_empty() {
            comment_start = None; // a blank line ends a comment block
            i += 1;
            continue;
        }
        if trimmed.starts_with(['#', '!']) {
            comment_start.get_or_insert(start);
            i += 1;
            continue;
        }
        // A logical line: continued while it ends with an odd number of backslashes.
        let mut logical = String::new();
        let mut end;
        loop {
            let (s, r) = rows[i];
            let body = r.trim_end_matches(['\r', '\n']);
            let body = body.trim_start_matches([' ', '\t', '\u{c}']);
            let slashes = body.chars().rev().take_while(|&c| c == '\\').count();
            end = s + r.len();
            i += 1;
            if slashes % 2 == 1 && i < rows.len() {
                logical.push_str(&body[..body.len() - 1]);
            } else {
                logical.push_str(body);
                break;
            }
        }
        let (key, value) = split(&logical);
        let from = comment_start.take().unwrap_or(start);
        let mut item = Item::new(key.clone(), key);
        item.own = value;
        item.raw = text_slice(text, offset, from, end).trim_end().to_owned();
        let first_line = lines.line(start);
        item.lines = (
            first_line,
            lines.line(end.saturating_sub(1)).max(first_line),
        );
        match items.iter().position(|x| x.key == item.key) {
            Some(at) => {
                items.remove(at);
                items.push(item);
            }
            None => items.push(item),
        }
    }
    items
}

fn text_slice(text: &str, offset: usize, from: usize, to: usize) -> &str {
    &text[from - offset..to - offset]
}

/// Splits a logical line into the unescaped key and value.
fn split(line: &str) -> (String, String) {
    let chars: Vec<char> = line.chars().collect();
    let mut k = 0;
    let mut key_end = chars.len();
    while k < chars.len() {
        match chars[k] {
            '\\' => k += 2,
            '=' | ':' | ' ' | '\t' | '\u{c}' => {
                key_end = k;
                break;
            }
            _ => k += 1,
        }
    }
    let key_end = key_end.min(chars.len());
    let mut v = key_end;
    while v < chars.len() && matches!(chars[v], ' ' | '\t' | '\u{c}') {
        v += 1;
    }
    if v < chars.len() && matches!(chars[v], '=' | ':') {
        v += 1;
        while v < chars.len() && matches!(chars[v], ' ' | '\t' | '\u{c}') {
            v += 1;
        }
    }
    let key: String = chars[..key_end].iter().collect();
    let value: String = chars[v.min(chars.len())..].iter().collect();
    (unescape(&key), unescape(&value))
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    let mut pending_high: Option<u32> = None;
    let flush = |out: &mut String, high: &mut Option<u32>| {
        if let Some(h) = high.take() {
            out.push(char::from_u32(h).unwrap_or('\u{fffd}'));
        }
    };
    while let Some(c) = it.next() {
        if c != '\\' {
            flush(&mut out, &mut pending_high);
            out.push(c);
            continue;
        }
        match it.next() {
            Some('u') => {
                let hex: String = (0..4)
                    .filter_map(|_| it.next_if(char::is_ascii_hexdigit))
                    .collect();
                let Some(unit) = u32::from_str_radix(&hex, 16)
                    .ok()
                    .filter(|_| hex.len() == 4)
                else {
                    flush(&mut out, &mut pending_high);
                    out.push_str("\\u");
                    out.push_str(&hex);
                    continue;
                };
                match (pending_high.take(), unit) {
                    (Some(h), 0xDC00..=0xDFFF) => {
                        let cp = 0x10000 + ((h - 0xD800) << 10) + (unit - 0xDC00);
                        out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                    }
                    (h, 0xD800..=0xDBFF) => {
                        if let Some(h) = h {
                            out.push(char::from_u32(h).unwrap_or('\u{fffd}'));
                        }
                        pending_high = Some(unit);
                    }
                    (h, u) => {
                        if let Some(h) = h {
                            out.push(char::from_u32(h).unwrap_or('\u{fffd}'));
                        }
                        out.push(char::from_u32(u).unwrap_or('\u{fffd}'));
                    }
                }
            }
            Some(e) => {
                flush(&mut out, &mut pending_high);
                out.push(match e {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    'f' => '\u{c}',
                    other => other,
                });
            }
            None => flush(&mut out, &mut pending_high),
        }
    }
    flush(&mut out, &mut pending_high);
    out
}
