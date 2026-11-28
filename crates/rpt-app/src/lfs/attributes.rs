// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! `.gitattributes` as `git lfs track` and `git lfs untrack` change it: `track` appends
//! `<pattern> filter=lfs diff=lfs merge=lfs -text` (spaces in the pattern as `[[:space:]]`, a
//! leading `#` as `\#`; the file's own line ending; a missing final newline first), `untrack`
//! removes the lines of that pattern that carry `filter=lfs`; everything else stays byte for
//! byte.

/// What `git lfs track` writes after the pattern.
pub const TRACK_ATTRIBUTES: &str = "filter=lfs diff=lfs merge=lfs -text";

/// The pattern as it is written to `.gitattributes`.
pub fn escape(pattern: &str) -> String {
    let spaced = pattern.replace(' ', "[[:space:]]");
    match spaced.strip_prefix('#') {
        Some(rest) => format!("\\#{rest}"),
        None => spaced,
    }
}

fn line_end(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn routes_through_lfs(line: &str) -> bool {
    line.split_whitespace().skip(1).any(|a| a == "filter=lfs")
}

/// The patterns that route files through LFS, as written (escaped).
pub fn patterns(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && routes_through_lfs(l))
        .filter_map(|l| l.split_whitespace().next().map(str::to_owned))
        .collect()
}

/// `text` with `pattern` tracked; `None` when it already is.
pub fn track(text: &str, pattern: &str) -> Option<String> {
    let escaped = escape(pattern.trim());
    if patterns(text).contains(&escaped) {
        return None;
    }
    let end = line_end(text);
    let mut out = text.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(end);
    }
    out.push_str(&format!("{escaped} {TRACK_ATTRIBUTES}{end}"));
    Some(out)
}

/// `text` without the LFS lines of `pattern`; `None` when there are none.
pub fn untrack(text: &str, pattern: &str) -> Option<String> {
    let escaped = escape(pattern.trim());
    let mut out = String::with_capacity(text.len());
    let mut removed = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.split_whitespace().next() == Some(escaped.as_str())
            && routes_through_lfs(trimmed)
        {
            removed = true;
            continue;
        }
        out.push_str(line);
    }
    removed.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_writes_what_git_lfs_track_writes() {
        assert_eq!(
            track("", "*.psd").unwrap(),
            "*.psd filter=lfs diff=lfs merge=lfs -text\n"
        );
        assert_eq!(
            track("*.txt text", "my file.bin").unwrap(),
            "*.txt text\nmy[[:space:]]file.bin filter=lfs diff=lfs merge=lfs -text\n"
        );
        assert_eq!(
            track("*.txt text\r\n", "#x").unwrap(),
            "*.txt text\r\n\\#x filter=lfs diff=lfs merge=lfs -text\r\n"
        );
        assert_eq!(
            track("*.psd filter=lfs diff=lfs merge=lfs -text\n", "*.psd"),
            None
        );
    }

    #[test]
    fn untrack_removes_only_the_lfs_lines_of_the_pattern() {
        let text = "*.txt text\n*.psd filter=lfs diff=lfs merge=lfs -text\n*.psd -diff\n*.bin filter=lfs\n";
        assert_eq!(
            untrack(text, "*.psd").unwrap(),
            "*.txt text\n*.psd -diff\n*.bin filter=lfs\n"
        );
        assert_eq!(untrack(text, "*.zip"), None);
        assert_eq!(patterns(text), ["*.psd", "*.bin"]);
    }
}
