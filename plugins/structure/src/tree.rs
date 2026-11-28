// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The neutral document model every format is read into.

/// A parsed document node with the lines it spans (1-based, inclusive) where the format knows.
#[derive(Debug, Clone)]
pub struct Tree {
    pub kind: Kind,
    pub lines: Option<(u32, u32)>,
    /// Arrays of records: the field that identifies a record (CSV: the first column).
    pub id_key: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Kind {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<Tree>),
    Obj(Vec<(String, Tree)>),
}

impl Tree {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            lines: None,
            id_key: None,
        }
    }

    pub fn at(kind: Kind, start: u32, end: u32) -> Self {
        Self {
            kind,
            lines: Some((start, end.max(start))),
            id_key: None,
        }
    }

    /// Structural equality, ignoring lines.
    pub fn same(&self, other: &Tree) -> bool {
        match (&self.kind, &other.kind) {
            (Kind::Null, Kind::Null) => true,
            (Kind::Bool(a), Kind::Bool(b)) => a == b,
            (Kind::Num(a), Kind::Num(b)) => same_number(a, b),
            (Kind::Str(a), Kind::Str(b)) => a == b,
            (Kind::Arr(a), Kind::Arr(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same(y))
            }
            (Kind::Obj(a), Kind::Obj(b)) => {
                // Key order is layout.
                a.len() == b.len()
                    && a.iter()
                        .all(|(k, v)| b.iter().any(|(k2, v2)| k == k2 && v.same(v2)))
            }
            _ => false,
        }
    }

    /// A hash that is equal for equal trees (see [`Tree::same`]): object keys in any order,
    /// numbers by value. Used to line up long arrays.
    pub fn key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        match &self.kind {
            Kind::Null => 0u8.hash(&mut h),
            Kind::Bool(b) => (1u8, b).hash(&mut h),
            Kind::Num(n) => (
                2u8,
                n.parse::<f64>()
                    .map_or_else(|_| n.len() as u64, f64::to_bits),
            )
                .hash(&mut h),
            Kind::Str(s) => (3u8, s).hash(&mut h),
            Kind::Arr(a) => {
                4u8.hash(&mut h);
                for t in a {
                    t.key().hash(&mut h);
                }
            }
            Kind::Obj(o) => {
                5u8.hash(&mut h);
                let sum = o.iter().fold(0u64, |acc, (k, v)| {
                    let mut f = std::collections::hash_map::DefaultHasher::new();
                    (k, v.key()).hash(&mut f);
                    acc.wrapping_add(f.finish())
                });
                sum.hash(&mut h);
            }
        }
        h.finish()
    }

    /// The value of a scalar field of an object (used to identify records).
    pub fn field(&self, name: &str) -> Option<String> {
        match &self.kind {
            Kind::Obj(fields) => fields
                .iter()
                .find(|(k, _)| k == name)
                .and_then(|(_, v)| v.scalar()),
            _ => None,
        }
    }

    pub fn scalar(&self) -> Option<String> {
        match &self.kind {
            Kind::Null => Some("null".into()),
            Kind::Bool(b) => Some(b.to_string()),
            Kind::Num(n) | Kind::Str(n) => Some(n.clone()),
            _ => None,
        }
    }

    /// A short text for the before/after columns.
    pub fn preview(&self) -> String {
        const MAX: usize = 80;
        let text = match &self.kind {
            Kind::Arr(a) => format!("[{} item{}]", a.len(), if a.len() == 1 { "" } else { "s" }),
            Kind::Obj(o) => format!("{{{} key{}}}", o.len(), if o.len() == 1 { "" } else { "s" }),
            Kind::Str(s) => format!("{s:?}"),
            _ => self.scalar().unwrap_or_default(),
        };
        if text.chars().count() > MAX {
            let cut: String = text.chars().take(MAX - 1).collect();
            format!("{cut}…")
        } else {
            text
        }
    }
}

/// `1` and `1.0` and `1e0` are the same number.
fn same_number(a: &str, b: &str) -> bool {
    a == b || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(x), Ok(y)) if x == y)
}

/// The 1-based line of a byte offset.
pub struct Lines {
    starts: Vec<usize>,
}

impl Lines {
    pub fn new(text: &str) -> Self {
        let mut starts = vec![0];
        starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        Self { starts }
    }

    pub fn line(&self, offset: usize) -> u32 {
        self.starts.partition_point(|&s| s <= offset) as u32
    }
}
