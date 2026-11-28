// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Identities with rules (wave 1, strand E).
//!
//! A profile is who commits (name, email), with which SSH key it connects and how it signs.
//! The right one is chosen per repository by rules; nothing is written to the user's Git
//! configuration, global or local (the commit carries the identity itself). The profiles are
//! the app's own data: `<config dir>/profiles.json` (`version` 1, written atomically, the previous
//! file kept as `profiles.json.bak`, a damaged or newer file is an error and never overwritten,
//! no secrets in it). A choice for one repository is `.git/repotailor/profile` (the profile id).

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tk_git_types::GitIdentity;
use tk_git_types::plumbing::GitSignature;

use crate::AppError;
use crate::signing::SigningFormat;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSigning {
    pub format: SigningFormat,
    /// SSH: the key's fingerprint (`SHA256:…`); GPG: the key id or fingerprint.
    pub key: String,
    /// Sign every commit with this profile (else only when asked).
    pub sign_commits: bool,
}

/// When a profile applies. A profile applies when **any** of its rules match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ProfileRule {
    /// The working tree is inside this folder (`~` allowed; the longest folder wins).
    Folder { path: String },
    /// Some remote's URL has this host (`github.com`) and, if given, this owner (`acme`).
    Remote {
        host: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        owner: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    /// Shown in the UI (`Work`, `Acme`).
    pub name: String,
    pub identity: GitIdentity,
    /// Fingerprint of the SSH key to connect with; `None`: what `~/.ssh/config` and the agent say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing: Option<ProfileSigning>,
    #[serde(default)]
    pub rules: Vec<ProfileRule>,
    /// Data of add-ons, by key (`[a-z0-9-]`, see [`EXTENSION_KEY_MAX`]). The core never reads,
    /// checks or changes a value: it writes them back as it loaded them (keys sorted). Never a
    /// secret (product principle 4).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

/// Longest key of [`Profile::extensions`].
pub const EXTENSION_KEY_MAX: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileList {
    pub profiles: Vec<Profile>,
    /// Applies when no rule matches; `None`: then the Git configuration's identity is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_id: Option<String>,
}

/// Why a profile was chosen, strongest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProfileReason {
    /// The user chose it for this repository.
    Chosen,
    Remote,
    Folder,
    Default,
    /// No profile applies.
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<Profile>,
    pub reason: ProfileReason,
}

/// What strands A, D and F ask strand E: which profile applies to this working tree. They test
/// against a fake; strand E implements it with the rules above.
pub trait ProfileLookup: Send + Sync {
    fn resolve(&self, worktree: &Path) -> Result<ResolvedProfile, AppError>;
}

/// The commands behind the settings page; one method per Tauri command `profiles_*`.
pub trait ProfilesService: ProfileLookup {
    fn list(&self) -> Result<ProfileList, AppError>;
    /// Adds or replaces (by `id`) a profile; the previous file becomes `profiles.json.bak`.
    fn save(&self, profile: &Profile) -> Result<ProfileList, AppError>;
    fn delete(&self, id: &str) -> Result<ProfileList, AppError>;
    fn set_default(&self, id: Option<&str>) -> Result<ProfileList, AppError>;
    /// Chooses a profile for one repository (`None`: back to the rules).
    fn assign(&self, worktree: &Path, id: Option<&str>) -> Result<ResolvedProfile, AppError>;
}

// ---------------------------------------------------------------------------------------------
// Resolution
// ---------------------------------------------------------------------------------------------

/// Everything the rules look at: a pure value, so the order of resolution is a table test.
#[derive(Debug, Clone, Default)]
pub struct ResolveContext {
    /// The working tree.
    pub worktree: PathBuf,
    /// For `~` in folder rules.
    pub home: Option<PathBuf>,
    /// The URLs of all remotes of the repository (fetch and push).
    pub remote_urls: Vec<String>,
    /// The profile chosen for this repository (`.git/repotailor/profile`), if any.
    pub chosen: Option<String>,
}

/// Host and owner (first path segment) of a remote URL, lower case. `None` for local paths.
/// Handles `https://host/owner/repo`, `ssh://git@host:22/owner/repo` and `git@host:owner/repo`.
pub fn parse_remote(url: &str) -> Option<(String, Option<String>)> {
    let url = url.trim();
    let (authority, path) = if let Some((_, rest)) = url.split_once("://") {
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        (authority.to_owned(), path.to_owned())
    } else {
        // scp-like `[user@]host:path`; a slash before the colon or a one-letter host (`C:\`)
        // is a local path.
        let (left, path) = url.split_once(':')?;
        if left.contains('/') || left.contains('\\') || left.len() == 1 {
            return None;
        }
        (left.to_owned(), path.to_owned())
    };
    let host = authority
        .rsplit_once('@')
        .map_or(authority.as_str(), |x| x.1);
    let host = if host.starts_with('[') {
        host.split_once(']')
            .map_or(host, |x| x.0)
            .trim_start_matches('[')
    } else {
        host.split_once(':').map_or(host, |x| x.0)
    };
    if host.is_empty() {
        return None;
    }
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let owner = (segments.len() >= 2).then(|| segments[0].to_lowercase());
    Some((host.to_lowercase(), owner))
}

fn normalized(path: &Path) -> Vec<String> {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    canonical
        .components()
        .filter(|c| !matches!(c, std::path::Component::CurDir))
        .map(|c| {
            let s = c.as_os_str().to_string_lossy().into_owned();
            if cfg!(windows) { s.to_lowercase() } else { s }
        })
        .collect()
}

fn expand(path: &str, home: Option<&Path>) -> PathBuf {
    let path = path.trim();
    if path == "~" {
        return home.map(Path::to_path_buf).unwrap_or_else(|| path.into());
    }
    if let (Some(rest), Some(home)) = (
        path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")),
        home,
    ) {
        return home.join(rest);
    }
    PathBuf::from(path)
}

/// Picks the profile that applies, strongest first: the choice for the repository, a remote rule
/// (host with owner before host alone), a folder rule (the longest folder), the default profile.
/// Equals are decided by the order of the list. A choice or default that names a deleted profile
/// is skipped, not an error.
pub fn choose(list: &ProfileList, ctx: &ResolveContext) -> ResolvedProfile {
    let by_id = |id: &str| list.profiles.iter().find(|p| p.id == id).cloned();
    let found = |profile: Profile, reason| ResolvedProfile {
        profile: Some(profile),
        reason,
    };
    if let Some(p) = ctx.chosen.as_deref().and_then(by_id) {
        return found(p, ProfileReason::Chosen);
    }

    let remotes: Vec<(String, Option<String>)> = ctx
        .remote_urls
        .iter()
        .filter_map(|u| parse_remote(u))
        .collect();
    let mut best: Option<(u8, &Profile)> = None;
    for p in &list.profiles {
        for rule in &p.rules {
            let ProfileRule::Remote { host, owner } = rule else {
                continue;
            };
            let (host, owner) = (
                host.trim().to_lowercase(),
                owner.as_ref().map(|o| o.trim().to_lowercase()),
            );
            let hit = remotes
                .iter()
                .any(|(h, o)| *h == host && owner.as_ref().is_none_or(|w| o.as_ref() == Some(w)));
            let score = u8::from(owner.is_some());
            if hit && best.is_none_or(|(s, _)| score > s) {
                best = Some((score, p));
            }
        }
    }
    if let Some((_, p)) = best {
        return found(p.clone(), ProfileReason::Remote);
    }

    let tree = normalized(&ctx.worktree);
    let mut best: Option<(usize, &Profile)> = None;
    for p in &list.profiles {
        for rule in &p.rules {
            let ProfileRule::Folder { path } = rule else {
                continue;
            };
            let folder = normalized(&expand(path, ctx.home.as_deref()));
            let hit = !folder.is_empty() && tree.starts_with(&folder);
            if hit && best.is_none_or(|(len, _)| folder.len() > len) {
                best = Some((folder.len(), p));
            }
        }
    }
    if let Some((_, p)) = best {
        return found(p.clone(), ProfileReason::Folder);
    }

    if let Some(p) = list.default_id.as_deref().and_then(by_id) {
        return found(p, ProfileReason::Default);
    }
    ResolvedProfile {
        profile: None,
        reason: ProfileReason::None,
    }
}

// ---------------------------------------------------------------------------------------------
// Who commits
// ---------------------------------------------------------------------------------------------

/// Where the identity of a commit comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentitySource {
    Profile,
    /// `user.name` and `user.email` of the Git configuration.
    GitConfig,
    /// Neither: the commit form must ask, never guess.
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitIdentity {
    pub identity: Option<GitIdentity>,
    pub source: IdentitySource,
}

/// The identity a commit carries: the resolved profile's, else the Git configuration's, else
/// none (then the caller asks the user). Nothing is written anywhere.
pub fn commit_identity(
    resolved: &ResolvedProfile,
    git_config: Option<GitIdentity>,
) -> CommitIdentity {
    if let Some(p) = &resolved.profile {
        return CommitIdentity {
            identity: Some(p.identity.clone()),
            source: IdentitySource::Profile,
        };
    }
    match git_config {
        Some(identity) => CommitIdentity {
            identity: Some(identity),
            source: IdentitySource::GitConfig,
        },
        None => CommitIdentity {
            identity: None,
            source: IdentitySource::Missing,
        },
    }
}

/// The signature line of `identity` at `time` (Unix seconds, `offset` minutes east of UTC);
/// author and committer are the same, as `git commit` writes them with one identity.
pub fn signature(identity: &GitIdentity, time: i64, offset: i32) -> GitSignature {
    GitSignature {
        name: identity.name.clone(),
        email: identity.email.clone(),
        time,
        offset,
    }
}

// ---------------------------------------------------------------------------------------------
// The file and the service
// ---------------------------------------------------------------------------------------------

/// Version of `profiles.json`.
pub const PROFILES_VERSION: u32 = 1;
/// File name in the app's config folder.
pub const FILE: &str = "profiles.json";

#[derive(Serialize, Deserialize)]
struct ProfilesFile {
    version: u32,
    #[serde(flatten)]
    list: ProfileList,
}

fn io_err(path: &Path, e: std::io::Error) -> AppError {
    AppError::Io {
        message: format!("{}: {e}", path.display()),
    }
}

/// Reads `profiles.json`: missing is empty; damaged or newer is an error.
pub fn load_file(path: &Path) -> Result<ProfileList, AppError> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ProfileList {
                profiles: Vec::new(),
                default_id: None,
            });
        }
        Err(e) => return Err(io_err(path, e)),
    };
    let file: ProfilesFile = serde_json::from_str(&text)
        .map_err(|e| AppError::invalid(format!("{}: {e}", path.display())))?;
    if file.version > PROFILES_VERSION {
        return Err(AppError::invalid(format!(
            "{}: version {} is newer than this app ({PROFILES_VERSION})",
            path.display(),
            file.version
        )));
    }
    let mut list = file.list;
    let mut seen = std::collections::HashSet::new();
    list.profiles.retain(|p| seen.insert(p.id.clone()));
    if list
        .default_id
        .as_deref()
        .is_some_and(|d| !list.profiles.iter().any(|p| p.id == d))
    {
        list.default_id = None;
    }
    Ok(list)
}

/// Writes atomically (temporary file, then rename); the previous file stays as `.bak`.
pub fn save_file(path: &Path, list: &ProfileList) -> Result<(), AppError> {
    let file = ProfilesFile {
        version: PROFILES_VERSION,
        list: list.clone(),
    };
    let json = serde_json::to_string_pretty(&file).map_err(|e| AppError::invalid(e.to_string()))?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    }
    if path.exists() {
        let mut bak = path.as_os_str().to_owned();
        bak.push(".bak");
        fs::copy(path, PathBuf::from(bak)).map_err(|e| io_err(path, e))?;
    }
    let tmp = path.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp).map_err(|e| io_err(&tmp, e))?;
        f.write_all(json.as_bytes()).map_err(|e| io_err(&tmp, e))?;
        f.sync_all().map_err(|e| io_err(&tmp, e))?;
    }
    fs::rename(&tmp, path).map_err(|e| io_err(path, e))
}

fn bad_text(s: &str) -> bool {
    s.trim().is_empty() || s.contains(['<', '>', '\n', '\r'])
}

fn validate(p: &Profile) -> Result<(), AppError> {
    if p.id.trim().is_empty() {
        return Err(AppError::invalid("a profile needs an id"));
    }
    if p.name.trim().is_empty() {
        return Err(AppError::invalid("a profile needs a name"));
    }
    if bad_text(&p.identity.name) || bad_text(&p.identity.email) {
        return Err(AppError::invalid(
            "name and email are required (without < > or line breaks)",
        ));
    }
    if p.signing.as_ref().is_some_and(|s| s.key.trim().is_empty()) {
        return Err(AppError::invalid("the signing key is empty"));
    }
    if let Some(key) = p.extensions.keys().find(|k| {
        k.is_empty()
            || k.len() > EXTENSION_KEY_MAX
            || !k
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    }) {
        return Err(AppError::invalid(format!(
            "`{key}` is not a valid key for profile data (lowercase letters, digits and `-`)"
        )));
    }
    for rule in &p.rules {
        let empty = match rule {
            ProfileRule::Folder { path } => path.trim().is_empty(),
            ProfileRule::Remote { host, owner } => {
                host.trim().is_empty() || owner.as_ref().is_some_and(|o| o.trim().is_empty())
            }
        };
        if empty {
            return Err(AppError::invalid("a rule must not be empty"));
        }
    }
    Ok(())
}

struct State {
    list: ProfileList,
    /// The file could not be read: nothing is written until it is repaired or removed.
    damaged: Option<AppError>,
}

/// The profiles of the app: `<config dir>/profiles.json`, the choice per repository in
/// `<git dir>/repotailor/profile`. Never touches the Git configuration.
pub struct Profiles {
    file: PathBuf,
    home: Option<PathBuf>,
    state: Mutex<State>,
    /// "Commit as this profile, this once": in memory only, per working tree, ends with the
    /// commit ([`Profiles::finish_commit`]) or the app.
    once: Mutex<std::collections::HashMap<PathBuf, String>>,
}

impl Profiles {
    pub fn load(config_dir: &Path, home: Option<PathBuf>) -> Self {
        let file = config_dir.join(FILE);
        let state = match load_file(&file) {
            Ok(list) => State {
                list,
                damaged: None,
            },
            Err(e) => State {
                list: ProfileList {
                    profiles: Vec::new(),
                    default_id: None,
                },
                damaged: Some(e),
            },
        };
        Self {
            file,
            home,
            state: Mutex::new(state),
            once: Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// The error that keeps the file from being used, if any (to show once at start).
    pub fn problem(&self) -> Option<AppError> {
        self.lock().damaged.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Applies `f` to a copy, writes it, and only then keeps it.
    fn change(
        &self,
        f: impl FnOnce(&mut ProfileList) -> Result<(), AppError>,
    ) -> Result<ProfileList, AppError> {
        let mut state = self.lock();
        if let Some(e) = &state.damaged {
            return Err(e.clone());
        }
        let mut next = state.list.clone();
        f(&mut next)?;
        save_file(&self.file, &next)?;
        state.list = next.clone();
        Ok(next)
    }

    fn context(&self, worktree: &Path) -> ResolveContext {
        // Without the SSH connector: it resolves the profile of this repository itself.
        let remote_urls = crate::git::open_plain(worktree)
            .and_then(|r| r.remotes().map_err(AppError::from))
            .map(|remotes| {
                remotes
                    .into_iter()
                    .flat_map(|r| std::iter::once(r.url).chain(r.push_url))
                    .collect()
            })
            .unwrap_or_default();
        ResolveContext {
            worktree: worktree.to_path_buf(),
            home: self.home.clone(),
            remote_urls,
            chosen: self
                .once
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get(worktree)
                .cloned()
                .or_else(|| read_choice(worktree)),
        }
    }

    /// Chooses a profile for the next commit in `worktree` only (`None`: forget that). Nothing is
    /// written: the commit form's "commit as …".
    pub fn assign_once(
        &self,
        worktree: &Path,
        id: Option<&str>,
    ) -> Result<ResolvedProfile, AppError> {
        if let Some(id) = id
            && !self.lock().list.profiles.iter().any(|p| p.id == id)
        {
            return Err(AppError::not_found(format!("no profile {id}")));
        }
        {
            let mut once = self.once.lock().unwrap_or_else(|e| e.into_inner());
            match id {
                Some(id) => {
                    once.insert(worktree.to_path_buf(), id.to_owned());
                }
                None => {
                    once.remove(worktree);
                }
            }
        }
        self.resolve(worktree)
    }

    /// The commit is made: the "this once" choice ends. Whoever writes commits (strand F) calls
    /// this after a successful commit.
    pub fn finish_commit(&self, worktree: &Path) {
        self.once
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(worktree);
    }
}

/// The directory that holds the repository's own files: `.git`, or the one a `.git` file names.
fn git_dir(worktree: &Path) -> Option<PathBuf> {
    let dot = worktree.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = fs::read_to_string(&dot).ok()?;
    let dir = text.trim().strip_prefix("gitdir:")?.trim();
    let dir = PathBuf::from(dir);
    Some(if dir.is_absolute() {
        dir
    } else {
        worktree.join(dir)
    })
}

fn choice_file(worktree: &Path) -> Option<PathBuf> {
    git_dir(worktree).map(|d| d.join("repotailor").join("profile"))
}

fn read_choice(worktree: &Path) -> Option<String> {
    let text = fs::read_to_string(choice_file(worktree)?).ok()?;
    let id = text.trim();
    (!id.is_empty()).then(|| id.to_owned())
}

impl ProfileLookup for Profiles {
    fn resolve(&self, worktree: &Path) -> Result<ResolvedProfile, AppError> {
        let list = {
            let state = self.lock();
            state.list.clone()
        };
        Ok(choose(&list, &self.context(worktree)))
    }
}

impl ProfilesService for Profiles {
    fn list(&self) -> Result<ProfileList, AppError> {
        let state = self.lock();
        match &state.damaged {
            Some(e) => Err(e.clone()),
            None => Ok(state.list.clone()),
        }
    }

    fn save(&self, profile: &Profile) -> Result<ProfileList, AppError> {
        let mut profile = profile.clone();
        profile.id = profile.id.trim().to_owned();
        profile.name = profile.name.trim().to_owned();
        profile.identity.name = profile.identity.name.trim().to_owned();
        profile.identity.email = profile.identity.email.trim().to_owned();
        validate(&profile)?;
        self.change(|list| {
            match list.profiles.iter_mut().find(|p| p.id == profile.id) {
                Some(slot) => *slot = profile,
                None => list.profiles.push(profile),
            }
            Ok(())
        })
    }

    fn delete(&self, id: &str) -> Result<ProfileList, AppError> {
        self.change(|list| {
            let before = list.profiles.len();
            list.profiles.retain(|p| p.id != id);
            if list.profiles.len() == before {
                return Err(AppError::not_found(format!("no profile {id}")));
            }
            if list.default_id.as_deref() == Some(id) {
                list.default_id = None;
            }
            Ok(())
        })
    }

    fn set_default(&self, id: Option<&str>) -> Result<ProfileList, AppError> {
        self.change(|list| {
            if let Some(id) = id
                && !list.profiles.iter().any(|p| p.id == id)
            {
                return Err(AppError::not_found(format!("no profile {id}")));
            }
            list.default_id = id.map(str::to_owned);
            Ok(())
        })
    }

    fn assign(&self, worktree: &Path, id: Option<&str>) -> Result<ResolvedProfile, AppError> {
        if let Some(e) = self.problem() {
            return Err(e);
        }
        if let Some(id) = id
            && !self.lock().list.profiles.iter().any(|p| p.id == id)
        {
            return Err(AppError::not_found(format!("no profile {id}")));
        }
        let file = choice_file(worktree).ok_or_else(|| {
            AppError::not_found(format!("{} is not a repository", worktree.display()))
        })?;
        match id {
            Some(id) => {
                let dir = file.parent().unwrap_or(worktree);
                fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
                let tmp = file.with_extension("tmp");
                fs::write(&tmp, format!("{id}\n")).map_err(|e| io_err(&tmp, e))?;
                fs::rename(&tmp, &file).map_err(|e| io_err(&file, e))?;
            }
            None => match fs::remove_file(&file) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(io_err(&file, e)),
            },
        }
        self.resolve(worktree)
    }
}
