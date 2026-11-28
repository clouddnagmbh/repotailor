// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The path globs of plugin contributions (`API.md`): `*` any characters except `/`, `**` any
//! characters including `/`, `?` one character except `/`. A pattern without `/` matches the
//! file name at any depth (`*.json` matches `/a/b/c.json`); a pattern with `/` matches the
//! whole repository path (without the leading `/`). Case-sensitive.

/// Whether `path` (repository-relative, with or without a leading `/`) matches `pattern`.
pub fn matches(pattern: &str, path: &str) -> bool {
    let path = path.strip_prefix('/').unwrap_or(path);
    let pattern = pattern.strip_prefix('/').unwrap_or(pattern);
    if pattern.contains('/') {
        // `**/x` also matches `x` at the root.
        if let Some(rest) = pattern.strip_prefix("**/")
            && glob(rest.as_bytes(), path.as_bytes())
        {
            return true;
        }
        glob(pattern.as_bytes(), path.as_bytes())
    } else {
        let name = path.rsplit('/').next().unwrap_or(path);
        glob(pattern.as_bytes(), name.as_bytes())
    }
}

fn glob(p: &[u8], s: &[u8]) -> bool {
    match p.first() {
        None => s.is_empty(),
        Some(b'*') if p.get(1) == Some(&b'*') => {
            let rest = &p[2..];
            (0..=s.len()).any(|i| glob(rest, &s[i..]))
        }
        Some(b'*') => {
            let rest = &p[1..];
            let mut i = 0;
            loop {
                if glob(rest, &s[i..]) {
                    return true;
                }
                if i >= s.len() || s[i] == b'/' {
                    return false;
                }
                i += 1;
            }
        }
        Some(b'?') => s.first().is_some_and(|c| *c != b'/') && glob(&p[1..], &s[1..]),
        Some(c) => s.first() == Some(c) && glob(&p[1..], &s[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn globs() {
        assert!(matches("*.json", "/a/b/c.json"));
        assert!(matches("*.json", "c.json"));
        assert!(!matches("*.json", "/a/c.jsonl"));
        assert!(matches("package-lock.json", "/web/package-lock.json"));
        assert!(matches("**/package-lock.json", "/package-lock.json"));
        assert!(matches("**/package-lock.json", "/a/b/package-lock.json"));
        assert!(!matches("**/package-lock.json", "/a/b/xpackage-lock.json"));
        assert!(matches("src/*.rs", "/src/lib.rs"));
        assert!(!matches("src/*.rs", "/src/a/lib.rs"));
        assert!(matches("src/**/*.rs", "/src/a/b/lib.rs"));
        assert!(matches("?.toml", "/a.toml"));
        assert!(!matches("?.toml", "/ab.toml"));
        assert!(!matches("*.JSON", "/a.json"));
    }
}
