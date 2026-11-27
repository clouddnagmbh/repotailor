// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Team rules as a file (wave 4, strand D; interface): `.gittailor.yml` in the repository sets
//! protected branches, the commit convention, templates, branch names, hooks and whether AI may
//! be used. It applies to everyone on the team without an account or a server.
//!
//! The rules (docs/wellen/welle-4.md, decision 9 and the schema there):
//! - Read from the root of the working tree ([`FILE`]); schema [`VERSION`]. A newer version is
//!   ignored as a whole (with a notice), unknown keys are warnings with their line, broken YAML
//!   is a problem with its line and then no rule applies. Reading never writes.
//! - The file is a floor: its protected branches add to those of `.git/gittailor/config`
//!   (wave 3, B) and `[protected] none = true` does not lift them.
//! - Hooks from the file run only after the user trusted exactly that section: its SHA-256 is
//!   kept as [`TRUST_KEY`] in `.git/gittailor/config`; a changed section needs trust again.
//!   Cloning or opening a repository never runs anything.
//! - `team_init` creates the file only when there is none (afterwards the user edits it).
//!
//! Seams (set by the interface commit, bodies keep today's behaviour): [`adjust_plan`] and
//! [`before_action`] in `crate::sync::Writer`, [`commit_template`] in `crate::sync::config`;
//! strand D wires [`protected_patterns`] into `crate::lease`, [`hooks`] into `crate::hooks`
//! and [`pull_request_template`] into `crate::sync::create_pull_request`; strand E asks
//! [`ai_allowed`].

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::actions::{GitAction, GitPlan};

use crate::AppError;
use crate::oplog::OperationResult;

/// The file, at the root of the working tree.
pub const FILE: &str = ".gittailor.yml";
/// The schema this build reads.
pub const VERSION: u32 = 1;
/// Key in `.git/gittailor/config` holding the SHA-256 of the trusted `hooks` section.
pub const TRUST_KEY: &str = "team.trustedHooks";
/// The operation-log tag of `team_init`.
pub const ACTION_INIT: &str = "team-init";
/// The Git hooks a file may name.
pub const HOOKS: &[&str] = &[
    "pre-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "pre-push",
    "post-checkout",
    "post-merge",
];

/// How strictly a rule applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleLevel {
    Off,
    #[default]
    Warn,
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProtectedRules {
    /// Branch patterns (`main`, `release/*`), added to the local ones.
    #[serde(default)]
    pub branches: Vec<String>,
    /// Commits directly on a protected branch.
    #[serde(default)]
    pub direct_commits: RuleLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CommitConvention {
    #[default]
    None,
    /// Conventional Commits 1.0.0: `type(scope)!: subject`.
    Conventional,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CommitRules {
    #[serde(default)]
    pub convention: CommitConvention,
    /// For every commit rule below.
    #[serde(default)]
    pub level: RuleLevel,
    /// Allowed types; empty: the convention's own (`feat`, `fix`, …).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
    /// Allowed scopes; empty: any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_max: Option<u32>,
    /// A pattern that must occur in the message (an issue key).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// `Signed-off-by:` as `git commit -s` writes it.
    #[serde(default)]
    pub signoff: bool,
    /// The commit must be signed (wave 1, D).
    #[serde(default)]
    pub signed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BranchRules {
    /// The whole name must match (anchored).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(default)]
    pub level: RuleLevel,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TemplateRules {
    /// Paths relative to the root of the working tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull_request: Option<String>,
}

/// One Git hook of the file and the commands it runs, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamHook {
    /// One of [`HOOKS`].
    pub hook: String,
    pub run: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiRules {
    /// `false`: AI is off for this repository (strand E, `AiPolicy.file_off`).
    pub enabled: bool,
}

impl Default for AiRules {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// `.gittailor.yml`, schema 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamRules {
    pub version: u32,
    #[serde(default)]
    pub protected: ProtectedRules,
    #[serde(default)]
    pub commits: CommitRules,
    #[serde(default)]
    pub branches: BranchRules,
    #[serde(default)]
    pub templates: TemplateRules,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<TeamHook>,
    #[serde(default)]
    pub ai: AiRules,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProblemSeverity {
    /// The rules still apply (an unknown key).
    Warning,
    /// The file does not apply (broken YAML, a wrong type, a newer version).
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleProblem {
    /// 1-based line in the file, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub severity: ProblemSeverity,
    pub message: String,
}

/// What `team_rules` answers for the active repository.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TeamRulesState {
    /// The file exists.
    pub found: bool,
    /// The rules in force; `None` without a file or when it does not apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<TeamRules>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<RuleProblem>,
    /// SHA-256 of the `hooks` section, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hooks_hash: Option<String>,
    /// That hash is the trusted one.
    pub hooks_trusted: bool,
}

/// A rule an action or a message breaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleViolation {
    /// The rule's key in the file (`commits.types`, `protected.direct_commits`).
    pub rule: String,
    pub level: RuleLevel,
    /// Plain words, naming `.gittailor.yml`.
    pub message: String,
}

/// What the app, the CLI and the MCP server call (strand D).
pub trait TeamRulesService: Send + Sync {
    fn rules(&self, worktree: &Path) -> Result<TeamRulesState, AppError>;
    /// The violations of a commit `message` on `branch` (`None`: the current one).
    fn check_commit(
        &self,
        worktree: &Path,
        message: &str,
        branch: Option<&str>,
    ) -> Result<Vec<RuleViolation>, AppError>;
    /// Trusts the hooks section whose hash is `hash` (refused when the file changed since).
    fn trust_hooks(&self, worktree: &Path, hash: &str) -> Result<TeamRulesState, AppError>;
    /// Creates [`FILE`] from `rules` (refused when it exists), as one operation.
    fn init(&self, worktree: &Path, rules: &TeamRules) -> Result<OperationResult, AppError>;
}

/// Strand D's service (interface stub).
#[derive(Debug, Clone, Copy, Default)]
pub struct Team;

fn coming() -> AppError {
    AppError::coming(4, "D", "Team rules")
}

impl TeamRulesService for Team {
    fn rules(&self, worktree: &Path) -> Result<TeamRulesState, AppError> {
        let _ = worktree;
        Err(coming())
    }

    fn check_commit(
        &self,
        worktree: &Path,
        message: &str,
        branch: Option<&str>,
    ) -> Result<Vec<RuleViolation>, AppError> {
        let _ = (worktree, message, branch);
        Err(coming())
    }

    fn trust_hooks(&self, worktree: &Path, hash: &str) -> Result<TeamRulesState, AppError> {
        let _ = (worktree, hash);
        Err(coming())
    }

    fn init(&self, worktree: &Path, rules: &TeamRules) -> Result<OperationResult, AppError> {
        let _ = (worktree, rules);
        Err(coming())
    }
}

// ---- seams --------------------------------------------------------------------------------------

/// Seam in `crate::sync::Writer::plan`: blocks or warns by the file (protected branches, direct
/// commits, branch names). Body: unchanged plan, until strand D lands.
pub fn adjust_plan(
    worktree: &Path,
    action: &GitAction,
    plan: &mut GitPlan,
) -> Result<(), AppError> {
    let _ = (worktree, action, plan);
    Ok(())
}

/// Seam before every kit step of `crate::sync::Writer`: a `block` violation (commit convention,
/// sign-off, signature) refuses the action before anything changes. Body: nothing to check.
pub fn before_action(worktree: &Path, action: &GitAction) -> Result<(), AppError> {
    let _ = (worktree, action);
    Ok(())
}

/// Seam in `crate::sync::config` for `gittailor.commit.templatetext`: the file's commit
/// template wins over `commit.template`. Body: none.
pub fn commit_template(worktree: &Path) -> Result<Option<String>, AppError> {
    let _ = worktree;
    Ok(None)
}

/// The pull request template of the file, for "Create pull request…". Body: none.
pub fn pull_request_template(worktree: &Path) -> Result<Option<String>, AppError> {
    let _ = worktree;
    Ok(None)
}

/// The file's protected branch patterns (added to the local ones). Body: none.
pub fn protected_patterns(worktree: &Path) -> Vec<String> {
    let _ = worktree;
    Vec::new()
}

/// The commands the trusted file runs for `hook` (empty when untrusted). Body: none.
pub fn hooks(worktree: &Path, hook: &str) -> Vec<String> {
    let _ = (worktree, hook);
    Vec::new()
}

/// `false` when the file turns AI off for this repository. Body: always allowed.
pub fn ai_allowed(worktree: &Path) -> bool {
    let _ = worktree;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_defaults_are_the_lenient_ones() {
        let rules: TeamRules = serde_json::from_value(serde_json::json!({ "version": 1 })).unwrap();
        assert_eq!(rules.protected.direct_commits, RuleLevel::Warn);
        assert_eq!(rules.commits.convention, CommitConvention::None);
        assert!(rules.ai.enabled);
        assert!(rules.hooks.is_empty());
        assert_eq!(FILE, ".gittailor.yml");
        assert!(HOOKS.contains(&"commit-msg"));
    }

    #[test]
    fn seams_keep_todays_behaviour() {
        let dir = Path::new("/nonexistent");
        assert!(ai_allowed(dir));
        assert!(protected_patterns(dir).is_empty());
        assert_eq!(commit_template(dir).unwrap(), None);
    }
}
