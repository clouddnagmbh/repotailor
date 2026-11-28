// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The health check: [`HEALTH_CHECKS`](super::HEALTH_CHECKS), each a read. Nothing here changes
//! a byte of `.git`; the fixes are actions the app already has ([`HealthFix`]).

use std::collections::HashSet;
use std::path::Path;

use gix::ObjectId;

use super::branches::{open, other_tips};
use super::large::walk_tree;
use super::{HealthFinding, HealthFix, HealthReport, HealthSeverity, ObjectStats, OwnStats, gx};
use crate::AppError;
use crate::hooks::{HookService as _, Hooks};

/// What counts as too much (tests use small ones).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Git itself packs loose objects from about this many on (`gc.auto`).
    pub loose: u64,
    /// RepoTailor's own snapshots and logs are worth a look from this size on.
    pub own_bytes: u64,
    /// The connectivity walk stops after this many commits.
    pub commits: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            loose: 6_700,
            own_bytes: 256 * 1024 * 1024,
            commits: 100_000,
        }
    }
}

fn dir_bytes(dir: &Path) -> u64 {
    let mut total = 0;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    for e in rd.flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() => total += dir_bytes(&e.path()),
            Ok(_) => total += e.metadata().map(|m| m.len()).unwrap_or(0),
            Err(_) => {}
        }
    }
    total
}

fn object_stats(common: &Path) -> ObjectStats {
    let objects = common.join("objects");
    let mut stats = ObjectStats {
        bytes: dir_bytes(&objects),
        ..Default::default()
    };
    if let Ok(rd) = std::fs::read_dir(&objects) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.len() == 2 && name.bytes().all(|b| b.is_ascii_hexdigit()) {
                stats.loose += std::fs::read_dir(e.path())
                    .map(|d| d.flatten().count() as u64)
                    .unwrap_or(0);
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(objects.join("pack")) {
        stats.packs = rd
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "pack"))
            .count() as u32;
    }
    stats
}

/// What walking everything the regular refs reach found.
struct Connectivity {
    seen: HashSet<ObjectId>,
    broken: Option<String>,
}

fn connectivity(repo: &gix::Repository, limits: &Limits) -> Result<Connectivity, AppError> {
    let mut out = Connectivity {
        seen: HashSet::new(),
        broken: None,
    };
    let tips = other_tips(repo, &Default::default())?;
    if tips.is_empty() {
        return Ok(out);
    }
    let walk = match repo.rev_walk(tips).all() {
        Ok(w) => w,
        Err(e) => {
            out.broken = Some(e.to_string());
            return Ok(out);
        }
    };
    for (n, info) in walk.enumerate() {
        if n >= limits.commits {
            break;
        }
        let id = match info {
            Ok(i) => i.id,
            Err(e) => {
                out.broken = Some(e.to_string());
                break;
            }
        };
        out.seen.insert(id);
        let tree = match repo
            .find_commit(id)
            .map_err(gx)
            .and_then(|c| c.tree_id().map_err(gx))
        {
            Ok(t) => t.detach(),
            Err(e) => {
                out.broken = Some(format!("commit {id}: {e}"));
                break;
            }
        };
        let mut missing = None;
        let walked = walk_tree(repo, tree, "", &mut out.seen, &mut |blob, path| {
            if !repo.has_object(blob) && missing.is_none() {
                missing = Some(format!("{path} ({blob})"));
            }
            Ok(())
        });
        if let Some(m) = missing {
            out.broken = Some(format!("the file {m} is missing"));
            break;
        }
        if let Err(e) = walked {
            out.broken = Some(format!("a folder of commit {id} is unreadable: {e}"));
            break;
        }
    }
    Ok(out)
}

/// The size of the objects only RepoTailor's refs reach, the commits of its log and the length
/// of the log.
fn own_objects(
    repo: &gix::Repository,
    mut seen: HashSet<ObjectId>,
) -> Result<(u64, u32), AppError> {
    let mut tips = Vec::new();
    let mut oplog = None;
    for r in repo.references().map_err(gx)?.all().map_err(gx)? {
        let mut r = r.map_err(gx)?;
        let name = r.name().as_bstr().to_string();
        if !name.starts_with("refs/repotailor/") {
            continue;
        }
        if let Ok(id) = r.peel_to_id() {
            if name == crate::oplog::OPLOG_REF {
                oplog = Some(id.detach());
            }
            tips.push(id.detach());
        }
    }
    let mut operations = 0;
    if let Some(tip) = oplog {
        let walk = repo.rev_walk([tip]).first_parent_only().all().map_err(gx)?;
        operations = walk.filter(Result::is_ok).count() as u32;
    }
    let regular = other_tips(repo, &Default::default())?;
    let walk = repo.rev_walk(tips).with_hidden(regular).all().map_err(gx)?;
    let mut bytes = 0u64;
    for info in walk {
        let id = info.map_err(gx)?.id;
        if seen.insert(id) {
            bytes += repo.find_header(id).map_err(gx)?.size();
        }
        let tree = repo
            .find_commit(id)
            .map_err(gx)?
            .tree_id()
            .map_err(gx)?
            .detach();
        let mut add = Vec::new();
        walk_tree(repo, tree, "", &mut seen, &mut |blob, _| {
            add.push(blob);
            Ok(())
        })?;
        for b in add {
            bytes += repo.find_header(b).map_err(gx)?.size();
        }
    }
    Ok((bytes, operations))
}

fn operation_in_progress(git_dir: &Path) -> Option<&'static str> {
    [
        ("MERGE_HEAD", "a merge"),
        ("rebase-merge", "a rebase"),
        ("rebase-apply", "a rebase"),
        ("CHERRY_PICK_HEAD", "a cherry-pick"),
        ("REVERT_HEAD", "a revert"),
        ("BISECT_LOG", "a bisect"),
    ]
    .into_iter()
    .find(|(f, _)| git_dir.join(f).exists())
    .map(|(_, what)| what)
}

fn finding(
    id: &str,
    severity: HealthSeverity,
    title: impl Into<String>,
    detail: impl Into<String>,
    fix: Option<HealthFix>,
) -> HealthFinding {
    debug_assert!(super::HEALTH_CHECKS.contains(&id));
    HealthFinding {
        id: id.to_owned(),
        severity,
        title: title.into(),
        detail: detail.into(),
        fix,
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// The hooks that need a shell the machine lacks (Windows without Git for Windows), as the app
/// sees it.
pub fn real_hooks_problem(worktree: &Path) -> Option<String> {
    Hooks.environment(worktree).ok().and_then(|e| e.problem)
}

/// `hooks_problem` stands for the machine: tests hand in another one.
pub fn report(
    worktree: &Path,
    limits: &Limits,
    hooks_problem: &dyn Fn(&Path) -> Option<String>,
) -> Result<HealthReport, AppError> {
    use HealthSeverity::{Info, Problem, Warning};
    let repo = open(worktree)?;
    let common = repo.common_dir().to_path_buf();
    let objects = object_stats(&common);
    let mut findings = Vec::new();

    let partial = repo
        .config_snapshot()
        .boolean("extensions.partialclone")
        .is_some()
        || repo
            .config_snapshot()
            .string("extensions.partialclone")
            .is_some();
    let conn = if partial {
        Connectivity {
            seen: HashSet::new(),
            broken: None,
        }
    } else {
        connectivity(&repo, limits)?
    };
    if let Some(why) = &conn.broken {
        findings.push(finding(
            "connectivity",
            Problem,
            "Objects are missing or damaged",
            format!(
                "Git cannot read everything the branches point to: {why}. Fetching again from the remote usually brings the objects back; until then some history cannot be shown."
            ),
            None,
        ));
    }

    if let Some(what) = operation_in_progress(repo.git_dir()) {
        findings.push(finding(
            "operation-in-progress",
            Warning,
            format!("{} is half done", capital(what)),
            format!("{} has been started and not finished. Continue or abort it before you start something else.", capital(what)),
            Some(HealthFix::FinishOperation),
        ));
    }

    let current = repo
        .head_name()
        .ok()
        .flatten()
        .map(|n| n.shorten().to_string());
    if current.is_none() && repo.head_id().is_ok() {
        findings.push(finding(
            "detached-head",
            Warning,
            "HEAD is not on a branch",
            "New commits made here belong to no branch and are easy to lose. Switch to a branch, or create one here first.",
            Some(HealthFix::SwitchBranch),
        ));
    }

    if let Some(branch) = &current {
        let cfg = repo.config_snapshot();
        let has_remote = !repo.remote_names().is_empty();
        let has_upstream = cfg
            .string(format!("branch.{branch}.merge").as_str())
            .is_some();
        if has_remote && !has_upstream {
            findings.push(finding(
                "no-upstream",
                Info,
                format!("{branch} has no upstream"),
                "Pull and push do not know where this branch belongs. Publishing it sets the upstream.",
                Some(HealthFix::SetUpstream {
                    branch: branch.clone(),
                }),
            ));
        }
    }

    if objects.loose >= limits.loose {
        findings.push(finding(
            "loose-objects",
            Info,
            format!("{} loose objects", objects.loose),
            "Git keeps many objects as single files; packing them (`git gc` on the command line) makes the repository smaller and faster. RepoTailor does not repack for you.",
            None,
        ));
    }

    if common.join("shallow").is_file() {
        findings.push(finding(
            "shallow",
            Info,
            "A shallow clone",
            "Only part of the history is here. Older commits, blame and the time before the cut are not available until the history is fetched in full.",
            None,
        ));
    }

    let missing_lfs = crate::lfs::status(worktree)
        .map(|s| s.files.iter().filter(|f| !f.downloaded).count())
        .unwrap_or(0);
    if missing_lfs > 0 {
        findings.push(finding(
            "lfs-missing",
            Warning,
            format!("{} not downloaded", plural(missing_lfs, "LFS file is", "LFS files are")),
            "The working tree holds small pointer files where the real content should be. Download them to see the content.",
            Some(HealthFix::DownloadLfs),
        ));
    }

    let uninit = count_uninitialized(&crate::submodules::list(worktree).unwrap_or_default());
    if uninit > 0 {
        findings.push(finding(
            "submodules-uninitialized",
            Info,
            format!(
                "{} not initialized",
                plural(uninit, "submodule is", "submodules are")
            ),
            "The folder of the submodule is empty until it is initialized and cloned.",
            Some(HealthFix::InitSubmodules),
        ));
    }

    let (own_objects_bytes, operations) = own_objects(&repo, conn.seen)?;
    let own = OwnStats {
        snapshots: crate::timemachine::snapshots(worktree)
            .map(|s| s.len() as u32)
            .unwrap_or(0),
        operations,
        bytes: own_objects_bytes + dir_bytes(&common.join(crate::git::NAMESPACE.name())),
    };
    if own.bytes >= limits.own_bytes {
        findings.push(finding(
            "snapshots-size",
            Info,
            format!("RepoTailor's own history takes {}", mib(own.bytes)),
            "Snapshots and the operation log make Undo and the time machine possible. Applying the retention now removes what is older than the time machine keeps.",
            Some(HealthFix::PruneSnapshots),
        ));
    }

    if let Some(problem) = hooks_problem(worktree) {
        findings.push(finding(
            "hooks-shell",
            Warning,
            "Hooks cannot run",
            problem,
            None,
        ));
    }

    Ok(HealthReport {
        findings,
        objects,
        own,
    })
}

fn count_uninitialized(list: &[crate::submodules::SubmoduleInfo]) -> usize {
    list.iter()
        .map(|s| {
            usize::from(s.state == crate::submodules::SubmoduleState::Uninitialized)
                + count_uninitialized(&s.nested)
        })
        .sum()
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

fn mib(bytes: u64) -> String {
    format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
}
