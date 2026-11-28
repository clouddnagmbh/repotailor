// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! What a repository knows of its submodules, read like `git submodule status --recursive`:
//! the gitlinks of the index, their names and URLs from `.gitmodules`, whether they are active
//! (`submodule.<name>.active`, `submodule.active`, or a URL in `.git/config`), and whether a
//! Git folder is checked out at their path.

use std::path::{Path, PathBuf};

use gix::bstr::ByteSlice;
use gix::index::entry::{Mode, Stage};

use super::files::{self, Result, failed};
use super::{SubmoduleInfo, SubmoduleState};

/// One repository that has submodules: its working tree and its common Git folder (where
/// `modules/<name>` and the configuration live).
#[derive(Debug, Clone)]
pub(crate) struct Super {
    pub workdir: PathBuf,
    pub common: PathBuf,
    /// Repository-relative path of `workdir` in the top repository (`""` for the top).
    pub prefix: String,
}

impl Super {
    pub fn of(workdir: &Path) -> Result<Self> {
        let workdir = files::normal(workdir);
        let git_dir = files::git_dir_of(&workdir).ok_or_else(|| {
            crate::AppError::not_found(format!("{} is not a Git working tree", workdir.display()))
        })?;
        Ok(Self {
            common: files::common_of(&git_dir),
            workdir,
            prefix: String::new(),
        })
    }

    pub fn config_path(&self) -> PathBuf {
        self.common.join("config")
    }

    pub fn gitmodules_path(&self) -> PathBuf {
        self.workdir.join(".gitmodules")
    }

    /// Where Git keeps the repository of the submodule `name`.
    pub fn module_dir(&self, name: &str) -> PathBuf {
        self.common.join("modules").join(name)
    }

    /// A path of this repository as the top repository names it (leading `/`).
    pub fn shown(&self, path: &str) -> String {
        if self.prefix.is_empty() {
            format!("/{path}")
        } else {
            format!("/{}/{path}", self.prefix)
        }
    }

    /// The submodule at `path` as the repository with submodules of its own.
    pub fn nested(&self, m: &Module) -> Self {
        Self {
            workdir: self.workdir.join(&m.path),
            common: self.module_dir(&m.name),
            prefix: if self.prefix.is_empty() {
                m.path.clone()
            } else {
                format!("{}/{}", self.prefix, m.path)
            },
        }
    }
}

/// A submodule as its repository records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Module {
    pub name: String,
    /// Repository-relative, no leading `/`.
    pub path: String,
    /// As written in `.gitmodules` (maybe relative).
    pub url: String,
    pub branch: Option<String>,
    /// The gitlink of the index; `None`: not in the index.
    pub recorded: Option<String>,
    pub conflict: bool,
}

/// An entry of `.gitmodules`: (name, path, url, branch).
pub(crate) type GitmodulesEntry = (String, String, String, Option<String>);

/// The entries of `.gitmodules` in `workdir`.
pub(crate) fn gitmodules(workdir: &Path) -> Result<Vec<GitmodulesEntry>> {
    let file = files::read_config(&workdir.join(".gitmodules"))?;
    let mut out = Vec::new();
    if let Some(sections) = file.sections_by_name("submodule") {
        for s in sections {
            let Some(name) = s.header().subsection_name() else {
                continue;
            };
            let name = name.to_str_lossy().into_owned();
            let value = |k: &str| s.value(k).map(|v| v.to_str_lossy().into_owned());
            let Some(path) = value("path") else { continue };
            out.push((
                name,
                path.trim_end_matches('/').to_owned(),
                value("url").unwrap_or_default(),
                value("branch"),
            ));
        }
    }
    Ok(out)
}

/// The submodules of `sup`: every gitlink of its index (as `git submodule status`), named by
/// `.gitmodules` (a gitlink without an entry there is named by its path).
pub(crate) fn modules(sup: &Super) -> Result<Vec<Module>> {
    let entries = gitmodules(&sup.workdir)?;
    let repo = files::open_gix(&sup.workdir)?;
    let index = repo
        .index_or_empty()
        .map_err(|e| failed("cannot read the index", e))?;
    let mut out: Vec<Module> = Vec::new();
    for e in index.entries() {
        if e.mode != Mode::COMMIT {
            continue;
        }
        let path = e.path(&index).to_str_lossy().into_owned();
        let conflict = e.stage() != Stage::Unconflicted;
        if let Some(m) = out.iter_mut().find(|m| m.path == path) {
            m.conflict |= conflict;
            if conflict {
                m.recorded = None;
            }
            continue;
        }
        let found = entries.iter().find(|(_, p, _, _)| *p == path);
        out.push(Module {
            name: found.map_or_else(|| path.clone(), |f| f.0.clone()),
            url: found.map(|f| f.2.clone()).unwrap_or_default(),
            branch: found.and_then(|f| f.3.clone()),
            recorded: (!conflict).then(|| e.id.to_string()),
            conflict,
            path,
        });
    }
    Ok(out)
}

/// Whether `m` is active in `sup` (git's `is_submodule_active`).
pub(crate) fn is_active(sup: &Super, m: &Module) -> Result<bool> {
    let config = files::read_config(&sup.config_path())?;
    if let Some(on) = files::get_bool(&config, "submodule", Some(&m.name), "active") {
        return Ok(on);
    }
    let patterns: Vec<String> = config
        .strings_by("submodule", None, "active")
        .unwrap_or_default()
        .into_iter()
        .map(|v| v.to_str_lossy().into_owned())
        .collect();
    if !patterns.is_empty() {
        return Ok(patterns.iter().any(|p| pathspec_match(p, &m.path)));
    }
    Ok(files::get(&config, "submodule", Some(&m.name), "url").is_some())
}

/// A simple pathspec: `*` matches anything (also `/`), `:(exclude)`/`:!` are not supported.
fn pathspec_match(spec: &str, path: &str) -> bool {
    let spec = spec.trim_start_matches(":(glob)");
    if spec == "." || spec == "*" || spec.is_empty() {
        return true;
    }
    fn glob(p: &[u8], s: &[u8]) -> bool {
        match (p.first(), s.first()) {
            (None, None) => true,
            (Some(b'*'), _) => glob(&p[1..], s) || (!s.is_empty() && glob(p, &s[1..])),
            (Some(a), Some(b)) if a == b => glob(&p[1..], &s[1..]),
            _ => false,
        }
    }
    glob(spec.as_bytes(), path.as_bytes())
        || path.starts_with(&format!("{}/", spec.trim_end_matches('/')))
}

/// A Git repository is checked out at the submodule's path.
pub(crate) fn populated(sup: &Super, m: &Module) -> bool {
    files::git_dir_of(&sup.workdir.join(&m.path)).is_some_and(|d| d.join("HEAD").is_file())
}

/// The URL `.gitmodules` gives, resolved like `git submodule init`: relative ones (`./`, `../`)
/// against the URL of the default remote of `sup`, else against its working tree.
pub(crate) fn resolve_url(sup: &Super, raw: &str) -> Result<String> {
    if !(raw.starts_with("./") || raw.starts_with("../")) {
        return Ok(raw.to_owned());
    }
    let config = files::read_config(&sup.config_path())?;
    let remote = current_branch(&sup.workdir)
        .and_then(|b| files::get(&config, "branch", Some(&b), "remote"))
        .unwrap_or_else(|| "origin".into());
    let base = files::get(&config, "remote", Some(&remote), "url")
        .unwrap_or_else(|| sup.workdir.to_string_lossy().replace('\\', "/"));
    Ok(join_url(&base, raw))
}

fn current_branch(workdir: &Path) -> Option<String> {
    let repo = files::open_gix(workdir).ok()?;
    let name = repo.head_name().ok()??;
    Some(name.shorten().to_str_lossy().into_owned())
}

/// `rel` (starting with `./` or `../`) against `base`, like Git's `relative_url`.
pub(crate) fn join_url(base: &str, rel: &str) -> String {
    let mut base = base.trim_end_matches('/').to_owned();
    let mut rel = rel;
    // `host:path` (scp-like): the colon separates like a slash.
    let scp = !base.contains("://") && base.find(':').is_some_and(|c| !base[..c].contains('/'));
    loop {
        if let Some(r) = rel.strip_prefix("./") {
            rel = r;
        } else if let Some(r) = rel.strip_prefix("../") {
            rel = r;
            let cut = if scp {
                base.rfind(['/', ':'])
            } else {
                base.rfind('/')
            };
            match cut {
                Some(i) if base.as_bytes()[i] == b':' => base.truncate(i + 1),
                Some(i) => base.truncate(i),
                None => base.clear(),
            }
        } else {
            break;
        }
    }
    if base.ends_with(':') || base.is_empty() {
        format!("{base}{rel}")
    } else {
        format!("{base}/{rel}")
    }
}

/// The state of `m` in `sup`, its checked-out commit, and whether its working tree has local
/// changes.
pub(crate) fn state_of(sup: &Super, m: &Module) -> Result<(SubmoduleState, Option<String>)> {
    if m.conflict {
        return Ok((SubmoduleState::Conflict, None));
    }
    if !is_active(sup, m)? || !populated(sup, m) {
        return Ok((SubmoduleState::Uninitialized, None));
    }
    let path = sup.workdir.join(&m.path);
    let head = files::head_id(&path);
    if head.is_some() && head != m.recorded {
        return Ok((SubmoduleState::OtherCommit, head));
    }
    if dirty(&path)? {
        return Ok((SubmoduleState::Modified, head));
    }
    Ok((SubmoduleState::Current, head))
}

/// The working tree at `path` has changes (tracked or untracked, as `git status` counts a
/// submodule's "modified content" and "untracked content").
pub(crate) fn dirty(path: &Path) -> Result<bool> {
    let repo = crate::git::open(path)?;
    Ok(!repo.status()?.files.is_empty())
}

/// [`SubmoduleInfo`] of every submodule of `sup`, recursively.
pub(crate) fn infos(sup: &Super) -> Result<Vec<SubmoduleInfo>> {
    let mut out = Vec::new();
    for m in modules(sup)? {
        let (state, checked_out) = state_of(sup, &m)?;
        let config = files::read_config(&sup.config_path())?;
        let url = files::get(&config, "submodule", Some(&m.name), "url").unwrap_or(m.url.clone());
        let nested = if matches!(
            state,
            SubmoduleState::Uninitialized | SubmoduleState::Conflict
        ) {
            Vec::new()
        } else {
            infos(&sup.nested(&m))?
        };
        out.push(SubmoduleInfo {
            name: m.name.clone(),
            path: sup.shown(&m.path),
            url,
            branch: m.branch.clone(),
            recorded: m.recorded.clone(),
            checked_out,
            state,
            nested,
        });
    }
    Ok(out)
}
