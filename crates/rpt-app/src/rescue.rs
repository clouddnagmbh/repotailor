// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Secret protection (wave 2, strand F): the scan before a push and the rescue
//! wizard for secrets already committed. The scan before every commit is wave 1's
//! (`crate::sync::SecretScanner`).
//!
//! - Before a push, every file the outgoing commits (those on no remote-tracking ref) add or
//!   change is scanned with the same scanner and markers as a commit; a finding stops the push
//!   with commit, path and line, the value masked.
//! - The rescue replaces the secret in the whole local, unpublished history (the kit's
//!   `rewrite_blobs`: untouched objects keep their ids), with backup refs, a dry run first
//!   ([`crate::dryrun::DryRun`]) and an undo. A branch whose affected commits are on a remote
//!   is refused with advice: revoke the secret (pushing rewritten history needs
//!   force-with-lease, wave 3).
//! - The secret itself never crosses this boundary and never reaches a log, an error message
//!   or the operation log (product principle 4).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tk_git::{HistoryEdit, HistoryVisitor, Repo};
use tk_git_types::actions::{GitAction, GitBlock, GitBlockReason, GitRefMove};
use tk_git_types::graph::{GitChangedFile, GitGraphPage, GitGraphQuery, GitRefKind};
use tk_git_types::{GitCommit, GitError, GitFileChange};

use crate::AppError;
use crate::dryrun::DryRun;
use crate::oplog::{OperationLog, OperationResult, OperationSource, OperationStart, crash_point};
use crate::sync;

/// A finding of the scanner in a commit (the kit's `SecretFinding` plus the commit).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitFinding {
    pub commit: String,
    #[serde(flatten)]
    pub finding: tk_scan::Finding,
}

/// What a push would send, scanned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutgoingScan {
    /// The branch that would be pushed (short name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// Where it would go (`refs/remotes/origin/x`); `None`: not published yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    /// The outgoing commits, newest first.
    pub commits: Vec<GitCommit>,
    pub findings: Vec<CommitFinding>,
}

/// Which secrets to remove from the history: findings as `scan_history` or `scan_outgoing`
/// reported them (the core finds the value again; it never comes from the UI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RescueRequest {
    pub findings: Vec<CommitFinding>,
    /// What replaces the value in every file of the history.
    pub replacement: String,
}

/// What the app, the CLI and the MCP server call (strand F).
pub trait SecretProtectionService: Send + Sync {
    fn scan_outgoing(&self, worktree: &Path) -> Result<OutgoingScan, AppError>;
    /// Every finding in the local history (branches and `HEAD`, not backups or tags).
    fn scan_history(&self, worktree: &Path) -> Result<Vec<CommitFinding>, AppError>;
    fn rescue_plan(&self, worktree: &Path, request: &RescueRequest) -> Result<DryRun, AppError>;
    fn rescue(&self, worktree: &Path, request: &RescueRequest)
    -> Result<OperationResult, AppError>;
}

type Result<T, E = AppError> = std::result::Result<T, E>;

/// The real service: the kit's history walk and rewrite, recorded in the operation log.
pub struct SecretProtection<'a> {
    /// Where the rescue is recorded (`begin` → `step` → `finish`). `None`: the operation log is
    /// not wired yet; scanning and previewing work, the rescue is refused (no write without a
    /// log, principle 3).
    pub log: Option<&'a dyn OperationLog>,
    pub source: OperationSource,
}

/// Seam in `Writer::push`: refuses a push (`push` or `publish`) whose outgoing commits contain a
/// secret. The refusal names commit, path and line with the value masked; nothing is sent.
pub fn check_push(repo: &Repo, _worktree: &Path, action: &GitAction) -> Result<()> {
    let branch = match action {
        GitAction::Publish { branch, .. } => Some(branch.as_str()),
        GitAction::Push => None,
        _ => return Ok(()),
    };
    let history = History::load(repo)?;
    let Some(tip) = history.tip_of(branch) else {
        return Ok(());
    };
    let (_, findings) = outgoing(repo, &history, &tip)?;
    if findings.is_empty() {
        return Ok(());
    }
    Err(AppError::Git {
        message: refusal(&findings),
    })
}

/// The refusal text of a stopped push: one line per finding, the value masked.
pub fn refusal(findings: &[CommitFinding]) -> String {
    let mut out = String::from(
        "Push stopped: a password, key or token is in a commit that has not been published yet.",
    );
    for f in findings.iter().take(10) {
        out.push_str(&format!(
            "\n- {} {}:{} {}: {}",
            short(&f.commit),
            f.finding.path,
            f.finding.line,
            f.finding.kind,
            f.finding.snippet
        ));
    }
    if findings.len() > 10 {
        out.push_str(&format!("\n- and {} more", findings.len() - 10));
    }
    out.push_str(
        "\nRemove it from your local history with the secret rescue, or, if it is not a secret, \
         mark the line with `repotailor-scan:allow`. If the secret was ever sent somewhere, revoke it.",
    );
    out
}

fn short(oid: &str) -> &str {
    oid.get(..7).unwrap_or(oid)
}

fn git_err(e: GitError) -> AppError {
    e.into()
}

// ---- the history as the scans see it ------------------------------------------------------

/// Every commit of the repository with its parents, and what a remote already has.
struct History {
    /// Commit ids, children before parents (the order of the kit's graph).
    order: Vec<String>,
    parents: HashMap<String, Vec<String>>,
    info: HashMap<String, GitCommit>,
    /// Commits reachable from a remote-tracking ref.
    published: HashSet<String>,
    page: GitGraphPage,
}

impl History {
    fn load(repo: &Repo) -> Result<Self> {
        let page = repo
            .commit_graph(&GitGraphQuery {
                skip: 0,
                limit: u32::MAX,
                refs: None,
            })
            .map_err(git_err)?;
        let mut order = Vec::with_capacity(page.commits.len());
        let mut parents = HashMap::new();
        let mut info = HashMap::new();
        for c in &page.commits {
            order.push(c.commit.oid.clone());
            parents.insert(c.commit.oid.clone(), c.parents.clone());
            info.insert(c.commit.oid.clone(), c.commit.clone());
        }
        let tips = page
            .refs
            .iter()
            .filter(|r| r.kind == GitRefKind::Remote)
            .map(|r| r.target.clone());
        let published = reach(&parents, tips);
        Ok(Self {
            order,
            parents,
            info,
            published,
            page,
        })
    }

    /// The commit a push of `branch` (`None`: the checked-out one) would send.
    fn tip_of(&self, branch: Option<&str>) -> Option<String> {
        match branch {
            Some(b) => self
                .page
                .refs
                .iter()
                .find(|r| r.kind == GitRefKind::Local && r.name == b)
                .map(|r| r.target.clone()),
            None => self.page.head.clone(),
        }
    }

    fn locals(&self) -> Vec<(String, String)> {
        self.page
            .refs
            .iter()
            .filter(|r| r.kind == GitRefKind::Local)
            .map(|r| (r.name.clone(), r.target.clone()))
            .collect()
    }
}

/// Everything reachable from `tips` (inclusive) along parents.
fn reach(
    parents: &HashMap<String, Vec<String>>,
    tips: impl Iterator<Item = String>,
) -> HashSet<String> {
    let mut seen = HashSet::new();
    let mut stack: Vec<String> = tips.collect();
    while let Some(id) = stack.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        if let Some(ps) = parents.get(&id) {
            stack.extend(ps.iter().cloned());
        }
    }
    seen
}

/// The unpublished commits behind `tip` (newest first) and the secrets in what they add or
/// change. A secret that stays through later commits is named once, at the commit that
/// introduced it.
fn outgoing(
    repo: &Repo,
    history: &History,
    tip: &str,
) -> Result<(Vec<GitCommit>, Vec<CommitFinding>)> {
    let behind_tip = reach(&history.parents, std::iter::once(tip.to_owned()));
    let commits: Vec<&String> = history
        .order
        .iter()
        .filter(|id| behind_tip.contains(*id) && !history.published.contains(*id))
        .collect();
    let scanner = sync::scanner();
    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    let mut found = Vec::new();
    // Parents first, so the first sighting is the introducing commit.
    for id in commits.iter().rev() {
        let changed = repo.changes(None, id).map_err(git_err)?;
        for file in changed {
            if file.change == GitFileChange::Deleted {
                continue;
            }
            let path = file.path.trim_start_matches('/');
            let Some(bytes) = repo.file_at(id, path).map_err(git_err)? else {
                continue;
            };
            let Some(text) = tk_scan::text_of(&bytes) else {
                continue;
            };
            for finding in scanner.scan(&[(path, text)]) {
                let key = (
                    finding.path.clone(),
                    finding.kind.clone(),
                    finding.snippet.clone(),
                );
                if seen.insert(key) {
                    found.push(CommitFinding {
                        commit: (*id).clone(),
                        finding,
                    });
                }
            }
        }
    }
    let rank: HashMap<&String, usize> = history
        .order
        .iter()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    found.sort_by(|a, b| {
        rank[&a.commit]
            .cmp(&rank[&b.commit])
            .then_with(|| a.finding.path.cmp(&b.finding.path))
            .then_with(|| a.finding.line.cmp(&b.finding.line))
    });
    let list = commits
        .iter()
        .filter_map(|id| history.info.get(*id).cloned())
        .collect();
    Ok((list, found))
}

/// Collects the secrets of the whole local history while the kit walks it.
struct ScanVisitor {
    scanner: tk_scan::Scanner<'static>,
    seen: HashSet<String>,
    /// blob id → findings (as reported at the path it was first seen).
    blobs: HashMap<String, Vec<tk_scan::Finding>>,
    commits: Vec<(GitCommit, Vec<(String, String)>)>,
}

impl HistoryVisitor for ScanVisitor {
    fn knows(&self, id: &str) -> bool {
        self.seen.contains(id)
    }
    fn blob(&mut self, id: &str, path: &str, content: &[u8]) {
        self.seen.insert(id.to_owned());
        if let Some(text) = tk_scan::text_of(content) {
            let found = self.scanner.scan(&[(path, text)]);
            if !found.is_empty() {
                self.blobs.insert(id.to_owned(), found);
            }
        }
    }
    fn commit(&mut self, commit: GitCommit, _parents: Vec<String>, files: Vec<(String, String)>) {
        self.commits.push((commit, files));
    }
}

fn scan_all(repo: &Repo) -> Result<Vec<CommitFinding>> {
    let mut v = ScanVisitor {
        scanner: sync::scanner(),
        seen: HashSet::new(),
        blobs: HashMap::new(),
        commits: Vec::new(),
    };
    repo.walk_history(&mut v, &mut |_, _| {}).map_err(git_err)?;
    // The oldest commit that has a secret (same place, same line) names it.
    let mut commits = std::mem::take(&mut v.commits);
    commits.sort_by(|a, b| a.0.time.cmp(&b.0.time).then_with(|| a.0.oid.cmp(&b.0.oid)));
    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    let mut out = Vec::new();
    for (commit, files) in commits {
        for (path, blob) in files {
            for f in v.blobs.get(&blob).into_iter().flatten() {
                let mut finding = f.clone();
                finding.path = path.clone();
                let key = (
                    finding.path.clone(),
                    finding.kind.clone(),
                    finding.snippet.clone(),
                );
                if seen.insert(key) {
                    out.push(CommitFinding {
                        commit: commit.oid.clone(),
                        finding,
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| {
        a.commit
            .cmp(&b.commit)
            .then_with(|| a.finding.path.cmp(&b.finding.path))
            .then_with(|| a.finding.line.cmp(&b.finding.line))
    });
    Ok(out)
}

// ---- the rescue ----------------------------------------------------------------------------

/// The values behind the findings of a request, found again in the commits. They stay in this
/// module: nothing here prints them.
fn values_of(repo: &Repo, request: &RescueRequest) -> Result<Vec<String>> {
    if request.findings.is_empty() {
        return Err(AppError::invalid("Choose at least one finding to remove."));
    }
    let replacement = request.replacement.as_str();
    if replacement.is_empty() || replacement.contains(['\n', '\r', '\0']) {
        return Err(AppError::invalid(
            "The replacement must be one line of text, for example {{removed}}.",
        ));
    }
    let scanner = sync::scanner();
    let mut values: BTreeSet<String> = BTreeSet::new();
    for f in &request.findings {
        let path = f.finding.path.trim_start_matches('/');
        let gone = || {
            AppError::invalid(format!(
                "{path}:{} no longer has this finding. Scan again.",
                f.finding.line
            ))
        };
        let bytes = repo
            .file_at(&f.commit, path)
            .map_err(git_err)?
            .ok_or_else(gone)?;
        let text = tk_scan::text_of(&bytes).ok_or_else(gone)?;
        let hits = scanner.scan_values(path, text);
        let (_, vals) = hits
            .into_iter()
            .find(|(h, _)| h.line == f.finding.line && h.kind == f.finding.kind)
            .ok_or_else(gone)?;
        values.extend(vals.into_iter().filter(|v| !v.is_empty()));
    }
    if values.is_empty() {
        return Err(AppError::invalid("Nothing to remove for these findings."));
    }
    if values.iter().any(|v| replacement.contains(v.as_str())) {
        return Err(AppError::invalid(
            "The replacement must not contain the secret.",
        ));
    }
    Ok(values.into_iter().collect())
}

/// Replaces every occurrence of each value; `None` when nothing changes.
fn replace_values(bytes: &[u8], values: &[String], replacement: &str) -> Option<Vec<u8>> {
    let mut current: Option<Vec<u8>> = None;
    for v in values {
        let hay = current.as_deref().unwrap_or(bytes);
        let needle = v.as_bytes();
        if needle.is_empty() || hay.len() < needle.len() {
            continue;
        }
        let mut out = Vec::with_capacity(hay.len());
        let (mut i, mut hit) = (0, false);
        while i < hay.len() {
            if hay[i..].starts_with(needle) {
                out.extend_from_slice(replacement.as_bytes());
                i += needle.len();
                hit = true;
            } else {
                out.push(hay[i]);
                i += 1;
            }
        }
        if hit {
            current = Some(out);
        }
    }
    current
}

/// Takes the values out of text that is shown or stored.
fn scrub(text: &str, values: &[String]) -> String {
    let mut out = text.to_owned();
    for v in values {
        if !v.is_empty() {
            out = out.replace(v.as_str(), "***");
        }
    }
    out
}

struct Affected {
    values: Vec<String>,
    /// Commits holding a value, and those that follow them on a local branch.
    rewritten: Vec<String>,
    /// Local branches that move (name, tip).
    branches: Vec<(String, String)>,
    /// Paths that change.
    paths: BTreeSet<String>,
    blocked: Option<GitBlock>,
    warnings: Vec<String>,
}

/// Finds out, without writing anything, what the rescue would rewrite and whether it may.
fn analyze(repo: &Repo, request: &RescueRequest) -> Result<Affected> {
    let values = values_of(repo, request)?;
    struct Seek<'v> {
        values: &'v [String],
        seen: HashSet<String>,
        hit: HashSet<String>,
        paths: BTreeMap<String, BTreeSet<String>>,
        commits: Vec<(String, Vec<String>, Vec<String>)>,
    }
    impl HistoryVisitor for Seek<'_> {
        fn knows(&self, id: &str) -> bool {
            self.seen.contains(id)
        }
        fn blob(&mut self, id: &str, _path: &str, content: &[u8]) {
            self.seen.insert(id.to_owned());
            if self.values.iter().any(|v| contains(content, v.as_bytes())) {
                self.hit.insert(id.to_owned());
            }
        }
        fn commit(&mut self, c: GitCommit, parents: Vec<String>, files: Vec<(String, String)>) {
            let mut blobs = Vec::new();
            for (path, blob) in files {
                self.paths.entry(blob.clone()).or_default().insert(path);
                blobs.push(blob);
            }
            self.commits.push((c.oid, parents, blobs));
        }
    }
    let mut seek = Seek {
        values: &values,
        seen: HashSet::new(),
        hit: HashSet::new(),
        paths: BTreeMap::new(),
        commits: Vec::new(),
    };
    repo.walk_history(&mut seek, &mut |_, _| {})
        .map_err(git_err)?;
    let history = History::load(repo)?;

    let affected: HashSet<String> = seek
        .commits
        .iter()
        .filter(|(_, _, blobs)| blobs.iter().any(|b| seek.hit.contains(b)))
        .map(|(id, _, _)| id.clone())
        .collect();
    let mut paths = BTreeSet::new();
    for blob in &seek.hit {
        paths.extend(seek.paths.get(blob).into_iter().flatten().cloned());
    }
    // Descendants of an affected commit are rewritten too (their parent changes).
    let mut children: HashMap<&String, Vec<&String>> = HashMap::new();
    for (id, parents, _) in &seek.commits {
        for p in parents {
            children.entry(p).or_default().push(id);
        }
    }
    let mut rewritten: HashSet<String> = HashSet::new();
    let mut stack: Vec<&String> = affected.iter().collect();
    while let Some(id) = stack.pop() {
        if rewritten.insert(id.clone())
            && let Some(cs) = children.get(id)
        {
            stack.extend(cs.iter().copied());
        }
    }
    let mut rewritten: Vec<String> = rewritten.into_iter().collect();
    let rank: HashMap<&String, usize> = history
        .order
        .iter()
        .enumerate()
        .map(|(i, id)| (id, i))
        .collect();
    rewritten.sort_by_key(|id| rank.get(id).copied().unwrap_or(usize::MAX));
    let rewrite_set: HashSet<&String> = rewritten.iter().collect();
    let branches: Vec<(String, String)> = history
        .locals()
        .into_iter()
        .filter(|(_, tip)| rewrite_set.contains(tip))
        .collect();

    let mut warnings = Vec::new();
    let mut blocked = None;
    let on_remote: Vec<&String> = affected
        .iter()
        .filter(|id| history.published.contains(*id))
        .collect();
    if affected.is_empty() {
        blocked = Some(GitBlock {
            reason: GitBlockReason::NothingToDo,
            message: "No commit holds this secret any more.".into(),
        });
    } else if !on_remote.is_empty() {
        let mut remotes: BTreeSet<String> = BTreeSet::new();
        for r in history
            .page
            .refs
            .iter()
            .filter(|r| r.kind == GitRefKind::Remote)
        {
            let reachable = reach(&history.parents, std::iter::once(r.target.clone()));
            if on_remote.iter().any(|id| reachable.contains(*id)) {
                remotes.insert(r.name.clone());
            }
        }
        let places = remotes.into_iter().collect::<Vec<_>>().join(", ");
        blocked = Some(GitBlock {
            reason: GitBlockReason::Published,
            message: format!(
                "The secret is in {} commit(s) that are already on {places}. Rewriting them would \
                 change history other people may have. Revoke the secret where it was issued \
                 (a new password, key or token) instead. Pushing rewritten history with \
                 force-with-lease comes in a later version of RepoTailor.",
                on_remote.len()
            ),
        });
    } else if let Err(e) = repo.check_rewrite() {
        let text = e.to_string();
        let reason = if text.contains("merge") {
            GitBlockReason::InProgress
        } else if text.contains("switch to a branch") {
            GitBlockReason::Detached
        } else {
            GitBlockReason::LocalChanges
        };
        blocked = Some(GitBlock {
            reason,
            message: scrub(&text, &values),
        });
    }
    for r in history
        .page
        .refs
        .iter()
        .filter(|r| r.kind == GitRefKind::Tag)
    {
        if rewrite_set.contains(&r.target) {
            warnings.push(format!(
                "The tag {} points at a commit that is rewritten. Tags are not moved, so it keeps the secret: delete it or move it yourself.",
                r.name
            ));
        }
    }
    Ok(Affected {
        values,
        rewritten,
        branches,
        paths,
        blocked,
        warnings,
    })
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// The Git directory shared by all working trees.
fn common_git_dir(workdir: &Path) -> Option<PathBuf> {
    let dot = workdir.join(".git");
    let dir = if dot.is_dir() {
        dot
    } else {
        let text = std::fs::read_to_string(&dot).ok()?;
        let target = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
        workdir.join(target)
    };
    match std::fs::read_to_string(dir.join("commondir")) {
        Ok(c) => Some(dir.join(c.trim())),
        Err(_) => Some(dir),
    }
}

/// How many refs live under `prefix` (loose or packed).
fn count_refs(git_dir: &Path, prefix: &str) -> usize {
    fn walk(dir: &Path) -> usize {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| {
                let p = e.path();
                if p.is_dir() { walk(&p) } else { 1 }
            })
            .sum()
    }
    let loose = walk(&git_dir.join(prefix));
    let packed = std::fs::read_to_string(git_dir.join("packed-refs"))
        .map(|t| {
            t.lines()
                .filter(|l| {
                    l.split_once(' ')
                        .is_some_and(|(_, n)| n.starts_with(prefix))
                })
                .count()
        })
        .unwrap_or(0);
    loose + packed
}

/// Where copies of the secret remain after a rescue (plain words). RepoTailor does not delete
/// them: the backup refs are what makes the rescue undoable.
fn copies_left(workdir: &Path, backup: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(prefix) = backup {
        out.push(format!(
            "The old commits are kept under {prefix}… so you can undo this; they still hold the secret until that backup is removed."
        ));
    }
    if let Some(dir) = common_git_dir(workdir) {
        let snaps = count_refs(&dir, "refs/repotailor/snapshots/");
        let parked = count_refs(&dir, "refs/repotailor/parked/");
        if snaps > 0 {
            out.push(format!(
                "{snaps} time machine snapshot(s) may still hold it until they expire."
            ));
        }
        if parked > 0 {
            out.push(format!(
                "{parked} parked change(s) may still hold it; check them in the list of parked changes."
            ));
        }
    }
    out
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

impl SecretProtectionService for SecretProtection<'_> {
    fn scan_outgoing(&self, worktree: &Path) -> Result<OutgoingScan> {
        let repo = crate::git::open(worktree)?;
        let history = History::load(&repo)?;
        let current = history
            .page
            .refs
            .iter()
            .find(|r| r.kind == GitRefKind::Local && r.current);
        let (branch, upstream) = (
            current.map(|r| r.name.clone()),
            current.and_then(|r| r.upstream.clone()),
        );
        let Some(tip) = history.tip_of(None) else {
            return Ok(OutgoingScan {
                branch,
                upstream,
                commits: Vec::new(),
                findings: Vec::new(),
            });
        };
        let (commits, findings) = outgoing(&repo, &history, &tip)?;
        Ok(OutgoingScan {
            branch,
            upstream: upstream.map(|u| format!("refs/remotes/{u}")),
            commits,
            findings,
        })
    }

    fn scan_history(&self, worktree: &Path) -> Result<Vec<CommitFinding>> {
        scan_all(&crate::git::open(worktree)?)
    }

    fn rescue_plan(&self, worktree: &Path, request: &RescueRequest) -> Result<DryRun> {
        let repo = crate::git::open(worktree)?;
        let a = analyze(&repo, request)?;
        let names: Vec<String> = a.branches.iter().map(|(n, _)| n.clone()).collect();
        let summary = match &a.blocked {
            Some(b) => b.message.clone(),
            None => format!(
                "Replace the secret in {} commit(s) on {}. Commits before the first one that holds it keep their ids.",
                a.rewritten.len(),
                names.join(", ")
            ),
        };
        let graph = repo
            .commit_graph(&GitGraphQuery {
                skip: 0,
                limit: 200,
                refs: (!names.is_empty())
                    .then(|| names.iter().map(|n| format!("refs/heads/{n}")).collect()),
            })
            .map_err(git_err)?;
        let mut warnings = a.warnings.clone();
        if a.blocked.is_none() {
            warnings.extend(copies_left(repo.workdir(), Some("refs/repotailor/backup/")));
        }
        Ok(DryRun {
            id: String::new(),
            summary,
            plan: None,
            refs: a
                .branches
                .iter()
                .map(|(n, tip)| GitRefMove {
                    name: format!("refs/heads/{n}"),
                    before: Some(tip.clone()),
                    // The ids of the new commits are not known before they are written.
                    after: Some(String::new()),
                })
                .collect(),
            graph,
            left_behind: a.rewritten.clone(),
            files: a
                .paths
                .iter()
                .map(|p| GitChangedFile {
                    path: format!("/{}", p.trim_start_matches('/')),
                    change: GitFileChange::Modified,
                    from: None,
                    binary: false,
                    extra: tk_git_types::NoExtra {},
                })
                .collect(),
            conflicts: Vec::new(),
            warnings,
            blocked: a.blocked,
            exact: false,
        })
    }

    fn rescue(&self, worktree: &Path, request: &RescueRequest) -> Result<OperationResult> {
        let Some(log) = self.log else {
            return Err(AppError::coming(2, "A", "the operation log"));
        };
        let repo = crate::git::open(worktree)?;
        let a = analyze(&repo, request)?;
        if let Some(b) = &a.blocked {
            return Err(AppError::Git {
                message: b.message.clone(),
            });
        }
        let replacement = request.replacement.clone();
        let values = a.values.clone();
        let mut pending = log.begin(
            worktree,
            OperationStart {
                action: "rescue-secret".into(),
                summary: format!(
                    "Remove a secret from {} commit(s) on {}",
                    a.rewritten.len(),
                    a.branches
                        .iter()
                        .map(|(n, _)| n.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                source: self.source,
                actor: crate::oplog::current_actor(),
                undoes: None,
            },
        )?;
        crash_point("rescue-before-rewrite");
        let mut edit = |bytes: &[u8]| replace_values(bytes, &values, &replacement);
        let done = repo.rewrite_blobs(
            &mut edit,
            &HistoryEdit {
                what: "secret rescue",
                detail: "secret removed from the history",
                unchanged: "no commit holds the secret any more",
            },
            now(),
            &mut || {
                crash_point("rescue-before-refs");
                Ok(())
            },
        );
        match done {
            Ok(rewrite) => {
                log.step(&mut pending, None)?;
                crash_point("rescue-before-log");
                let summary = format!(
                    "Removed a secret from {} commit(s) on {}",
                    rewrite.rewritten,
                    rewrite
                        .branches
                        .iter()
                        .map(|b| b.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                let operation = log.finish(pending, &summary)?;
                let mut message = summary;
                for note in copies_left(repo.workdir(), Some(&rewrite.backup)) {
                    message.push('\n');
                    message.push_str(&note);
                }
                for tag in &rewrite.tags {
                    message.push_str(&format!(
                        "\nThe tag {tag} still points at an old commit and keeps the secret."
                    ));
                }
                Ok(OperationResult {
                    message,
                    operation,
                    reload: true,
                    outcome: None,
                })
            }
            Err(e) => {
                let text = scrub(&e.to_string(), &values);
                // The attempt is logged too; nothing changed that the snapshot does not hold.
                let _ = log.finish(pending, &format!("failed: {text}"));
                Err(AppError::Git { message: text })
            }
        }
    }
}
