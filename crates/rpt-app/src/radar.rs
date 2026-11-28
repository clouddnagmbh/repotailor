// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The conflict radar (wave 2, strand D): an in-memory merge of the current branch against its
//! upstream, the default branch and open pull requests, before anything is merged.
//!
//! The merge runs in an in-memory object store (the kit's `Repo::merge_forecast`): `.git` and
//! the working tree stay byte for byte the same. The radar opens no network connection: it
//! uses what the background fetch (wave 1, strand C) brought. It runs in the background after
//! `HEAD`, a target ref or the working copy changed (debounced), rests while an action runs
//! (`workspace::Activity`), and keeps its result in memory only.
//!
//! Targets ([`targets`]):
//! - **Upstream**: the current branch's upstream (what a pull merges).
//! - **Default branch**: the kit's `Repo::default_branch` (`origin/HEAD`, else `origin/main`,
//!   `origin/master`, `main`, `master`), left out when it is the upstream or the current branch.
//! - **Pull requests**: the open pull requests the app last listed from the Git host
//!   ([`Radar::set_pull_requests`]; the radar never asks the host itself) whose head is here:
//!   the review ref (`refs/repotailor/review/<host>/<number>`, also RequestTailor's) or the
//!   tracking branch of their source branch. As long as no listing is known, every review ref
//!   counts (without a title). A pull request from the current branch is left out.
//!
//! A missing target is no error: the radar has fewer forecasts. A target that cannot be computed
//! is named in `problems`, in plain words.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tk_git::Repo;
use tk_git_types::actions::GitMergeFile;
use tk_review::{PullRequest, PullState};

use crate::AppError;
use crate::workspace::Activity;

/// What the current branch is compared with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ForecastTarget {
    /// The branch's upstream (what a pull merges).
    Upstream,
    /// `origin/HEAD`, else `main` or `master` (local or on `origin`).
    DefaultBranch,
    /// An open pull request whose head is present locally.
    PullRequest { number: u64, title: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictForecast {
    pub target: ForecastTarget,
    /// Full name of the other side (`refs/remotes/origin/main`, a review ref, …).
    pub reference: String,
    /// The commit of the current branch.
    pub ours: String,
    /// The commit of the other side.
    pub theirs: String,
    /// Their merge base; `None`: unrelated histories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// Nothing comes in.
    pub up_to_date: bool,
    /// The current branch could move forward without a merge.
    pub fast_forward: bool,
    /// Every file both sides changed, with clean hunks and conflicts (kit's merge preview).
    pub files: Vec<GitMergeFile>,
    /// Files with at least one conflict.
    pub conflicts: u32,
    /// Files with uncommitted changes here that the other side changes too (a pull would stop).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uncommitted: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictRadar {
    /// The current branch (short name); `None`: detached or unborn (then no forecasts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub forecasts: Vec<ConflictForecast>,
    /// Unix seconds of the computation.
    pub computed: i64,
    /// A newer computation is running or due.
    #[serde(default)]
    pub pending: bool,
    /// Targets that could not be computed, plain words (never an error dialog).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

/// What the app, the CLI and the MCP server call (strand D).
pub trait ConflictRadarService: Send + Sync {
    /// The latest result (computes once if there is none yet).
    fn radar(&self, worktree: &Path) -> Result<ConflictRadar, AppError>;
    /// Computes again now.
    fn refresh(&self, worktree: &Path) -> Result<ConflictRadar, AppError>;
}

/// How long the state must stay the same after a change before the radar computes again.
pub const DEBOUNCE: Duration = Duration::from_millis(1500);

/// One target, resolved to a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub target: ForecastTarget,
    /// Full ref name.
    pub reference: String,
    /// The commit it points to.
    pub commit: String,
}

/// What a computation depends on: when it is unchanged, so is the radar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadarInput {
    /// Short name of the current branch; `None`: detached or unborn.
    pub branch: Option<String>,
    /// The commit of `HEAD`.
    pub ours: Option<String>,
    pub targets: Vec<Target>,
    /// Paths with local changes (leading `/`, renames with both paths), sorted.
    pub local: Vec<String>,
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The targets of the current branch (see the module documentation), from local refs only.
/// `pulls`: the open pull requests last listed from the host; `None`: no listing known.
pub fn targets(
    repo: &Repo,
    branch: &str,
    upstream: Option<&str>,
    pulls: Option<&[PullRequest]>,
) -> Result<Vec<Target>, AppError> {
    let refs = repo.refs()?;
    let find = |full: &str| refs.iter().find(|r| r.full == full);
    let current = format!("refs/heads/{branch}");
    let mut out: Vec<Target> = Vec::new();
    if let Some(up) = upstream
        && let Some(r) = refs
            .iter()
            .find(|r| r.name == up && r.kind == tk_git_types::graph::GitRefKind::Remote)
            .or_else(|| find(&format!("refs/heads/{up}")))
    {
        out.push(Target {
            target: ForecastTarget::Upstream,
            reference: r.full.clone(),
            commit: r.target.clone(),
        });
    }
    if let Some(default) = repo.default_branch()?
        && default != current
        && out.iter().all(|t| t.reference != default)
        && let Some(r) = find(&default)
    {
        out.push(Target {
            target: ForecastTarget::DefaultBranch,
            reference: default.clone(),
            commit: r.target.clone(),
        });
    }
    let reviews = repo.review_heads()?;
    let mut pull_targets: Vec<(u64, Target)> = Vec::new();
    match pulls {
        Some(pulls) => {
            for pr in pulls {
                if pr.state != PullState::Open || pr.source == branch {
                    continue;
                }
                let head = reviews
                    .iter()
                    .find(|h| h.number == pr.number)
                    .map(|h| (h.reference.clone(), h.commit.clone()))
                    .or_else(|| {
                        find(&format!("refs/remotes/origin/{}", pr.source))
                            .map(|r| (r.full.clone(), r.target.clone()))
                    });
                if let Some((reference, commit)) = head {
                    pull_targets.push((
                        pr.number,
                        Target {
                            target: ForecastTarget::PullRequest {
                                number: pr.number,
                                title: pr.title.clone(),
                            },
                            reference,
                            commit,
                        },
                    ));
                }
            }
        }
        None => {
            for h in reviews {
                if pull_targets.iter().any(|(n, _)| *n == h.number) {
                    continue;
                }
                pull_targets.push((
                    h.number,
                    Target {
                        target: ForecastTarget::PullRequest {
                            number: h.number,
                            title: String::new(),
                        },
                        reference: h.reference,
                        commit: h.commit,
                    },
                ));
            }
        }
    }
    pull_targets.sort_by_key(|(n, _)| *n);
    out.extend(pull_targets.into_iter().map(|(_, t)| t));
    Ok(out)
}

/// Reads what the radar of `worktree` depends on: the current branch, its targets, the paths
/// with local changes.
pub fn input(worktree: &Path, pulls: Option<&[PullRequest]>) -> Result<RadarInput, AppError> {
    let repo = crate::git::open(worktree)?;
    let wc = repo.working_copy()?;
    let mut local: BTreeSet<String> = BTreeSet::new();
    for f in &wc.files {
        local.insert(f.path.clone());
        if let Some(from) = &f.from {
            local.insert(from.clone());
        }
    }
    let targets = match (&wc.branch, wc.detached, &wc.head) {
        (Some(branch), false, Some(_)) => targets(&repo, branch, wc.upstream.as_deref(), pulls)?,
        _ => Vec::new(),
    };
    Ok(RadarInput {
        branch: wc.branch.filter(|_| !wc.detached && wc.head.is_some()),
        ours: wc.head,
        targets,
        local: local.into_iter().collect(),
    })
}

/// Computes the radar for `input` (read with [`input`] from the same repository).
pub fn compute_for(worktree: &Path, input: &RadarInput) -> Result<ConflictRadar, AppError> {
    let mut radar = ConflictRadar {
        branch: input.branch.clone(),
        forecasts: Vec::new(),
        computed: now_unix(),
        pending: false,
        problems: Vec::new(),
    };
    let (Some(_), Some(ours)) = (&input.branch, &input.ours) else {
        return Ok(radar);
    };
    if input.targets.is_empty() {
        return Ok(radar);
    }
    let repo = crate::git::open(worktree)?;
    for t in &input.targets {
        match repo.merge_forecast(ours, &t.commit) {
            Ok(mut f) => {
                merger_resolves(worktree, &mut f);
                let uncommitted = f
                    .incoming
                    .iter()
                    .filter(|p| input.local.binary_search(p).is_ok())
                    .cloned()
                    .collect();
                radar.forecasts.push(ConflictForecast {
                    target: t.target.clone(),
                    reference: t.reference.clone(),
                    ours: f.ours.clone(),
                    theirs: f.theirs.clone(),
                    base: f.base.clone(),
                    up_to_date: f.up_to_date,
                    fast_forward: f.fast_forward,
                    conflicts: u32::try_from(f.conflicts()).unwrap_or(u32::MAX),
                    files: f.files,
                    uncommitted,
                });
            }
            Err(e) => radar.problems.push(format!(
                "Could not forecast the merge with {}: {}",
                short_ref(&t.reference),
                AppError::from(e)
            )),
        }
    }
    Ok(radar)
}

/// Files the kit's forecast reports as conflicting that a merger plugin (seam N1, wave 3 strand
/// G) claims and merges without a conflict: the forecast says what RepoTailor's merge does, not
/// Git's line merge (the kit's forecast does not consult the merger). Anything the plugin cannot
/// read or decide stays as the kit said.
fn merger_resolves(worktree: &Path, f: &mut tk_git::MergeForecast) {
    let Some(merger) = crate::plugins::file_merger() else {
        return;
    };
    for file in f.files.iter_mut().filter(|m| !m.conflicts.is_empty()) {
        let rel = file.path.trim_start_matches('/').to_owned();
        if !merger.claims(&rel) {
            continue;
        }
        let side = |rev: &str| -> Option<Option<Vec<u8>>> {
            match crate::git::read::blob(worktree, Some(rev), &file.path) {
                Ok(b) => b.text.map(|t| Some(t.into_bytes())),
                Err(AppError::Git { message }) if message.contains("does not exist at") => {
                    Some(None)
                }
                Err(_) => None,
            }
        };
        let (Some(ours), Some(theirs)) = (side(&f.ours), side(&f.theirs)) else {
            continue;
        };
        let base = match &f.base {
            Some(b) => match side(b) {
                Some(base) => base,
                None => continue,
            },
            None => None,
        };
        let group = |bytes: Option<Vec<u8>>| {
            let mut files = tk_git_types::GroupFiles::new();
            if let Some(bytes) = bytes {
                files.insert(rel.clone(), bytes);
            }
            files
        };
        let Some(merged) = merger.merge(&group(base), &group(ours), &group(theirs)) else {
            continue;
        };
        if merged.paths.contains(&rel) && !merged.conflicts.contains_key(&rel) {
            file.semantic = true;
            file.clean = file.clean.saturating_add(1);
            file.conflicts.clear();
        }
    }
}

/// `origin/main` for `refs/remotes/origin/main`, `main` for `refs/heads/main`.
pub fn short_ref(full: &str) -> &str {
    full.strip_prefix("refs/heads/")
        .or_else(|| full.strip_prefix("refs/remotes/"))
        .unwrap_or(full)
}

/// Reads and computes the radar of `worktree` once.
pub fn compute(worktree: &Path, pulls: Option<&[PullRequest]>) -> Result<ConflictRadar, AppError> {
    compute_for(worktree, &input(worktree, pulls)?)
}

#[derive(Default)]
struct Entry {
    result: Option<ConflictRadar>,
    /// What `result` was computed for.
    computed_for: Option<RadarInput>,
    /// A different state seen since, and when it was first seen (the debounce).
    seen: Option<(RadarInput, Instant)>,
}

/// The app's radar ([`ConflictRadarService`]): results per working tree in memory, a background
/// pass ([`Radar::tick`]) that recomputes after a change once the state has settled, resting
/// while an action runs in the repository.
pub struct Radar {
    activity: Arc<Activity>,
    debounce: Duration,
    entries: Mutex<HashMap<PathBuf, Entry>>,
    pulls: Mutex<HashMap<PathBuf, Vec<PullRequest>>>,
}

impl Radar {
    /// `activity`: the app's record of running actions (the same the background fetch uses).
    pub fn new(activity: Arc<Activity>) -> Self {
        Self::with_debounce(activity, DEBOUNCE)
    }

    pub fn with_debounce(activity: Arc<Activity>, debounce: Duration) -> Self {
        Self {
            activity,
            debounce,
            entries: Mutex::default(),
            pulls: Mutex::default(),
        }
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Entry>> {
        self.entries.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The open pull requests the app listed from the Git host for `worktree` (it never asks the
    /// host itself). The next pass takes them into account.
    pub fn set_pull_requests(&self, worktree: &Path, pulls: Vec<PullRequest>) {
        self.pulls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(worktree.to_path_buf(), pulls);
    }

    fn read_input(&self, worktree: &Path) -> Result<RadarInput, AppError> {
        let pulls = self
            .pulls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(worktree)
            .cloned();
        input(worktree, pulls.as_deref())
    }

    /// Forgets every working tree not in `open` (closed tabs).
    pub fn retain(&self, open: &[PathBuf]) {
        self.entries().retain(|k, _| open.contains(k));
        self.pulls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|k, _| open.contains(k));
    }

    fn busy(&self, worktree: &Path) -> bool {
        self.activity.is_busy(&worktree.to_string_lossy())
    }

    fn store(&self, worktree: &Path, input: RadarInput, result: &ConflictRadar) {
        let mut entries = self.entries();
        let e = entries.entry(worktree.to_path_buf()).or_default();
        e.result = Some(result.clone());
        e.computed_for = Some(input);
        e.seen = None;
    }

    fn compute_now(&self, worktree: &Path) -> Result<ConflictRadar, AppError> {
        let input = self.read_input(worktree)?;
        let result = compute_for(worktree, &input)?;
        self.store(worktree, input, &result);
        Ok(result)
    }

    /// One background pass for `worktree` at `now`: rests while an action runs there; reads the
    /// state; computes at once when there is no result yet, else only after the state changed
    /// and then stayed the same for the debounce time. `true`: it computed a new result.
    pub fn tick(&self, worktree: &Path, now: Instant) -> Result<bool, AppError> {
        if self.busy(worktree) {
            return Ok(false);
        }
        let input = self.read_input(worktree)?;
        let due = {
            let mut entries = self.entries();
            let e = entries.entry(worktree.to_path_buf()).or_default();
            if e.result.is_none() {
                true
            } else if e.computed_for.as_ref() == Some(&input) {
                e.seen = None;
                false
            } else {
                match &e.seen {
                    Some((seen, since)) if *seen == input => {
                        now.saturating_duration_since(*since) >= self.debounce
                    }
                    _ => {
                        e.seen = Some((input.clone(), now));
                        if let Some(r) = &mut e.result {
                            r.pending = true;
                        }
                        false
                    }
                }
            }
        };
        if !due || self.busy(worktree) {
            return Ok(false);
        }
        let result = compute_for(worktree, &input)?;
        self.store(worktree, input, &result);
        Ok(true)
    }
}

impl ConflictRadarService for Radar {
    fn radar(&self, worktree: &Path) -> Result<ConflictRadar, AppError> {
        if let Some(r) = self.entries().get(worktree).and_then(|e| e.result.clone()) {
            return Ok(r);
        }
        self.compute_now(worktree)
    }

    fn refresh(&self, worktree: &Path) -> Result<ConflictRadar, AppError> {
        self.compute_now(worktree)
    }
}
