// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The checks of the rules: a commit message, a branch name, a direct commit. Pure functions,
//! so the app, `team_check_commit` and `repotailor rules check` cannot disagree.

use regex::Regex;
use tk_git::protected_glob;

use super::{CommitConvention, RuleLevel, RuleViolation, TeamRules};

/// The types of Conventional Commits' own list (angular), used when `commits.types` is empty.
pub const DEFAULT_TYPES: &[&str] = &[
    "build", "chore", "ci", "docs", "feat", "fix", "perf", "refactor", "revert", "style", "test",
];

fn violation(rule: &str, level: RuleLevel, message: String) -> RuleViolation {
    RuleViolation {
        rule: rule.to_owned(),
        level,
        message: format!("{message} (.repotailor.yml, {rule})"),
    }
}

/// Messages Git writes itself and no convention applies to.
fn generated(subject: &str) -> bool {
    subject.starts_with("Merge ")
        || subject.starts_with("Revert \"")
        || ["fixup! ", "squash! ", "amend! "]
            .iter()
            .any(|p| subject.starts_with(p))
}

/// `type(scope)!: description`.
fn conventional(subject: &str) -> Option<(&str, Option<&str>)> {
    let (head, desc) = subject.split_once(": ")?;
    if desc.trim().is_empty() {
        return None;
    }
    let head = head.strip_suffix('!').unwrap_or(head);
    let (kind, scope) = match head.split_once('(') {
        Some((kind, rest)) => {
            let scope = rest.strip_suffix(')')?;
            if scope.is_empty() || scope.contains(['(', ')']) {
                return None;
            }
            (kind, Some(scope))
        }
        None => (head, None),
    };
    (!kind.is_empty() && kind.chars().all(|c| c.is_ascii_alphabetic())).then_some((kind, scope))
}

fn has_signoff(message: &str) -> bool {
    message.lines().any(|l| {
        l.strip_prefix("Signed-off-by:")
            .is_some_and(|rest| rest.contains('<') && rest.trim_end().ends_with('>'))
    })
}

/// The commit rules against `message`. `signed`: the commit will be signed.
pub fn message(rules: &TeamRules, message: &str, signed: bool) -> Vec<RuleViolation> {
    let c = &rules.commits;
    let level = c.level;
    let mut out = Vec::new();
    if level == RuleLevel::Off {
        return out;
    }
    let subject = message.lines().next().unwrap_or("").trim_end();
    if c.convention == CommitConvention::Conventional && !generated(subject) {
        match conventional(subject) {
            None => out.push(violation(
                "commits.convention",
                level,
                "The subject must look like `type(scope): description`, as Conventional Commits asks"
                    .into(),
            )),
            Some((kind, scope)) => {
                let allowed = if c.types.is_empty() {
                    DEFAULT_TYPES.iter().map(|t| (*t).to_owned()).collect()
                } else {
                    c.types.clone()
                };
                if !allowed.iter().any(|t| t == kind) {
                    out.push(violation(
                        "commits.types",
                        level,
                        format!("The type \"{kind}\" is not allowed; use one of {}", allowed.join(", ")),
                    ));
                }
                if let Some(scope) = scope
                    && !c.scopes.is_empty()
                    && !c.scopes.iter().any(|s| s == scope)
                {
                    out.push(violation(
                        "commits.scopes",
                        level,
                        format!(
                            "The scope \"{scope}\" is not allowed; use one of {}",
                            c.scopes.join(", ")
                        ),
                    ));
                }
            }
        }
    }
    if let Some(max) = c.subject_max {
        let n = subject.chars().count();
        if n > max as usize {
            out.push(violation(
                "commits.subject_max",
                level,
                format!("The subject has {n} characters; at most {max} are allowed"),
            ));
        }
    }
    if let Some(p) = &c.issue
        && let Ok(re) = Regex::new(p)
        && !re.is_match(message)
    {
        out.push(violation(
            "commits.issue",
            level,
            format!("The message must mention an issue (pattern {p})"),
        ));
    }
    if c.signoff && !has_signoff(message) {
        out.push(violation(
            "commits.signoff",
            level,
            "The message needs a `Signed-off-by: Name <email>` line".into(),
        ));
    }
    if c.signed && !signed {
        out.push(violation(
            "commits.signed",
            level,
            "The commit must be signed: turn on signing in your profile or set commit.gpgsign"
                .into(),
        ));
    }
    out
}

/// The branch-name rule against `name`.
pub fn branch_name(rules: &TeamRules, name: &str) -> Option<RuleViolation> {
    let b = &rules.branches;
    if b.level == RuleLevel::Off {
        return None;
    }
    let p = b.pattern.as_ref()?;
    let re = Regex::new(&format!("^(?:{p})$")).ok()?;
    (!re.is_match(name)).then(|| {
        violation(
            "branches.pattern",
            b.level,
            format!("The branch name \"{name}\" must match {p}"),
        )
    })
}

/// A commit directly on `branch`, when the file protects it.
pub fn direct_commit(rules: &TeamRules, branch: &str) -> Option<RuleViolation> {
    let level = rules.protected.direct_commits;
    if level == RuleLevel::Off {
        return None;
    }
    rules
        .protected
        .branches
        .iter()
        .any(|p| protected_glob(p, branch))
        .then(|| {
            violation(
                "protected.direct_commits",
                level,
                format!("{branch} is protected: make a branch and open a pull request instead of committing on it"),
            )
        })
}
