// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Sparse checkout in cone mode, written like `git sparse-checkout set --cone` (git 2.39):
//! `.git/info/sparse-checkout` with the cone patterns, `extensions.worktreeConfig = true` in
//! `.git/config`, `core.sparseCheckout` and `core.sparseCheckoutCone` in the working tree's
//! `config.worktree`, the skip-worktree flags of the index and the files (through the kit's
//! `Repo::set_skip_worktree`). Turning it off writes `false` like `git sparse-checkout disable`
//! and keeps the pattern file. Patterns that are no cone are shown, not edited.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::SparseCheckout;
use super::files::{self, Result};
use crate::AppError;

/// The files of the sparse checkout of the working tree at `worktree`: `.git/config`,
/// `config.worktree`, `info/sparse-checkout`.
pub(crate) struct Paths {
    pub config: PathBuf,
    pub worktree_config: PathBuf,
    pub patterns: PathBuf,
}

pub(crate) fn paths(worktree: &Path) -> Result<Paths> {
    let git_dir = files::git_dir_of(&files::normal(worktree)).ok_or_else(|| {
        AppError::not_found(format!("{} is not a Git working tree", worktree.display()))
    })?;
    let common = files::common_of(&git_dir);
    Ok(Paths {
        config: common.join("config"),
        worktree_config: git_dir.join("config.worktree"),
        // Linked worktrees have their own patterns, as in Git.
        patterns: git_dir.join("info").join("sparse-checkout"),
    })
}

/// The folders of cone patterns, as `git sparse-checkout list` shows them.
pub(crate) fn cone_dirs(text: &str) -> Option<Vec<String>> {
    let mut positive: Vec<String> = Vec::new();
    let mut parents: Vec<String> = Vec::new();
    for line in text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        match line {
            "/*" | "!/*/" => continue,
            _ => {}
        }
        if let Some(rest) = line.strip_prefix("!/") {
            let dir = rest.strip_suffix("/*/")?;
            parents.push(unescape(dir));
        } else if let Some(rest) = line.strip_prefix('/') {
            let dir = rest.strip_suffix('/')?;
            positive.push(unescape(dir));
        } else {
            return None;
        }
    }
    Some(
        positive
            .into_iter()
            .filter(|d| !parents.contains(d))
            .collect(),
    )
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn escape(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            '*' | '?' | '[' | '\\' => vec!['\\', c],
            c => vec![c],
        })
        .collect()
}

/// The folders of a request: no leading or trailing `/`, sorted, without ones inside another.
pub(crate) fn normalize(patterns: &[String]) -> Result<Vec<String>> {
    let mut dirs: Vec<String> = Vec::new();
    for p in patterns {
        let d = p.trim().trim_start_matches('/').trim_end_matches('/');
        if d.is_empty() {
            continue;
        }
        if d.split('/')
            .any(|c| c.is_empty() || c == "." || c == ".." || c == ".git")
        {
            return Err(AppError::invalid(format!(
                "{p:?} is not a folder of the repository"
            )));
        }
        dirs.push(d.to_owned());
    }
    dirs.sort();
    dirs.dedup();
    let all = dirs.clone();
    dirs.retain(|d| {
        !all.iter()
            .any(|o| o != d && d.starts_with(&format!("{o}/")))
    });
    Ok(dirs)
}

/// The pattern file for the folders `dirs`, byte for byte as Git writes it.
pub(crate) fn cone_text(dirs: &[String]) -> String {
    let mut entries: BTreeMap<String, bool> = BTreeMap::new(); // folder → recursive
    for d in dirs {
        let mut parent = String::new();
        for part in d
            .split('/')
            .collect::<Vec<_>>()
            .split_last()
            .map(|(_, p)| p.to_vec())
            .unwrap_or_default()
        {
            if !parent.is_empty() {
                parent.push('/');
            }
            parent.push_str(part);
            entries.entry(parent.clone()).or_insert(false);
        }
        entries.insert(d.clone(), true);
    }
    let mut out = String::from("/*\n!/*/\n");
    for (dir, recursive) in entries {
        let e = escape(&dir);
        if recursive {
            out.push_str(&format!("/{e}/\n"));
        } else {
            out.push_str(&format!("/{e}/\n!/{e}/*/\n"));
        }
    }
    out
}

/// Skip-worktree in cone mode of `dirs`: every file except those at the top, below a listed
/// folder, or directly in a parent of one.
pub(crate) fn skip_of(dirs: &[String]) -> impl Fn(&str) -> bool + use<> {
    let dirs = dirs.to_vec();
    move |path: &str| {
        let parent = path.rsplit_once('/').map_or("", |(p, _)| p);
        let included = parent.is_empty()
            || dirs.iter().any(|d| {
                path.starts_with(&format!("{d}/")) || d.starts_with(&format!("{parent}/"))
            });
        !included
    }
}

/// What the files say (contents, `None`: absent).
fn read_from(
    worktree_config: Option<&str>,
    config: Option<&str>,
    patterns: Option<&str>,
) -> SparseCheckout {
    let parse = |t: Option<&str>| {
        t.and_then(|t| {
            gix::config::File::from_bytes_owned(
                &mut t.as_bytes().to_vec(),
                gix::config::file::Metadata::default(),
                Default::default(),
            )
            .ok()
        })
    };
    let (wt, main) = (parse(worktree_config), parse(config));
    let flag = |key: &str| {
        wt.as_ref()
            .and_then(|f| files::get_bool(f, "core", None, key))
            .or_else(|| {
                main.as_ref()
                    .and_then(|f| files::get_bool(f, "core", None, key))
            })
    };
    let enabled = flag("sparseCheckout").unwrap_or(false);
    let text = patterns.unwrap_or("");
    let dirs = cone_dirs(text);
    let cone = flag("sparseCheckoutCone").unwrap_or(dirs.is_some());
    let patterns = match (cone, dirs) {
        (true, Some(d)) => d,
        _ => text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(str::to_owned)
            .collect(),
    };
    SparseCheckout {
        enabled,
        cone,
        patterns,
    }
}

/// The sparse checkout of the working tree at `worktree`.
pub(crate) fn get(worktree: &Path) -> Result<SparseCheckout> {
    let p = paths(worktree)?;
    Ok(read_from(
        files::read_text(&p.worktree_config)?.as_deref(),
        files::read_text(&p.config)?.as_deref(),
        files::read_text(&p.patterns)?.as_deref(),
    ))
}

/// The contents the three files get for `sparse` (from what they hold now).
pub(crate) fn contents(
    worktree: &Path,
    sparse: &SparseCheckout,
) -> Result<BTreeMap<String, Option<String>>> {
    let p = paths(worktree)?;
    let mut out = BTreeMap::new();
    let key = |p: &Path| p.to_string_lossy().into_owned();
    // `.git/config`: the extension that makes `config.worktree` count.
    let mut config = files::read_config(&p.config)?;
    if sparse.enabled {
        config
            .set_raw_value_by("extensions", None, "worktreeConfig", "true")
            .map_err(|e| files::failed("cannot set extensions.worktreeConfig", e))?;
    }
    out.insert(key(&p.config), Some(config.to_bstring().to_string()));
    let mut wt = files::read_config(&p.worktree_config)?;
    let set = |f: &mut gix::config::File, section: &str, k: &str, v: bool| {
        f.set_raw_value_by(section, None, k, if v { "true" } else { "false" })
            .map(|_| ())
            .map_err(|e| files::failed("cannot set the sparse checkout", e))
    };
    let now = get(worktree)?;
    let was_on = now.enabled;
    if sparse.enabled {
        set(&mut wt, "core", "sparseCheckout", true)?;
        set(&mut wt, "core", "sparseCheckoutCone", true)?;
        out.insert(key(&p.worktree_config), Some(wt.to_bstring().to_string()));
        let dirs = normalize(&sparse.patterns)?;
        out.insert(key(&p.patterns), Some(cone_text(&dirs)));
    } else {
        if was_on || p.worktree_config.exists() {
            set(&mut wt, "core", "sparseCheckout", false)?;
            set(&mut wt, "core", "sparseCheckoutCone", false)?;
            set(&mut wt, "index", "sparse", false)?;
            out.insert(key(&p.worktree_config), Some(wt.to_bstring().to_string()));
        } else {
            out.insert(
                key(&p.worktree_config),
                files::read_text(&p.worktree_config)?,
            );
        }
        out.insert(key(&p.patterns), files::read_text(&p.patterns)?);
    }
    Ok(out)
}

/// Sets skip-worktree flags and files as the (future) contents `contents` of the three files
/// say: refused with nothing changed when a file to hide has local changes.
pub(crate) fn reapply_from(
    worktree: &Path,
    contents: &BTreeMap<String, Option<String>>,
) -> Result<()> {
    let p = paths(worktree)?;
    let at = |path: &Path| -> Option<String> {
        contents
            .get(&path.to_string_lossy().into_owned())
            .cloned()
            .unwrap_or_else(|| files::read_text(path).ok().flatten())
    };
    let s = read_from(
        at(&p.worktree_config).as_deref(),
        at(&p.config).as_deref(),
        at(&p.patterns).as_deref(),
    );
    let repo = crate::git::open(worktree)?;
    if !s.enabled {
        repo.set_skip_worktree(&|_| false)?;
        return Ok(());
    }
    if !s.cone {
        return Err(AppError::unsupported(
            "This sparse checkout uses patterns that are no cone; RepoTailor shows them but does not change them.",
        ));
    }
    let skip = skip_of(&s.patterns);
    repo.set_skip_worktree(&skip)?;
    Ok(())
}
