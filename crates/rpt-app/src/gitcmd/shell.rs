// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Splitting pasted text like a POSIX shell (`sh`), without ever running it.
//!
//! What is understood: words separated by blanks; single quotes (everything literal), double
//! quotes (backslash escapes only `$`, `` ` ``, `"`, `\` and a newline), a backslash outside
//! quotes (the next character is literal; backslash-newline joins lines); `#` at the start of a
//! word starts a comment up to the end of the line. Commands end at a newline, `;` or `&&`.
//! A leading `$ ` (the prompt in documentation) is dropped.
//!
//! What is refused, with a reason, for the command it occurs in: pipes (`|`, `||`), background
//! jobs (`&`), redirections (`>`, `<`, `>>`, `2>&1` …), command substitution (`$(…)`,
//! backticks), variables (`$NAME`, `${…}`), unquoted wildcards and `~` (the shell would expand
//! them), subshells and groups (`(`, `)`, `{`, `}` as words). Nothing here starts a process.

/// One command of the text: its words, or why it is not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// The words before the first problem (all words when there is none).
    pub words: Vec<String>,
    /// Why the shell would do more than run these words (plain words); `None`: plain command.
    pub problem: Option<String>,
}

const PIPE: &str = "Pipes (|) are not run: RepoTailor runs no shell. Run this in a terminal.";
const OR: &str = "\"||\" (run the next command when this one fails) is not run: RepoTailor runs no shell. Run this in a terminal.";
const BACKGROUND: &str =
    "\"&\" (run in the background) is not run: RepoTailor runs no shell. Run this in a terminal.";
const REDIRECT: &str = "Redirections (>, <) are not run: RepoTailor writes no files for a pasted command. Run this in a terminal.";
const SUBST: &str = "Command substitution ($(…) or backticks) is not run: RepoTailor runs no shell. Run this in a terminal.";
const VARIABLE: &str = "Shell variables ($NAME) are not expanded: write the value instead.";
const GLOB: &str = "Wildcards (*, ?, [ ]) are not expanded: name the files, or quote the pattern.";
const TILDE: &str = "\"~\" (your home folder) is not expanded: write the full path instead.";
const GROUP: &str = "Subshells and groups (parentheses, braces) are not run: RepoTailor runs no shell. Run this in a terminal.";
const QUOTE: &str = "A quote is not closed: the text ends inside it.";

#[derive(Default)]
struct Builder {
    segments: Vec<Segment>,
    words: Vec<String>,
    word: String,
    /// A word is being built (also an empty one from `''`).
    in_word: bool,
    /// The current word contains an unquoted `*`, `?` or `[`.
    globbed: bool,
    problem: Option<&'static str>,
}

impl Builder {
    fn end_word(&mut self) {
        if self.in_word {
            if self.globbed && self.problem.is_none() {
                self.problem = Some(GLOB);
            }
            // A problem keeps the words before it, not the word it is in or those after.
            if self.problem.is_none() {
                self.words.push(std::mem::take(&mut self.word));
            }
            self.word.clear();
            self.in_word = false;
            self.globbed = false;
        }
    }

    fn fail(&mut self, why: &'static str) {
        if self.problem.is_none() {
            self.problem = Some(why);
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        let words = std::mem::take(&mut self.words);
        let problem = self.problem.take().map(str::to_owned);
        if !words.is_empty() || problem.is_some() {
            self.segments.push(Segment { words, problem });
        }
    }
}

/// Splits `text` into commands (see the module docs). Never fails: problems are per command.
pub fn split(text: &str) -> Vec<Segment> {
    let mut b = Builder::default();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let mut line_start = true;
    while i < chars.len() {
        let c = chars[i];
        // A prompt from documentation: `$ git status`.
        if line_start {
            let mut j = i;
            while j < chars.len() && (chars[j] == ' ' || chars[j] == '\t') {
                j += 1;
            }
            if j + 1 < chars.len() && chars[j] == '$' && chars[j + 1] == ' ' {
                i = j + 2;
                line_start = false;
                continue;
            }
            line_start = false;
        }
        match c {
            '\n' => {
                b.end_command();
                line_start = true;
                i += 1;
            }
            ' ' | '\t' | '\r' => {
                b.end_word();
                i += 1;
            }
            '#' if !b.in_word => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            ';' => {
                b.end_command();
                i += 1;
            }
            '&' => {
                b.end_word();
                if chars.get(i + 1) == Some(&'&') {
                    b.end_command();
                    i += 2;
                } else if chars.get(i + 1) == Some(&'>') {
                    b.fail(REDIRECT);
                    i += 2;
                } else {
                    b.fail(BACKGROUND);
                    i += 1;
                }
            }
            '|' => {
                b.end_word();
                b.fail(if chars.get(i + 1) == Some(&'|') {
                    OR
                } else {
                    PIPE
                });
                i += if chars.get(i + 1) == Some(&'|') { 2 } else { 1 };
            }
            '>' | '<' => {
                // `2>` is a redirection of stream 2: the digits are not a word.
                if b.in_word && b.word.chars().all(|d| d.is_ascii_digit()) && !b.globbed {
                    b.word.clear();
                    b.in_word = false;
                }
                b.end_word();
                b.fail(REDIRECT);
                i += 1;
            }
            '(' | ')' => {
                b.end_word();
                b.fail(GROUP);
                i += 1;
            }
            '{' | '}' if !b.in_word && is_lone(&chars, i) => {
                b.fail(GROUP);
                i += 1;
            }
            '`' => {
                b.fail(SUBST);
                b.in_word = true;
                i += 1;
            }
            '$' => {
                match chars.get(i + 1) {
                    Some('(') => b.fail(SUBST),
                    Some(n)
                        if *n == '{'
                            || *n == '_'
                            || n.is_ascii_alphanumeric()
                            || "?!#@*-$".contains(*n) =>
                    {
                        b.fail(VARIABLE)
                    }
                    // A lone `$` is literal in sh.
                    _ => b.word.push('$'),
                }
                b.in_word = true;
                i += 1;
            }
            '~' if !b.in_word => {
                b.fail(TILDE);
                b.in_word = true;
                b.word.push('~');
                i += 1;
            }
            '*' | '?' | '[' => {
                b.globbed = true;
                b.in_word = true;
                b.word.push(c);
                i += 1;
            }
            '\\' => {
                b.in_word = true;
                match chars.get(i + 1) {
                    // Line continuation.
                    Some('\n') => {
                        i += 2;
                        if b.word.is_empty() {
                            b.in_word = false;
                        }
                    }
                    Some(n) => {
                        b.word.push(*n);
                        i += 2;
                    }
                    None => i += 1,
                }
            }
            '\'' => {
                b.in_word = true;
                i += 1;
                loop {
                    match chars.get(i) {
                        None => {
                            b.fail(QUOTE);
                            break;
                        }
                        Some('\'') => {
                            i += 1;
                            break;
                        }
                        Some(ch) => {
                            b.word.push(*ch);
                            i += 1;
                        }
                    }
                }
            }
            '"' => {
                b.in_word = true;
                i += 1;
                loop {
                    match chars.get(i) {
                        None => {
                            b.fail(QUOTE);
                            break;
                        }
                        Some('"') => {
                            i += 1;
                            break;
                        }
                        Some('\\') => match chars.get(i + 1) {
                            Some('\n') => i += 2,
                            Some(n) if "$`\"\\".contains(*n) => {
                                b.word.push(*n);
                                i += 2;
                            }
                            _ => {
                                b.word.push('\\');
                                i += 1;
                            }
                        },
                        Some('`') => {
                            b.fail(SUBST);
                            i += 1;
                        }
                        Some('$') => {
                            match chars.get(i + 1) {
                                Some('(') => b.fail(SUBST),
                                Some(n)
                                    if *n == '{'
                                        || *n == '_'
                                        || n.is_ascii_alphanumeric()
                                        || "?!#@*-$".contains(*n) =>
                                {
                                    b.fail(VARIABLE)
                                }
                                _ => b.word.push('$'),
                            }
                            i += 1;
                        }
                        Some(ch) => {
                            b.word.push(*ch);
                            i += 1;
                        }
                    }
                }
            }
            _ => {
                b.in_word = true;
                b.word.push(c);
                i += 1;
            }
        }
    }
    b.end_command();
    b.segments
}

/// `{` or `}` standing alone as a word (a group), not inside `stash@{1}`.
fn is_lone(chars: &[char], i: usize) -> bool {
    chars
        .get(i + 1)
        .is_none_or(|c| c.is_whitespace() || *c == ';')
}

/// Quotes `word` for a POSIX shell so that [`split`] gives it back unchanged (single quotes
/// when needed, `'\''` for a quote inside).
pub fn quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@%+,^".contains(c));
    if plain || is_safe_rev(word) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

/// Revisions like `HEAD~2` and `stash@{1}` read better unquoted, and `sh` takes them as they are.
fn is_safe_rev(word: &str) -> bool {
    !word.is_empty()
        && !word.starts_with('~')
        && !word.starts_with('#')
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:@^~{}".contains(c))
        && !word.contains("{}")
        && (!word.contains('{') || word.contains("@{"))
}

/// One command line from words, quoted where needed.
pub fn join(words: &[String]) -> String {
    words.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<Vec<String>> {
        split(text).into_iter().map(|s| s.words).collect()
    }

    #[test]
    fn quoting_round_trips() {
        for w in [
            "a b",
            "it's",
            "",
            "HEAD~2",
            "stash@{1}",
            "$HOME",
            "a\nb",
            "#x",
            "~/x",
            "*.js",
            "{x}",
            "-m",
            "feat: x",
        ] {
            let line = join(&["git".into(), w.into()]);
            let back = split(&line);
            assert_eq!(back.len(), 1, "{line}");
            assert_eq!(back[0].problem, None, "{line}");
            assert_eq!(
                back[0].words,
                vec!["git".to_owned(), w.to_owned()],
                "{line}"
            );
        }
    }

    #[test]
    fn prompt_and_continuation() {
        assert_eq!(words("$ git status"), vec![vec!["git", "status"]]);
        assert_eq!(
            words("git commit \\\n  -m x"),
            vec![vec!["git", "commit", "-m", "x"]]
        );
    }
}
