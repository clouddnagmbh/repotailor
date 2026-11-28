// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! `filter=lfs` through the kit's content filter seam (N11), the way `git-lfs filter-process`
//! does it, without `git-lfs`:
//!
//! - clean: the content goes into the local store, Git gets its pointer (a pointer or the empty
//!   file stays as it is);
//! - smudge: the pointer becomes the content from the local store; a missing object is
//!   downloaded first (one batch for a whole checkout, `prepare_smudge`); if that fails
//!   (offline, no credentials) the pointer stays, never a broken file. `GIT_LFS_SKIP_SMUDGE=1`
//!   skips downloading like git-lfs.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use tk_git::{CredentialSource, NoCredentials};
use tk_git_types::filter::{ContentFilter, FilterFile};
use tk_git_types::{GitError, GitResult};

use super::progress::Progress;
use super::transfer::Client;
use super::{FILTER, LfsPointer, endpoint, pointer, store};
use crate::AppError;

type Credentials = Arc<dyn CredentialSource + Send + Sync>;

static CREDENTIALS: RwLock<Option<Credentials>> = RwLock::new(None);

/// Installs where LFS transfers get credentials from (the app: the stored HTTPS credentials of
/// the keychain, the same as Git's). Without it, transfers go without credentials.
pub fn install_credentials(credentials: Credentials) {
    *CREDENTIALS.write().unwrap_or_else(|e| e.into_inner()) = Some(credentials);
}

pub(crate) fn credentials() -> Credentials {
    CREDENTIALS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(|| Arc::new(NoCredentials))
}

/// Git LFS as a content filter.
pub struct LfsFilter;

fn kit_error(e: AppError) -> GitError {
    GitError::Failed(e.to_string())
}

fn skip_smudge() -> bool {
    std::env::var_os("GIT_LFS_SKIP_SMUDGE").is_some_and(|v| v == "1" || v == "true")
}

/// Objects a checkout could not download lately, per endpoint: not asked for there again within
/// [`HOLD_OFF`] unless the user asks (`force`), so an offline checkout does not try once per
/// file. (A clone's checkout may find its endpoint only once `.lfsconfig` is written.)
static MISSED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
const HOLD_OFF: Duration = Duration::from_secs(30);

/// Downloads `wanted` from the default remote of the working tree; returns how many are still
/// missing (the caller keeps their pointers).
pub(crate) fn fetch(
    workdir: &Path,
    common_dir: &Path,
    wanted: &[LfsPointer],
    force: bool,
) -> Result<usize, AppError> {
    let still_missing = || wanted.iter().filter(|p| !store::has(common_dir, p)).count();
    let mut missing: Vec<LfsPointer> = wanted
        .iter()
        .filter(|p| !store::has(common_dir, p))
        .cloned()
        .collect();
    if missing.is_empty() {
        return Ok(0);
    }
    let Some(endpoint) = endpoint::discover(workdir, None)? else {
        return Err(AppError::not_found(
            "This repository has no remote to download LFS files from.",
        ));
    };
    let key = |p: &LfsPointer| format!("{}\0{}", endpoint.shown(), p.oid);
    let now = Instant::now();
    if !force {
        let missed = MISSED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = missed.as_ref() {
            missing.retain(|p| {
                m.get(&key(p))
                    .is_none_or(|t| now.duration_since(*t) > HOLD_OFF)
            });
        }
    }
    if missing.is_empty() {
        return Ok(still_missing());
    }
    let creds = credentials();
    let client = Client {
        endpoint: &endpoint,
        credentials: creds.as_ref(),
        ssh: crate::ssh::connector_for(workdir),
        common_dir,
        refname: None,
    };
    let result = client.download(&missing, &Progress::of(common_dir));
    let mut missed = MISSED.lock().unwrap_or_else(|e| e.into_inner());
    let m = missed.get_or_insert_with(HashMap::new);
    for p in &missing {
        if store::has(common_dir, p) {
            m.remove(&key(p));
        } else {
            m.insert(key(p), now);
        }
    }
    result?;
    Ok(still_missing())
}

impl ContentFilter for LfsFilter {
    fn handles(&self, name: &str) -> bool {
        name == FILTER
    }

    fn clean(&self, file: &FilterFile<'_>, data: Vec<u8>) -> GitResult<Vec<u8>> {
        if data.is_empty() || pointer::parse(&data).is_some() {
            return Ok(data);
        }
        let p = store::insert(file.common_dir, &data).map_err(kit_error)?;
        Ok(pointer::encode(&p))
    }

    fn smudge(&self, file: &FilterFile<'_>, data: Vec<u8>) -> GitResult<Vec<u8>> {
        let Some(p) = pointer::parse(&data) else {
            return Ok(data);
        };
        if let Some(content) = store::read(file.common_dir, &p) {
            return Ok(content);
        }
        if !skip_smudge() {
            // Offline or refused: the pointer stays (the LFS view offers "Download").
            let _ = fetch(
                file.workdir,
                file.common_dir,
                std::slice::from_ref(&p),
                false,
            );
        }
        Ok(store::read(file.common_dir, &p).unwrap_or(data))
    }

    fn prepare_smudge(&self, files: &[(FilterFile<'_>, &[u8])]) -> GitResult<()> {
        let Some((first, _)) = files.first() else {
            return Ok(());
        };
        if skip_smudge() {
            return Ok(());
        }
        let wanted: Vec<LfsPointer> = files
            .iter()
            .filter_map(|(_, d)| pointer::parse(d))
            .collect();
        let _ = fetch(first.workdir, first.common_dir, &wanted, false);
        Ok(())
    }
}
