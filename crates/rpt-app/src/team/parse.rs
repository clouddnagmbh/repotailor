// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! `.repotailor.yml` to [`TeamRules`]: schema 1 in full, every problem with its line. Unknown keys
//! are warnings (the rules still apply); broken YAML, a wrong type, a bad pattern or a newer
//! `version` are errors (no rule applies, and the user is told). Pure: no file access.

use regex::Regex;
use saphyr::{LoadableYamlNode, MarkedYamlOwned, ScalarOwned, YamlDataOwned};

use super::{
    AiRules, BranchRules, CommitConvention, CommitRules, HOOKS, ProblemSeverity, ProtectedRules,
    RuleLevel, RuleProblem, TeamHook, TeamRules, TemplateRules, VERSION,
};

/// What reading the text gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// `None` when an error keeps the file from applying.
    pub rules: Option<TeamRules>,
    pub problems: Vec<RuleProblem>,
}

fn line(node: &MarkedYamlOwned) -> u32 {
    node.span.start.line() as u32
}

enum Scalar {
    Str(String),
    Int(i64),
    Bool(bool),
    Null,
}

fn scalar(node: &MarkedYamlOwned) -> Option<Scalar> {
    match &node.data {
        YamlDataOwned::Value(s) => Some(match s {
            ScalarOwned::Null => Scalar::Null,
            ScalarOwned::Boolean(b) => Scalar::Bool(*b),
            ScalarOwned::Integer(i) => Scalar::Int(*i),
            ScalarOwned::FloatingPoint(f) => Scalar::Str(f.0.to_string()),
            ScalarOwned::String(s) => Scalar::Str(s.clone()),
        }),
        YamlDataOwned::Representation(s, _, _) => Some(Scalar::Str(s.clone())),
        YamlDataOwned::Tagged(_, inner) => scalar(inner),
        _ => None,
    }
}

struct Walk {
    problems: Vec<RuleProblem>,
    failed: bool,
}

impl Walk {
    fn warn(&mut self, at: u32, message: String) {
        self.problems.push(RuleProblem {
            line: Some(at),
            severity: ProblemSeverity::Warning,
            message,
        });
    }

    fn error(&mut self, at: Option<u32>, message: String) {
        self.failed = true;
        self.problems.push(RuleProblem {
            line: at,
            severity: ProblemSeverity::Error,
            message,
        });
    }

    /// The entries of a mapping node, or an error naming `what`.
    fn mapping<'a>(
        &mut self,
        node: &'a MarkedYamlOwned,
        what: &str,
    ) -> Option<Vec<(String, &'a MarkedYamlOwned, &'a MarkedYamlOwned)>> {
        match &node.data {
            YamlDataOwned::Mapping(map) => {
                let mut out = Vec::new();
                for (k, v) in map.iter() {
                    match scalar(k) {
                        Some(Scalar::Str(s)) => out.push((s, k, v)),
                        Some(Scalar::Int(i)) => out.push((i.to_string(), k, v)),
                        Some(Scalar::Bool(b)) => out.push((b.to_string(), k, v)),
                        _ => self.error(
                            Some(line(k)),
                            format!("`{what}` has a key that is not text"),
                        ),
                    }
                }
                Some(out)
            }
            YamlDataOwned::Tagged(_, inner) => self.mapping(inner, what),
            // `section:` with nothing below it is an empty section.
            YamlDataOwned::Value(ScalarOwned::Null) => Some(Vec::new()),
            _ => {
                self.error(
                    Some(line(node)),
                    format!("`{what}` must be a mapping of keys and values"),
                );
                None
            }
        }
    }

    fn text(&mut self, node: &MarkedYamlOwned, what: &str) -> Option<String> {
        match scalar(node) {
            Some(Scalar::Str(s)) => Some(s),
            Some(Scalar::Int(i)) => Some(i.to_string()),
            Some(Scalar::Null) => None,
            _ => {
                self.error(Some(line(node)), format!("`{what}` must be text"));
                None
            }
        }
    }

    fn boolean(&mut self, node: &MarkedYamlOwned, what: &str) -> Option<bool> {
        match scalar(node) {
            Some(Scalar::Bool(b)) => Some(b),
            _ => {
                self.error(Some(line(node)), format!("`{what}` must be true or false"));
                None
            }
        }
    }

    fn level(&mut self, node: &MarkedYamlOwned, what: &str) -> Option<RuleLevel> {
        let s = match scalar(node) {
            Some(Scalar::Str(s)) => s,
            _ => String::new(),
        };
        match s.as_str() {
            "off" => Some(RuleLevel::Off),
            "warn" => Some(RuleLevel::Warn),
            "block" => Some(RuleLevel::Block),
            _ => {
                self.error(
                    Some(line(node)),
                    format!("`{what}` must be off, warn or block"),
                );
                None
            }
        }
    }

    /// A list of texts; a single text is a list of one.
    fn strings(&mut self, node: &MarkedYamlOwned, what: &str) -> Option<Vec<String>> {
        match &node.data {
            YamlDataOwned::Sequence(items) => {
                let mut out = Vec::new();
                for item in items {
                    match scalar(item) {
                        Some(Scalar::Str(s)) => out.push(s),
                        Some(Scalar::Int(i)) => out.push(i.to_string()),
                        _ => self.error(
                            Some(line(item)),
                            format!("`{what}` must be a list of texts"),
                        ),
                    }
                }
                Some(out)
            }
            YamlDataOwned::Value(ScalarOwned::Null) => Some(Vec::new()),
            YamlDataOwned::Tagged(_, inner) => self.strings(inner, what),
            _ => match scalar(node) {
                Some(Scalar::Str(s)) => Some(vec![s]),
                _ => {
                    self.error(
                        Some(line(node)),
                        format!("`{what}` must be a list of texts"),
                    );
                    None
                }
            },
        }
    }

    fn pattern(&mut self, node: &MarkedYamlOwned, what: &str, anchored: bool) -> Option<String> {
        let text = self.text(node, what)?;
        let source = if anchored {
            format!("^(?:{text})$")
        } else {
            text.clone()
        };
        match Regex::new(&source) {
            Ok(_) => Some(text),
            Err(e) => {
                let why = e.to_string();
                let why = why.lines().last().unwrap_or("not a valid pattern").trim();
                self.error(
                    Some(line(node)),
                    format!("`{what}` is not a valid pattern: {why}"),
                );
                None
            }
        }
    }

    fn template(&mut self, node: &MarkedYamlOwned, what: &str) -> Option<String> {
        let path = self.text(node, what)?;
        let bad = path.trim().is_empty()
            || path.starts_with('/')
            || path.starts_with('\\')
            || path.contains(':')
            || path.split(['/', '\\']).any(|c| c == "..");
        if bad {
            self.error(
                Some(line(node)),
                format!("`{what}` must be a path inside the repository"),
            );
            return None;
        }
        Some(path.trim().to_owned())
    }
}

/// Reads the text of a `.repotailor.yml`.
pub fn parse(text: &str) -> Parsed {
    let mut w = Walk {
        problems: Vec::new(),
        failed: false,
    };
    let docs = match MarkedYamlOwned::load_from_str(text) {
        Ok(d) => d,
        Err(e) => {
            let at = e.marker().line() as u32;
            let info = e.info().to_owned();
            w.error(Some(at), format!("not valid YAML: {info}"));
            return Parsed {
                rules: None,
                problems: w.problems,
            };
        }
    };
    let Some(root) = docs.first() else {
        w.error(
            Some(1),
            "the file is empty; it needs at least `version: 1`".into(),
        );
        return Parsed {
            rules: None,
            problems: w.problems,
        };
    };
    if docs.len() > 1 {
        w.warn(
            line(&docs[1]),
            "more than one YAML document; only the first one is read".into(),
        );
    }
    let Some(top) = w.mapping(root, "the file") else {
        return Parsed {
            rules: None,
            problems: w.problems,
        };
    };

    // The version decides first: a newer file is not read at all.
    match top.iter().find(|(k, _, _)| k == "version") {
        None => {
            w.error(
                Some(1),
                "`version` is missing; this file needs `version: 1`".into(),
            );
        }
        Some((_, k, v)) => match scalar(v) {
            Some(Scalar::Int(n)) if n > i64::from(VERSION) => {
                w.error(
                    Some(line(k)),
                    format!(
                        "this file is schema version {n}; this RepoTailor reads version {VERSION}, so none of its rules apply (update RepoTailor)"
                    ),
                );
            }
            Some(Scalar::Int(n)) if n == i64::from(VERSION) => {}
            _ => {
                w.error(Some(line(v)), format!("`version` must be {VERSION}"));
            }
        },
    }
    if w.failed {
        return Parsed {
            rules: None,
            problems: w.problems,
        };
    }

    let mut rules = TeamRules {
        version: VERSION,
        protected: ProtectedRules::default(),
        commits: CommitRules::default(),
        branches: BranchRules::default(),
        templates: TemplateRules::default(),
        hooks: Vec::new(),
        ai: AiRules::default(),
        lockfiles: Default::default(),
    };
    for (key, k, v) in &top {
        match key.as_str() {
            "version" => {}
            "protected" => protected(&mut w, v, &mut rules.protected),
            "commits" => commits(&mut w, v, &mut rules.commits),
            "branches" => branches(&mut w, v, &mut rules.branches),
            "templates" => templates(&mut w, v, &mut rules.templates),
            "hooks" => hooks(&mut w, v, &mut rules.hooks),
            "ai" => ai(&mut w, v, &mut rules.ai),
            "lockfiles" => lockfiles(&mut w, v, &mut rules.lockfiles),
            other => w.warn(line(k), format!("unknown key `{other}`; ignored")),
        }
    }
    Parsed {
        rules: (!w.failed).then_some(rules),
        problems: w.problems,
    }
}

fn protected(w: &mut Walk, node: &MarkedYamlOwned, out: &mut ProtectedRules) {
    let Some(entries) = w.mapping(node, "protected") else {
        return;
    };
    for (key, k, v) in entries {
        match key.as_str() {
            "branches" => {
                if let Some(list) = w.strings(v, "protected.branches") {
                    for p in list {
                        let p = p.trim().to_owned();
                        if p.is_empty() || p.contains(char::is_whitespace) {
                            w.error(
                                Some(line(v)),
                                format!("\"{p}\" cannot be a protected branch pattern"),
                            );
                        } else if !out.branches.contains(&p) {
                            out.branches.push(p);
                        }
                    }
                }
            }
            "direct_commits" => {
                if let Some(l) = w.level(v, "protected.direct_commits") {
                    out.direct_commits = l;
                }
            }
            other => w.warn(line(k), format!("unknown key `protected.{other}`; ignored")),
        }
    }
}

fn commits(w: &mut Walk, node: &MarkedYamlOwned, out: &mut CommitRules) {
    let Some(entries) = w.mapping(node, "commits") else {
        return;
    };
    for (key, k, v) in entries {
        match key.as_str() {
            "convention" => match w.text(v, "commits.convention").as_deref() {
                Some("none") => out.convention = CommitConvention::None,
                Some("conventional") => out.convention = CommitConvention::Conventional,
                Some(_) => w.error(
                    Some(line(v)),
                    "`commits.convention` must be none or conventional".into(),
                ),
                None => {}
            },
            "level" => {
                if let Some(l) = w.level(v, "commits.level") {
                    out.level = l;
                }
            }
            "types" => {
                if let Some(list) = w.strings(v, "commits.types") {
                    out.types = list;
                }
            }
            "scopes" => {
                if let Some(list) = w.strings(v, "commits.scopes") {
                    out.scopes = list;
                }
            }
            "subject_max" => match scalar(v) {
                Some(Scalar::Int(n)) if (1..=1000).contains(&n) => out.subject_max = Some(n as u32),
                _ => w.error(
                    Some(line(v)),
                    "`commits.subject_max` must be a number from 1 to 1000".into(),
                ),
            },
            "issue" => {
                if let Some(p) = w.pattern(v, "commits.issue", false) {
                    out.issue = Some(p);
                }
            }
            "signoff" => {
                if let Some(b) = w.boolean(v, "commits.signoff") {
                    out.signoff = b;
                }
            }
            "signed" => {
                if let Some(b) = w.boolean(v, "commits.signed") {
                    out.signed = b;
                }
            }
            other => w.warn(line(k), format!("unknown key `commits.{other}`; ignored")),
        }
    }
}

fn branches(w: &mut Walk, node: &MarkedYamlOwned, out: &mut BranchRules) {
    let Some(entries) = w.mapping(node, "branches") else {
        return;
    };
    for (key, k, v) in entries {
        match key.as_str() {
            "pattern" => {
                if let Some(p) = w.pattern(v, "branches.pattern", true) {
                    out.pattern = Some(p);
                }
            }
            "level" => {
                if let Some(l) = w.level(v, "branches.level") {
                    out.level = l;
                }
            }
            other => w.warn(line(k), format!("unknown key `branches.{other}`; ignored")),
        }
    }
}

fn templates(w: &mut Walk, node: &MarkedYamlOwned, out: &mut TemplateRules) {
    let Some(entries) = w.mapping(node, "templates") else {
        return;
    };
    for (key, k, v) in entries {
        match key.as_str() {
            "commit" => out.commit = w.template(v, "templates.commit"),
            "pull_request" => out.pull_request = w.template(v, "templates.pull_request"),
            other => w.warn(line(k), format!("unknown key `templates.{other}`; ignored")),
        }
    }
}

fn hooks(w: &mut Walk, node: &MarkedYamlOwned, out: &mut Vec<TeamHook>) {
    let Some(entries) = w.mapping(node, "hooks") else {
        return;
    };
    for (name, k, v) in entries {
        if !HOOKS.contains(&name.as_str()) {
            w.warn(
                line(k),
                format!("`hooks.{name}` is not a hook RepoTailor runs from this file; ignored"),
            );
            continue;
        }
        let Some(list) = w.strings(v, &format!("hooks.{name}")) else {
            continue;
        };
        let run: Vec<String> = list
            .into_iter()
            .map(|c| c.trim().to_owned())
            .filter(|c| !c.is_empty())
            .collect();
        if !run.is_empty() {
            out.push(TeamHook { hook: name, run });
        }
    }
}

fn ai(w: &mut Walk, node: &MarkedYamlOwned, out: &mut AiRules) {
    let Some(entries) = w.mapping(node, "ai") else {
        return;
    };
    for (key, k, v) in entries {
        match key.as_str() {
            "enabled" => {
                if let Some(b) = w.boolean(v, "ai.enabled") {
                    out.enabled = b;
                }
            }
            other => w.warn(line(k), format!("unknown key `ai.{other}`; ignored")),
        }
    }
}

/// `lockfiles:` maps a lockfile kind (`npm`, `cargo`, `yarn`, `pnpm`, `poetry`, `composer`,
/// `bundler`) to the command that regenerates it: a list of words, or one text split like a
/// shell would, without ever running one (pipes, redirections, variables and the like are
/// errors).
fn lockfiles(w: &mut Walk, node: &MarkedYamlOwned, out: &mut crate::lockfile::LockfileOverrides) {
    use crate::lockfile::LockfileKind;
    let Some(entries) = w.mapping(node, "lockfiles") else {
        return;
    };
    for (key, k, v) in entries {
        let Some(kind) = LockfileKind::ALL.into_iter().find(|kind| {
            serde_json::to_value(kind)
                .ok()
                .and_then(|n| n.as_str().map(str::to_owned))
                .as_deref()
                == Some(key.as_str())
        }) else {
            w.warn(line(k), format!("unknown lockfile kind `{key}`; ignored"));
            continue;
        };
        let what = format!("lockfiles.{key}");
        let words = match &v.data {
            YamlDataOwned::Sequence(_) => w.strings(v, &what),
            _ => match scalar(v) {
                Some(Scalar::Str(text)) => {
                    let segments = crate::gitcmd::shell::split(&text);
                    match segments.as_slice() {
                        [one] if one.problem.is_none() => Some(one.words.clone()),
                        [one] => {
                            let why = one.problem.clone().unwrap_or_default();
                            w.error(
                                Some(line(v)),
                                format!("`{what}` is run without a shell: {why}"),
                            );
                            None
                        }
                        _ => {
                            w.error(Some(line(v)), format!("`{what}` must be one command"));
                            None
                        }
                    }
                }
                _ => {
                    w.error(Some(line(v)), format!("`{what}` must be a command"));
                    None
                }
            },
        };
        match words {
            Some(words) if words.iter().any(|x| x.trim().is_empty()) || words.is_empty() => {
                w.error(Some(line(v)), format!("`{what}` must be a command"));
            }
            Some(words) => {
                out.insert(kind, words);
            }
            None => {}
        }
    }
}
