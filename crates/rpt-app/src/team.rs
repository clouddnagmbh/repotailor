// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Team rules as a file (wave 4, strand D; interface): `.repotailor.yml` in the repository sets
//! protected branches, the commit convention, templates, branch names, hooks and whether AI may
//! be used. It applies to everyone on the team without an account or a server.
//!
//! The rules (docs/wellen/welle-4.md, decision 9 and the schema there):
//! - Read from the root of the working tree ([`FILE`]); schema [`VERSION`]. A newer version is
//!   ignored as a whole (with a notice), unknown keys are warnings with their line, broken YAML
//!   is a problem with its line and then no rule applies. Reading never writes.
//! - The file is a floor: its protected branches add to those of `.git/repotailor/config`
//!   (wave 3, B) and `[protected] none = true` does not lift them.
//! - Hooks from the file run only after the user trusted exactly that section: its SHA-256 is
//!   kept as [`TRUST_KEY`] in `.git/repotailor/config`; a changed section needs trust again.
//!   Cloning or opening a repository never runs anything.
//! - `team_init` creates the file only when there is none (afterwards the user edits it).
//!
//! Seams (set by the interface commit, bodies keep today's behaviour): [`adjust_plan`] and
//! [`before_action`] in `crate::sync::Writer`, [`commit_template`] in `crate::sync::config`;
//! strand D wires [`protected_patterns`] into `crate::lease`, [`hooks`] into `crate::hooks`
//! and [`pull_request_template`] into `crate::sync::create_pull_request`; strand E asks
//! [`ai_allowed`].

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tk_git_types::actions::{GitAction, GitPlan};

mod check;
mod parse;

pub use check::DEFAULT_TYPES;
pub use parse::{Parsed, parse};

use crate::AppError;
use crate::oplog::OperationResult;

/// The file, at the root of the working tree.
pub const FILE: &str = ".repotailor.yml";
/// The schema this build reads.
pub const VERSION: u32 = 1;
/// Key in `.git/repotailor/config` holding the SHA-256 of the trusted `hooks` section.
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

/// `.repotailor.yml`, schema 1.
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
    /// The command that regenerates a conflicted lockfile, by kind (`lockfiles:`; wave 7,
    /// strand E). The program and its arguments; run only after the user confirmed them.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub lockfiles: crate::lockfile::LockfileOverrides,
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
    /// Plain words, naming `.repotailor.yml`.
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

// ---- reading the file ---------------------------------------------------------------------------

/// What is on disk: the text, the rules, the problems.
struct Loaded {
    found: bool,
    parsed: Parsed,
}

fn load(worktree: &Path) -> Result<Loaded, AppError> {
    let path = worktree.join(FILE);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Loaded {
                found: false,
                parsed: Parsed {
                    rules: None,
                    problems: Vec::new(),
                },
            });
        }
        Err(e) => {
            return Err(AppError::Io {
                message: format!("cannot read {FILE}: {e}"),
            });
        }
    };
    let parsed = match String::from_utf8(bytes) {
        Ok(text) => parse(&text),
        Err(_) => Parsed {
            rules: None,
            problems: vec![RuleProblem {
                line: None,
                severity: ProblemSeverity::Error,
                message: format!("{FILE} is not UTF-8 text"),
            }],
        },
    };
    Ok(Loaded {
        found: true,
        parsed,
    })
}

/// The rules in force, or `None` (no file, or an error keeps it from applying).
fn active(worktree: &Path) -> Result<Option<TeamRules>, AppError> {
    Ok(load(worktree)?.parsed.rules)
}

/// The `lockfiles` commands of the rules in force; none without a file that applies.
pub(crate) fn lockfile_overrides(worktree: &Path) -> crate::lockfile::LockfileOverrides {
    active(worktree)
        .ok()
        .flatten()
        .map(|r| r.lockfiles)
        .unwrap_or_default()
}

/// SHA-256 of the `hooks` section as the rules read it (so comments and spacing do not count).
pub fn hooks_hash(hooks: &[TeamHook]) -> Option<String> {
    use sha2::{Digest, Sha256};
    if hooks.is_empty() {
        return None;
    }
    let mut h = Sha256::new();
    for hook in hooks {
        h.update(hook.hook.as_bytes());
        h.update([0]);
        for cmd in &hook.run {
            h.update(cmd.as_bytes());
            h.update([0]);
        }
        h.update([1]);
    }
    Some(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

// ---- the trust in `.git/repotailor/config` -------------------------------------------------------

const SECTION: &str = "team";
const TRUST_NAME: &str = "trustedHooks";

fn own_dir(worktree: &Path) -> Result<PathBuf, AppError> {
    Ok(crate::git::open(worktree)?.own_common_dir())
}

fn config_path(worktree: &Path) -> Result<PathBuf, AppError> {
    Ok(own_dir(worktree)?.join(crate::oplog::SETTINGS_FILE))
}

fn trusted_hash(worktree: &Path) -> Result<Option<String>, AppError> {
    let path = config_path(worktree)?;
    if !path.is_file() {
        return Ok(None);
    }
    let file = gix::config::File::from_path_no_includes(path, gix::config::Source::Local)
        .map_err(|e| AppError::invalid(format!("cannot read .git/repotailor/config: {e}")))?;
    Ok(file
        .string(TRUST_KEY)
        .map(|v| v.to_string().trim().to_owned())
        .filter(|v| !v.is_empty()))
}

/// Writes (or, for `None`, removes) `[team] trustedHooks`; the other sections stay, the file is
/// replaced atomically, and a file Git cannot read is never overwritten.
fn write_trust(worktree: &Path, hash: Option<&str>) -> Result<(), AppError> {
    let path = config_path(worktree)?;
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => {
            gix::config::File::from_bytes_no_includes(
                t.as_bytes(),
                gix::config::file::Metadata::from(gix::config::Source::Local),
                Default::default(),
            )
            .map_err(|e| AppError::invalid(format!("cannot read .git/repotailor/config: {e}")))?;
            t
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    // Keep every line except the old `[team]` section.
    let (mut inside, mut out) = (false, String::new());
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            let name = t
                .trim_start_matches('[')
                .split(']')
                .next()
                .unwrap_or("")
                .trim();
            inside = name.eq_ignore_ascii_case(SECTION);
            if inside {
                continue;
            }
        }
        if !inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    if let Some(h) = hash {
        out.push_str(&format!("[{SECTION}]\n\t{TRUST_NAME} = {h}\n"));
    }
    if out.trim().is_empty() && !path.exists() {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, out)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

// ---- the service --------------------------------------------------------------------------------

/// Strand D's service.
#[derive(Debug, Clone, Copy, Default)]
pub struct Team;

fn state(worktree: &Path) -> Result<TeamRulesState, AppError> {
    let Loaded { found, mut parsed } = load(worktree)?;
    let hooks_hash = parsed.rules.as_ref().and_then(|r| hooks_hash(&r.hooks));
    let trusted = match &hooks_hash {
        Some(h) => trusted_hash(worktree)?.as_deref() == Some(h.as_str()),
        None => false,
    };
    // A template that is named but missing is worth a word (reading it later just finds nothing).
    if let Some(rules) = &parsed.rules {
        for (what, name) in [
            ("templates.commit", &rules.templates.commit),
            ("templates.pull_request", &rules.templates.pull_request),
        ] {
            if let Some(name) = name
                && !worktree.join(name).is_file()
            {
                parsed.problems.push(RuleProblem {
                    line: None,
                    severity: ProblemSeverity::Warning,
                    message: format!(
                        "`{what}` names {name}, which is not a file in the repository"
                    ),
                });
            }
        }
    }
    Ok(TeamRulesState {
        found,
        rules: parsed.rules,
        problems: parsed.problems,
        hooks_hash,
        hooks_trusted: trusted,
    })
}

/// The branch `HEAD` is on, `None` when detached or unborn.
fn current_branch(worktree: &Path) -> Option<String> {
    crate::git::open(worktree).ok()?.status().ok()?.branch
}

/// A commit will be signed: the configuration asks for it, or the shell knows a profile does
/// ([`set_signing_probe`]).
fn will_sign(worktree: &Path) -> bool {
    let by_config = crate::git::open(worktree)
        .ok()
        .and_then(|r| r.config_value("commit.gpgsign"))
        .is_some_and(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "true" | "yes" | "on" | "1"
            )
        });
    by_config
        || PROBE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|p| p(worktree))
}

/// Answers whether a commit in a working tree will be signed (see [`set_signing_probe`]).
pub type Probe = Arc<dyn Fn(&Path) -> bool + Send + Sync>;
static PROBE: Mutex<Option<Probe>> = Mutex::new(None);

/// The shell tells whether the profile of `worktree` signs every commit (the profile store is
/// the shell's; the rule `commits.signed` would otherwise only see `commit.gpgsign`).
pub fn set_signing_probe(probe: Option<Probe>) {
    *PROBE.lock().unwrap_or_else(|e| e.into_inner()) = probe;
}

/// The probe the shells install: a commit is signed when the resolved profile of the working
/// tree signs every commit.
pub fn profile_probe(profiles: Arc<dyn crate::profiles::ProfileLookup>) -> Probe {
    Arc::new(move |worktree| {
        profiles
            .resolve(worktree)
            .ok()
            .and_then(|r| r.profile)
            .and_then(|p| p.signing)
            .is_some_and(|s| s.sign_commits)
    })
}

/// Every violation the action would cause (all levels).
fn violations_of(worktree: &Path, rules: &TeamRules, action: &GitAction) -> Vec<RuleViolation> {
    let mut out = Vec::new();
    match action {
        GitAction::Commit { message, .. } => {
            out.extend(check::message(rules, message, will_sign(worktree)));
            out.extend(direct(worktree, rules));
        }
        GitAction::Amend { message, .. } => {
            if let Some(m) = message {
                out.extend(check::message(rules, m, will_sign(worktree)));
            }
            out.extend(direct(worktree, rules));
        }
        GitAction::CreateBranch { name, .. } => out.extend(check::branch_name(rules, name)),
        GitAction::RenameBranch { to, .. } => out.extend(check::branch_name(rules, to)),
        _ => {}
    }
    out
}

fn direct(worktree: &Path, rules: &TeamRules) -> Option<RuleViolation> {
    if rules.protected.branches.is_empty() {
        return None;
    }
    check::direct_commit(rules, &current_branch(worktree)?)
}

impl TeamRulesService for Team {
    fn rules(&self, worktree: &Path) -> Result<TeamRulesState, AppError> {
        state(worktree)
    }

    fn check_commit(
        &self,
        worktree: &Path,
        message: &str,
        branch: Option<&str>,
    ) -> Result<Vec<RuleViolation>, AppError> {
        let loaded = load(worktree)?;
        let Some(rules) = loaded.parsed.rules else {
            // A file that does not apply is said so, not skipped.
            return Ok(loaded
                .parsed
                .problems
                .iter()
                .filter(|p| p.severity == ProblemSeverity::Error)
                .map(|p| RuleViolation {
                    rule: FILE.to_owned(),
                    level: RuleLevel::Warn,
                    message: match p.line {
                        Some(l) => {
                            format!("{FILE} line {l}: {}; its rules do not apply", p.message)
                        }
                        None => format!("{FILE}: {}; its rules do not apply", p.message),
                    },
                })
                .collect());
        };
        let mut out = check::message(&rules, message, will_sign(worktree));
        let branch = branch
            .map(str::to_owned)
            .or_else(|| current_branch(worktree));
        if let Some(b) = branch {
            out.extend(check::direct_commit(&rules, &b));
        }
        Ok(out)
    }

    fn trust_hooks(&self, worktree: &Path, hash: &str) -> Result<TeamRulesState, AppError> {
        let hash = hash.trim();
        if hash.is_empty() {
            // The inverse of trusting: forget it.
            write_trust(worktree, None)?;
            return state(worktree);
        }
        let current = state(worktree)?;
        if current.hooks_hash.as_deref() != Some(hash) {
            return Err(AppError::invalid(format!(
                "{FILE} changed since you looked at its hooks; read them again before trusting them"
            )));
        }
        write_trust(worktree, Some(hash))?;
        state(worktree)
    }

    fn init(&self, worktree: &Path, rules: &TeamRules) -> Result<OperationResult, AppError> {
        let target = worktree.join(FILE);
        if target.exists() {
            return Err(AppError::invalid(format!(
                "{FILE} exists; edit it in your editor (RepoTailor never rewrites it)"
            )));
        }
        let text = render(rules)?;
        // What we write must be what we read.
        let back = parse(&text);
        if back.rules.is_none() {
            return Err(AppError::invalid(format!(
                "these rules are not valid: {}",
                back.problems
                    .iter()
                    .map(|p| p.message.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            )));
        }
        let (message, operation) = crate::undo::record(
            worktree,
            ACTION_INIT,
            &format!("Create {FILE}"),
            None,
            |rec| {
                let repo = crate::git::open(worktree)?;
                let (_, entry) =
                    repo.record(ACTION_INIT, &format!("Create {FILE}"), true, |r| {
                        let path = r.workdir().join(FILE);
                        let tmp = path.with_extension("yml.tmp");
                        std::fs::write(&tmp, &text)
                            .map_err(|e| tk_git_types::GitError::Io(e.to_string()))?;
                        std::fs::rename(&tmp, &path)
                            .map_err(|e| tk_git_types::GitError::Io(e.to_string()))?;
                        Ok(())
                    })?;
                rec.step(entry.as_ref())?;
                Ok(format!("Created {FILE}"))
            },
            |m| m.clone(),
        )?;
        let operation = operation.ok_or_else(|| AppError::Git {
            message: "There is no operation log, so nothing was changed.".into(),
        })?;
        Ok(OperationResult {
            message,
            operation,
            reload: true,
            outcome: None,
        })
    }
}

fn yaml_str(s: &str) -> String {
    // Double-quoted, JSON escapes are valid YAML.
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn yaml_list(items: &[String]) -> String {
    format!(
        "[{}]",
        items
            .iter()
            .map(|i| yaml_str(i))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn level_word(l: RuleLevel) -> &'static str {
    match l {
        RuleLevel::Off => "off",
        RuleLevel::Warn => "warn",
        RuleLevel::Block => "block",
    }
}

/// The text of a new file for `rules`, with a comment on each section.
fn render(rules: &TeamRules) -> Result<String, AppError> {
    let mut o = String::new();
    o.push_str("# Team rules for RepoTailor. They are a floor: everyone's own settings can add to them, never lift them.\n");
    o.push_str(&format!("version: {VERSION}\n\n"));
    o.push_str("# Branches nobody commits on directly or rewrites (patterns; * stands for any text without /).\n");
    o.push_str("protected:\n");
    o.push_str(&format!(
        "  branches: {}\n",
        yaml_list(&rules.protected.branches)
    ));
    o.push_str(&format!(
        "  direct_commits: {}   # off | warn | block\n\n",
        level_word(rules.protected.direct_commits)
    ));
    let c = &rules.commits;
    o.push_str("# What a commit message must look like.\ncommits:\n");
    o.push_str(&format!(
        "  convention: {}   # none | conventional\n",
        match c.convention {
            CommitConvention::None => "none",
            CommitConvention::Conventional => "conventional",
        }
    ));
    o.push_str(&format!("  level: {}\n", level_word(c.level)));
    if !c.types.is_empty() {
        o.push_str(&format!("  types: {}\n", yaml_list(&c.types)));
    }
    if !c.scopes.is_empty() {
        o.push_str(&format!("  scopes: {}\n", yaml_list(&c.scopes)));
    }
    if let Some(n) = c.subject_max {
        o.push_str(&format!("  subject_max: {n}\n"));
    }
    if let Some(p) = &c.issue {
        o.push_str(&format!("  issue: {}\n", yaml_str(p)));
    }
    o.push_str(&format!(
        "  signoff: {}\n  signed: {}\n\n",
        c.signoff, c.signed
    ));
    if let Some(p) = &rules.branches.pattern {
        o.push_str("# Names of new branches (the whole name must match).\nbranches:\n");
        o.push_str(&format!(
            "  pattern: {}\n  level: {}\n\n",
            yaml_str(p),
            level_word(rules.branches.level)
        ));
    }
    if rules.templates.commit.is_some() || rules.templates.pull_request.is_some() {
        o.push_str("# Files in the repository that fill the commit form and new pull requests.\ntemplates:\n");
        if let Some(p) = &rules.templates.commit {
            o.push_str(&format!("  commit: {}\n", yaml_str(p)));
        }
        if let Some(p) = &rules.templates.pull_request {
            o.push_str(&format!("  pull_request: {}\n", yaml_str(p)));
        }
        o.push('\n');
    }
    if !rules.hooks.is_empty() {
        o.push_str("# Commands that run like Git hooks, but only after each person approved exactly this section.\nhooks:\n");
        for h in &rules.hooks {
            o.push_str(&format!("  {}: {}\n", h.hook, yaml_list(&h.run)));
        }
        o.push('\n');
    }
    if !rules.lockfiles.is_empty() {
        o.push_str("# The command that regenerates a conflicted lockfile (run only after each person confirmed it).\nlockfiles:\n");
        for (kind, command) in &rules.lockfiles {
            let name = serde_json::to_value(kind)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            o.push_str(&format!("  {name}: {}\n", yaml_list(command)));
        }
        o.push('\n');
    }
    o.push_str("ai:\n");
    o.push_str(&format!(
        "  enabled: {}   # false: AI is off for this repository\n",
        rules.ai.enabled
    ));
    Ok(o)
}

// ---- seams --------------------------------------------------------------------------------------

/// Words for a file that does not apply, for plans and the commit form.
fn broken_notice(problems: &[RuleProblem]) -> Option<String> {
    let e = problems
        .iter()
        .find(|p| p.severity == ProblemSeverity::Error)?;
    Some(match e.line {
        Some(l) => format!(
            "{FILE} line {l}: {}; its rules do not apply until this is fixed.",
            e.message
        ),
        None => format!(
            "{FILE}: {}; its rules do not apply until this is fixed.",
            e.message
        ),
    })
}

/// Seam in `crate::sync::Writer::plan`: warns or blocks by the file (direct commits on protected
/// branches, commit messages, branch names) and says so when the file cannot be read. Protected
/// branches themselves reach the kit through [`protected_patterns`].
pub fn adjust_plan(
    worktree: &Path,
    action: &GitAction,
    plan: &mut GitPlan,
) -> Result<(), AppError> {
    use tk_git_types::actions::{GitBlock, GitBlockReason};
    if !matches!(
        action,
        GitAction::Commit { .. }
            | GitAction::Amend { .. }
            | GitAction::CreateBranch { .. }
            | GitAction::RenameBranch { .. }
    ) {
        return Ok(());
    }
    let loaded = load(worktree)?;
    let Some(rules) = loaded.parsed.rules else {
        if let Some(n) = broken_notice(&loaded.parsed.problems) {
            plan.warnings.push(n);
        }
        return Ok(());
    };
    let mut blocks: Vec<RuleViolation> = Vec::new();
    for v in violations_of(worktree, &rules, action) {
        match v.level {
            RuleLevel::Off => {}
            RuleLevel::Warn => plan.warnings.push(v.message),
            RuleLevel::Block => blocks.push(v),
        }
    }
    if plan.blocked.is_none()
        && let Some(first) = blocks.first()
    {
        // The reason of the first; every message, so a refusal names everything to fix.
        plan.blocked = Some(GitBlock {
            reason: match first.rule.as_str() {
                "protected.direct_commits" => GitBlockReason::Protected,
                _ => GitBlockReason::InvalidName,
            },
            message: blocks
                .iter()
                .map(|v| v.message.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        });
    }
    Ok(())
}

/// Seam before every kit step of `crate::sync::Writer`: a `block` violation (commit convention,
/// sign-off, signature, direct commit, branch name) refuses the action before anything changes.
pub fn before_action(worktree: &Path, action: &GitAction) -> Result<(), AppError> {
    if !matches!(
        action,
        GitAction::Commit { .. }
            | GitAction::Amend { .. }
            | GitAction::CreateBranch { .. }
            | GitAction::RenameBranch { .. }
    ) {
        return Ok(());
    }
    let Some(rules) = active(worktree)? else {
        return Ok(());
    };
    let blocks: Vec<String> = violations_of(worktree, &rules, action)
        .into_iter()
        .filter(|v| v.level == RuleLevel::Block)
        .map(|v| v.message)
        .collect();
    if blocks.is_empty() {
        return Ok(());
    }
    Err(AppError::Git {
        message: format!(
            "The team rules ({FILE}) do not allow this. Nothing was changed.\n{}",
            blocks.join("\n")
        ),
    })
}

fn read_template(worktree: &Path, name: Option<String>) -> Result<Option<String>, AppError> {
    let Some(name) = name else {
        return Ok(None);
    };
    match std::fs::read_to_string(worktree.join(name)) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Seam in `crate::sync::config` for `repotailor.commit.templatetext`: the file's commit
/// template wins over `commit.template`.
pub fn commit_template(worktree: &Path) -> Result<Option<String>, AppError> {
    read_template(worktree, active(worktree)?.and_then(|r| r.templates.commit))
}

/// The pull request template of the file, for "Create pull request…".
pub fn pull_request_template(worktree: &Path) -> Result<Option<String>, AppError> {
    read_template(
        worktree,
        active(worktree)?.and_then(|r| r.templates.pull_request),
    )
}

/// The file's protected branch patterns (added to the local ones; they cannot be lifted
/// locally). A file that does not apply protects nothing extra here, and the plan says so.
pub fn protected_patterns(worktree: &Path) -> Vec<String> {
    active(worktree)
        .ok()
        .flatten()
        .map(|r| r.protected.branches)
        .unwrap_or_default()
}

/// The commands the file runs for `hook`: empty unless the user trusted exactly the current
/// `hooks` section.
pub fn hooks(worktree: &Path, hook: &str) -> Vec<String> {
    let Ok(Some(rules)) = active(worktree) else {
        return Vec::new();
    };
    let Some(hash) = hooks_hash(&rules.hooks) else {
        return Vec::new();
    };
    if !matches!(trusted_hash(worktree), Ok(Some(t)) if t == hash) {
        return Vec::new();
    }
    rules
        .hooks
        .into_iter()
        .find(|h| h.hook == hook)
        .map(|h| h.run)
        .unwrap_or_default()
}

/// The hooks of the file that wait for trust, with their commands, for the notice that names
/// them. Empty when there is nothing to trust or it is trusted.
pub fn untrusted_hooks(worktree: &Path) -> Vec<TeamHook> {
    match state(worktree) {
        Ok(s) if !s.hooks_trusted => s.rules.map(|r| r.hooks).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The script that runs the trusted commands of `hook` (`sh`, stops at the first failure; the
/// hook's own arguments arrive as `$1`, `$2`, …), written under `.git/repotailor/team-hooks/`.
/// `None` when the file has nothing trusted for it.
pub fn hook_script(worktree: &Path, hook: &str) -> Result<Option<PathBuf>, AppError> {
    let commands = hooks(worktree, hook);
    if commands.is_empty() {
        return Ok(None);
    }
    let dir = own_dir(worktree)?.join("team-hooks");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(hook);
    let mut text = format!(
        "#!/bin/sh\n# Written by RepoTailor from {FILE} (hooks you approved). Do not edit.\nset -e\n"
    );
    for c in &commands {
        text.push_str(c);
        text.push('\n');
    }
    if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
        std::fs::write(&path, text)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(Some(path))
}

/// `false` when the file turns AI off for this repository.
pub fn ai_allowed(worktree: &Path) -> bool {
    active(worktree).ok().flatten().is_none_or(|r| r.ai.enabled)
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
        assert_eq!(FILE, ".repotailor.yml");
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
