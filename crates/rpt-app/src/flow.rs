// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Git-Flow (wave 3, strand C; interface): the branch model of git-flow AVH with the same
//! configuration in `.git/config`, so `git flow` on the command line sees what the app sees
//! (principle 1). `init` writes the keys, `start` and `finish` are one operation each (finish:
//! `merge --no-ff` into develop, for release and hotfix also into master with a tag, then the
//! branch is deleted); undo through the operation log.

use std::path::{Path, PathBuf};

use gix::ObjectId;
use serde::{Deserialize, Serialize};
use tk_git_types::GitPullResult;
use tk_git_types::actions::{GitAction, GitActionResult, check_ref_name};
use tk_git_types::plumbing::GitCommitWrite;

use crate::AppError;
use crate::oplog::OperationResult;
use crate::sync::Writer;

/// The operation-log tags.
pub const ACTION_INIT: &str = "flow-init";
pub const ACTION_START: &str = "flow-start";
pub const ACTION_FINISH: &str = "flow-finish";
/// Written next to the others so `git flow` on the command line finds a complete configuration
/// (git-flow AVH asks for them); the app does not use them.
const KEY_BUGFIX: &str = "gitflow.prefix.bugfix";
const KEY_SUPPORT: &str = "gitflow.prefix.support";

/// The keys git-flow AVH writes.
pub const KEY_MASTER: &str = "gitflow.branch.master";
pub const KEY_DEVELOP: &str = "gitflow.branch.develop";
pub const KEY_FEATURE: &str = "gitflow.prefix.feature";
pub const KEY_RELEASE: &str = "gitflow.prefix.release";
pub const KEY_HOTFIX: &str = "gitflow.prefix.hotfix";
pub const KEY_VERSIONTAG: &str = "gitflow.prefix.versiontag";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FlowKind {
    Feature,
    Release,
    Hotfix,
}

/// The git-flow configuration of a repository (`None` fields: not initialized).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowConfig {
    pub initialized: bool,
    pub master: String,
    pub develop: String,
    pub feature: String,
    pub release: String,
    pub hotfix: String,
    /// Prefix of release and hotfix tags (often empty or `v`).
    pub version_tag: String,
}

impl Default for FlowConfig {
    /// What `git flow init -d` proposes.
    fn default() -> Self {
        Self {
            initialized: false,
            master: "main".into(),
            develop: "develop".into(),
            feature: "feature/".into(),
            release: "release/".into(),
            hotfix: "hotfix/".into(),
            version_tag: String::new(),
        }
    }
}

/// `start` or `finish` of one flow branch (`name` without the prefix).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowRequest {
    pub kind: FlowKind,
    pub name: String,
    /// `finish` of a release or hotfix: the tag message (`None`: the name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// What the app, the CLI and the MCP server call (strand C).
pub trait FlowService {
    fn config(&self, worktree: &Path) -> Result<FlowConfig, AppError>;
    fn init(&self, worktree: &Path, config: &FlowConfig) -> Result<OperationResult, AppError>;
    fn start(&self, worktree: &Path, request: &FlowRequest) -> Result<OperationResult, AppError>;
    fn finish(&self, worktree: &Path, request: &FlowRequest) -> Result<OperationResult, AppError>;
}

fn gx(e: impl std::fmt::Display) -> AppError {
    AppError::Git {
        message: format!("Git failed: {e}"),
    }
}

/// The repository's `.git/config` (the common one, shared by linked working trees).
fn config_path(worktree: &Path) -> Result<PathBuf, AppError> {
    Ok(gix::open(worktree).map_err(gx)?.common_dir().join("config"))
}

/// Reads the git-flow keys of `.git/config`; what is missing is what `git flow init -d` would
/// propose.
pub fn read_config(worktree: &Path) -> Result<FlowConfig, AppError> {
    let repo = gix::open(worktree).map_err(gx)?;
    let snap = repo.config_snapshot();
    let get = |key: &str| snap.string(key).map(|v| v.to_string());
    let defaults = FlowConfig::default();
    let master = get(KEY_MASTER);
    let develop = get(KEY_DEVELOP);
    Ok(FlowConfig {
        initialized: master.is_some() && develop.is_some() && get(KEY_FEATURE).is_some(),
        master: master.unwrap_or(defaults.master),
        develop: develop.unwrap_or(defaults.develop),
        feature: get(KEY_FEATURE).unwrap_or(defaults.feature),
        release: get(KEY_RELEASE).unwrap_or(defaults.release),
        hotfix: get(KEY_HOTFIX).unwrap_or(defaults.hotfix),
        version_tag: get(KEY_VERSIONTAG).unwrap_or(defaults.version_tag),
    })
}

/// Sets `keys` in `.git/config`, atomically, leaving everything else as it is.
fn write_keys(worktree: &Path, keys: &[(&str, &str)]) -> Result<(), tk_git_types::GitError> {
    let fail = |e: String| tk_git_types::GitError::Failed(e);
    let path = config_path(worktree).map_err(|e| fail(e.to_string()))?;
    let mut file =
        gix::config::File::from_path_no_includes(path.clone(), gix::config::Source::Local)
            .map_err(|e| fail(format!("cannot read .git/config: {e}")))?;
    for (key, value) in keys {
        let (section, name) = key.split_once('.').expect("section.key");
        let (sub, name) = name
            .split_once('.')
            .map_or((None, name), |(s, n)| (Some(s), n));
        file.set_raw_value_by(section, sub.map(gix::bstr::BStr::new), name, *value)
            .map_err(|e| fail(format!("cannot write {key}: {e}")))?;
    }
    let tmp = path.with_extension("repotailor-tmp");
    std::fs::write(&tmp, file.to_bstring()).map_err(|e| fail(e.to_string()))?;
    std::fs::rename(&tmp, &path).map_err(|e| fail(e.to_string()))?;
    Ok(())
}

fn branch_tip(repo: &gix::Repository, branch: &str) -> Result<Option<ObjectId>, AppError> {
    match repo
        .try_find_reference(format!("refs/heads/{branch}").as_str())
        .map_err(gx)?
    {
        Some(mut r) => Ok(Some(r.peel_to_id().map_err(gx)?.detach())),
        None => Ok(None),
    }
}

fn current_branch(worktree: &Path) -> Result<Option<String>, AppError> {
    Ok(crate::git::read::status(worktree)?.branch)
}

/// [`FlowService`] on the kit's actions and the operation log.
pub struct GitFlow<'a, 'w> {
    pub writer: &'a Writer<'w>,
}

/// How far a finish got: the steps of one operation, with the journal entries the log needs.
struct Run<'r, 'a> {
    rec: &'r mut crate::undo::Recording,
    writer: &'a Writer<'a>,
    worktree: &'a Path,
    /// Set when a merge stopped on conflicts: nothing after it runs.
    stopped: Option<Vec<String>>,
    reload: bool,
}

impl Run<'_, '_> {
    fn apply(&mut self, action: &GitAction) -> Result<GitActionResult, AppError> {
        let plan = self.writer.plan(self.worktree, action)?;
        if let Some(b) = plan.blocked {
            return Err(AppError::Git { message: b.message });
        }
        let done = self.writer.apply_unhooked(self.worktree, action)?;
        self.rec.step(done.undo.as_ref())?;
        self.reload |= done.reload;
        Ok(done)
    }

    fn switch(&mut self, branch: &str) -> Result<(), AppError> {
        if current_branch(self.worktree)?.as_deref() != Some(branch) {
            self.apply(&GitAction::Switch {
                target: branch.to_owned(),
            })?;
        }
        Ok(())
    }

    /// `git merge --no-ff <from>` into the checked-out branch `into`: a merge commit even where
    /// a fast-forward would do (the kit's merge fast-forwards, so that case writes the merge
    /// commit itself and moves the branch with `Rewrite`); nothing when `from` is in `into`
    /// already. `label` is how the message names it (`branch 'x'`, `tag 'v1'`).
    fn merge_no_ff(&mut self, into: &str, from: &str, label: &str) -> Result<(), AppError> {
        let repo = gix::open(self.worktree).map_err(gx)?;
        let (Some(ours), Some(theirs)) = (
            branch_tip(&repo, into)?,
            repo.rev_parse_single(from).ok().map(|i| i.detach()),
        ) else {
            return Err(AppError::not_found(format!(
                "cannot merge {from} into {into}"
            )));
        };
        let theirs = repo
            .find_object(theirs)
            .map_err(gx)?
            .peel_to_commit()
            .map_err(gx)?
            .id;
        let base = repo
            .merge_base(ours, theirs)
            .map_err(gx)?
            .map(|b| b.detach());
        if base == Some(theirs) {
            return Ok(());
        }
        if base == Some(ours) {
            let tree = repo
                .find_commit(theirs)
                .map_err(gx)?
                .tree_id()
                .map_err(gx)?;
            let kit = self.writer.open(self.worktree)?;
            let tip = kit.write_commit(
                &GitCommitWrite {
                    tree: tree.to_string(),
                    parents: vec![ours.to_string(), theirs.to_string()],
                    message: format!("{}\n", merge_subject(label, into)),
                    author: None,
                    committer: None,
                },
                self.writer.identity.as_ref(),
            )?;
            self.apply(&GitAction::Rewrite {
                branch: into.to_owned(),
                tip,
                summary: merge_subject(label, into),
            })?;
            return Ok(());
        }
        let done = self.apply(&GitAction::Merge {
            from: from.to_owned(),
        })?;
        match done.outcome {
            Some(GitPullResult::Conflicts { paths }) => self.stopped = Some(paths),
            // The kit words the merge commit "Merge x into develop"; git-flow's is git's own,
            // "Merge branch 'x' into develop". The message is the only thing to put right.
            Some(GitPullResult::Merged { .. }) => {
                self.apply(&GitAction::Amend {
                    message: Some(format!("{}\n", merge_subject(label, into))),
                    paths: Vec::new(),
                    staged: false,
                })?;
            }
            _ => {}
        }
        Ok(())
    }
}

impl GitFlow<'_, '_> {
    fn initialized(&self, worktree: &Path) -> Result<FlowConfig, AppError> {
        let config = read_config(worktree)?;
        if !config.initialized {
            return Err(AppError::invalid(
                "Git-Flow is not set up in this repository yet; initialize it first.",
            ));
        }
        Ok(config)
    }

    fn check_clean(&self, worktree: &Path, what: &str) -> Result<(), AppError> {
        let status = crate::git::read::status(worktree)?;
        if status
            .files
            .iter()
            .any(|f| f.state != tk_git_types::GitFileState::Untracked)
            || status.merging
        {
            return Err(AppError::Git {
                message: format!(
                    "{what} needs a clean working tree: commit or park your changes first."
                ),
            });
        }
        Ok(())
    }

    /// Runs `steps` as one operation and answers with its result.
    fn operation(
        &self,
        worktree: &Path,
        tag: &str,
        summary: &str,
        steps: impl FnOnce(&mut Run<'_, '_>) -> Result<(), AppError>,
    ) -> Result<OperationResult, AppError> {
        if crate::undo::operation_log().is_none() {
            return Err(AppError::unsupported(
                "There is no operation log, so this action would have no undo.",
            ));
        }
        let (run, op) = crate::undo::record(
            worktree,
            tag,
            summary,
            None,
            |rec| {
                let mut run = Run {
                    rec,
                    writer: self.writer,
                    worktree,
                    stopped: None,
                    reload: false,
                };
                steps(&mut run)?;
                Ok((run.stopped.take(), run.reload))
            },
            |(stopped, _)| match stopped {
                Some(_) => format!("{summary} (stopped on conflicts)"),
                None => summary.to_owned(),
            },
        )?;
        let (stopped, reload) = run;
        Ok(OperationResult {
            message: match &stopped {
                Some(paths) => format!(
                    "{summary} stopped: {} need your decision. Resolve and commit the merge, then finish again.",
                    if paths.len() == 1 {
                        "1 file".to_owned()
                    } else {
                        format!("{} files", paths.len())
                    }
                ),
                None => format!("{summary}."),
            },
            operation: op.ok_or_else(|| AppError::unsupported("the operation was not logged"))?,
            reload,
            outcome: stopped.map(|paths| GitPullResult::Conflicts { paths }),
        })
    }
}

fn valid(name: &str, what: &str) -> Result<(), AppError> {
    check_ref_name(name).map_err(|b| AppError::invalid(format!("{what}: {}", b.message)))
}

impl FlowService for GitFlow<'_, '_> {
    fn config(&self, worktree: &Path) -> Result<FlowConfig, AppError> {
        read_config(worktree)
    }

    /// `git flow init`: the keys of git-flow AVH in `.git/config`, `develop` created from the
    /// main branch when it is missing, and `develop` checked out, like AVH.
    fn init(&self, worktree: &Path, config: &FlowConfig) -> Result<OperationResult, AppError> {
        valid(&config.master, "main branch")?;
        valid(&config.develop, "development branch")?;
        if config.master == config.develop {
            return Err(AppError::invalid(
                "the main and the development branch must differ",
            ));
        }
        for (prefix, what) in [
            (&config.feature, "feature prefix"),
            (&config.release, "release prefix"),
            (&config.hotfix, "hotfix prefix"),
        ] {
            valid(&format!("{prefix}x"), what)?;
        }
        let repo = gix::open(worktree).map_err(gx)?;
        if branch_tip(&repo, &config.master)?.is_none() {
            return Err(AppError::not_found(format!(
                "There is no branch \"{}\": git-flow starts from the main branch, which needs a commit.",
                config.master
            )));
        }
        let develop_exists = branch_tip(&repo, &config.develop)?.is_some();
        let config = config.clone();
        self.operation(worktree, ACTION_INIT, "Set up Git-Flow", |run| {
            let keys = |c: &FlowConfig| -> Vec<(&'static str, String)> {
                let mut v = vec![
                    (KEY_MASTER, c.master.clone()),
                    (KEY_DEVELOP, c.develop.clone()),
                    (KEY_FEATURE, c.feature.clone()),
                    (KEY_RELEASE, c.release.clone()),
                    (KEY_HOTFIX, c.hotfix.clone()),
                    (KEY_VERSIONTAG, c.version_tag.clone()),
                ];
                v.push((KEY_BUGFIX, "bugfix/".into()));
                v.push((KEY_SUPPORT, "support/".into()));
                v
            };
            let keys = keys(&config);
            // The configuration goes through the kit's recorder: `.git/config` is part of what
            // its journal puts back.
            let kit = run.writer.open(run.worktree)?;
            let wt = run.worktree.to_path_buf();
            let borrowed: Vec<(&str, &str)> = keys.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let (_, entry) = kit.record(
                "flow-init-config",
                "Write the git-flow configuration",
                false,
                |_| write_keys(&wt, &borrowed),
            )?;
            run.rec.step(entry.as_ref())?;
            if !develop_exists {
                run.apply(&GitAction::CreateBranch {
                    name: config.develop.clone(),
                    start: config.master.clone(),
                    switch: false,
                })?;
            }
            run.switch(&config.develop)
        })
    }

    fn start(&self, worktree: &Path, request: &FlowRequest) -> Result<OperationResult, AppError> {
        let config = self.initialized(worktree)?;
        let (prefix, base, word) = match request.kind {
            FlowKind::Feature => (&config.feature, &config.develop, "feature"),
            FlowKind::Release => (&config.release, &config.develop, "release"),
            FlowKind::Hotfix => (&config.hotfix, &config.master, "hotfix"),
        };
        let name = format!("{prefix}{}", request.name);
        valid(&name, &format!("{word} name"))?;
        let repo = gix::open(worktree).map_err(gx)?;
        if branch_tip(&repo, &name)?.is_some() {
            return Err(AppError::Git {
                message: format!("The branch {name} exists already."),
            });
        }
        if branch_tip(&repo, base)?.is_none() {
            return Err(AppError::not_found(format!(
                "There is no branch \"{base}\"."
            )));
        }
        if request.kind == FlowKind::Release
            && let Some(other) = local_branches(&repo)?
                .into_iter()
                .find(|b| b.starts_with(prefix.as_str()))
        {
            return Err(AppError::Git {
                message: format!(
                    "There is a release in progress already ({other}); finish it first."
                ),
            });
        }
        let base = base.clone();
        self.operation(
            worktree,
            ACTION_START,
            &format!("Start {word} {}", request.name),
            |run| {
                run.apply(&GitAction::CreateBranch {
                    name,
                    start: base,
                    switch: true,
                })
                .map(|_| ())
            },
        )
    }

    fn finish(&self, worktree: &Path, request: &FlowRequest) -> Result<OperationResult, AppError> {
        let config = self.initialized(worktree)?;
        let (prefix, word) = match request.kind {
            FlowKind::Feature => (&config.feature, "feature"),
            FlowKind::Release => (&config.release, "release"),
            FlowKind::Hotfix => (&config.hotfix, "hotfix"),
        };
        let branch = format!("{prefix}{}", request.name);
        let repo = gix::open(worktree).map_err(gx)?;
        if branch_tip(&repo, &branch)?.is_none() {
            return Err(AppError::not_found(format!(
                "There is no branch \"{branch}\"."
            )));
        }
        for b in [&config.master, &config.develop] {
            if branch_tip(&repo, b)?.is_none() {
                return Err(AppError::not_found(format!("There is no branch \"{b}\".")));
            }
        }
        // A hotfix goes into the release in progress instead of develop, as git-flow does.
        let release = if request.kind == FlowKind::Hotfix {
            local_branches(&repo)?
                .into_iter()
                .find(|b| b.starts_with(config.release.as_str()))
        } else {
            None
        };
        self.check_clean(worktree, &format!("Finishing a {word}"))?;
        let tag = format!("{}{}", config.version_tag, request.name);
        let tag_message = request.message.clone().unwrap_or_else(|| tag.clone());
        let kind = request.kind;
        let config = config.clone();
        self.operation(
            worktree,
            ACTION_FINISH,
            &format!("Finish {word} {}", request.name),
            |run| {
                let branch_label = format!("branch '{branch}'");
                match kind {
                    FlowKind::Feature => {
                        run.switch(&config.develop)?;
                        run.merge_no_ff(&config.develop, &branch, &branch_label)?;
                    }
                    FlowKind::Release | FlowKind::Hotfix => {
                        run.switch(&config.master)?;
                        run.merge_no_ff(&config.master, &branch, &branch_label)?;
                        if run.stopped.is_some() {
                            return Ok(());
                        }
                        run.apply(&GitAction::CreateTag {
                            name: tag.clone(),
                            target: config.master.clone(),
                            message: Some(tag_message),
                        })?;
                        let back = release.clone().unwrap_or_else(|| config.develop.clone());
                        run.switch(&back)?;
                        run.merge_no_ff(&back, &tag, &format!("tag '{tag}'"))?;
                    }
                }
                if run.stopped.is_some() {
                    return Ok(());
                }
                run.apply(&GitAction::DeleteBranch {
                    name: branch.clone(),
                    force: false,
                })
                .map(|_| ())
            },
        )
    }
}

/// The subject `git merge` writes: "Merge branch 'x' into develop", without the destination for
/// `main` and `master` (`merge.suppressDest`).
fn merge_subject(label: &str, into: &str) -> String {
    if into == "main" || into == "master" {
        format!("Merge {label}")
    } else {
        format!("Merge {label} into {into}")
    }
}

fn local_branches(repo: &gix::Repository) -> Result<Vec<String>, AppError> {
    let mut out = Vec::new();
    for r in repo
        .references()
        .map_err(gx)?
        .local_branches()
        .map_err(gx)?
    {
        out.push(r.map_err(gx)?.name().shorten().to_string());
    }
    Ok(out)
}
