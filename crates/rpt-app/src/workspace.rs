// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The repositories at hand (wave 1, strand C): per-tab summaries (the kit's `GitRepoSummary`),
//! worktrees, recent repositories, the background fetch, cloning and `git init`. The open tabs themselves are
//! [`RepoSet`](crate::RepoSet) (wave 0).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tk_git::ActionOptions;
pub use tk_git::{CredentialSource, NoCredentials};
use tk_git_types::actions::GitAction;
use tk_git_types::repos::{GitOperation, GitRepoSummary, summarize};

use crate::{AppError, RepoSet, RepoTab};

/// A working tree of the repository (`git worktree list --porcelain`). Welle 1 lists; creating and
/// removing worktrees is wave 3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeInfo {
    /// Canonical path; usable as `tabs_open` argument.
    pub path: String,
    /// `None`: detached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub head: String,
    /// The main working tree (not a linked one).
    pub main: bool,
    pub locked: bool,
    /// The folder is gone (`git worktree prune` would remove the entry).
    pub missing: bool,
}

/// Fetching in the background keeps "behind" current. Per device, in
/// `<config dir>/settings.json` next to `repositories.json` (strand C owns the file).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncSettings {
    pub background_fetch: bool,
    /// Seconds between fetches of the same repository (at least 60).
    pub interval_secs: u32,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            background_fetch: true,
            interval_secs: 300,
        }
    }
}

/// A background fetch that failed (offline, access denied): shown as a sign at the tab, never as
/// a dialog. Cleared by the next successful fetch of that repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FetchIssue {
    /// Tab id.
    pub id: String,
    pub message: String,
}

/// Clone request of the dialog (SSH or HTTPS URL); the result is a new tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloneRequest {
    pub url: String,
    /// Folder to clone into; absent: the folder picker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// Name of the new folder; absent: from the URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// The commands behind the tab bar and the sidebar; one method per Tauri command `repos_*`.
pub trait WorkspaceService: Send + Sync {
    /// Branch, ahead/behind and changes of one open tab; cheap, safe to ask for every tab.
    fn summary(&self, id: &str) -> Result<GitRepoSummary, AppError>;
    fn worktrees(&self, id: &str) -> Result<Vec<WorktreeInfo>, AppError>;
    /// Repositories opened before, newest first (the quick switcher); folders that are gone are left out.
    fn recent(&self) -> Result<Vec<RepoTab>, AppError>;
    /// Repositories whose last background fetch failed (a quiet sign at the tab).
    fn fetch_issues(&self) -> Result<Vec<FetchIssue>, AppError>;
    fn sync_settings(&self) -> Result<SyncSettings, AppError>;
    fn set_sync_settings(&self, settings: &SyncSettings) -> Result<SyncSettings, AppError>;
    /// Clones and opens the result as a tab (`None`-like: an unchanged set if the picker is cancelled).
    fn clone_repository(&self, request: &CloneRequest) -> Result<RepoSet, AppError>;
    /// Folder picker, then `git init`, opened as a tab.
    fn init_repository(&self) -> Result<RepoSet, AppError>;
}

// ---------------------------------------------------------------------------------------------
// Git directories and worktrees

/// The Git directory of a working tree: `<root>/.git`, or what a `.git` file points to (linked
/// worktrees, submodules).
fn git_dir_of(workdir: &Path) -> Result<PathBuf, AppError> {
    let dot_git = workdir.join(".git");
    let meta = fs::symlink_metadata(&dot_git).map_err(|_| {
        AppError::not_found(format!("{} is not a Git working tree", workdir.display()))
    })?;
    if meta.is_dir() {
        return Ok(dot_git);
    }
    let text = fs::read_to_string(&dot_git)?;
    let target = text
        .lines()
        .find_map(|l| l.strip_prefix("gitdir:"))
        .map(str::trim)
        .ok_or_else(|| {
            AppError::invalid(format!("{} is not a valid .git file", dot_git.display()))
        })?;
    Ok(workdir.join(target))
}

/// The directory shared by all worktrees (`commondir` of a linked worktree, else the Git directory).
fn common_dir(git_dir: &Path) -> PathBuf {
    match fs::read_to_string(git_dir.join("commondir")) {
        Ok(text) => git_dir.join(text.trim()),
        Err(_) => git_dir.to_path_buf(),
    }
}

fn plain(path: &Path) -> PathBuf {
    crate::worktree::simplify(fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()))
}

/// The operation Git finds half done in `git_dir`.
fn operation_of(git_dir: &Path) -> Option<GitOperation> {
    if git_dir.join("rebase-merge").is_dir() || git_dir.join("rebase-apply").is_dir() {
        Some(GitOperation::Rebase)
    } else if git_dir.join("MERGE_HEAD").is_file() {
        Some(GitOperation::Merge)
    } else if git_dir.join("CHERRY_PICK_HEAD").is_file() {
        Some(GitOperation::CherryPick)
    } else if git_dir.join("REVERT_HEAD").is_file() {
        Some(GitOperation::Revert)
    } else {
        None
    }
}

/// What the tab shows: branch, upstream, ahead/behind and the number of changed files of the
/// working tree at `path`, as `git status` reports them. `id` is the tab id.
pub fn summary(id: &str, path: &Path) -> Result<GitRepoSummary, AppError> {
    let mut status = crate::git::read::status(path)?;
    let git_dir = git_dir_of(path).ok();
    if status.branch.is_none()
        && let Some(dir) = &git_dir
    {
        // A branch without a commit yet (`git init`): the core reports none, `git status` names it.
        status.branch = head_of(dir, &common_dir(dir)).0;
    }
    let operation = git_dir.and_then(|d| operation_of(&d));
    Ok(summarize(id, &status, operation))
}

const NO_COMMIT: &str = "0000000000000000000000000000000000000000";

/// Value of the full ref `name`: a loose file of the common directory, else `packed-refs`.
fn resolve_ref(common: &Path, name: &str) -> Option<String> {
    if let Ok(text) = fs::read_to_string(common.join(name)) {
        let value = text.trim();
        return match value.strip_prefix("ref:") {
            Some(target) => resolve_ref(common, target.trim()),
            None => Some(value.to_owned()),
        };
    }
    let packed = fs::read_to_string(common.join("packed-refs")).ok()?;
    packed.lines().find_map(|l| {
        let (id, r) = l.split_once(' ')?;
        (r == name && !l.starts_with(['#', '^'])).then(|| id.to_owned())
    })
}

/// Branch and commit of one worktree from its `HEAD` file.
fn head_of(admin: &Path, common: &Path) -> (Option<String>, String) {
    let text = fs::read_to_string(admin.join("HEAD")).unwrap_or_default();
    let text = text.trim();
    match text.strip_prefix("ref:").map(str::trim) {
        Some(target) => {
            let branch = target
                .strip_prefix("refs/heads/")
                .unwrap_or(target)
                .to_owned();
            let head = resolve_ref(common, target).unwrap_or_else(|| NO_COMMIT.to_owned());
            (Some(branch), head)
        }
        None if !text.is_empty() => (None, text.to_owned()),
        None => (None, NO_COMMIT.to_owned()),
    }
}

/// The working trees of the repository `path` belongs to, main one first, then the linked ones
/// by folder (as `git worktree list --porcelain` lists them).
pub fn worktrees(path: &Path) -> Result<Vec<WorktreeInfo>, AppError> {
    let git_dir = git_dir_of(path)?;
    let common = plain(&common_dir(&git_dir));
    let main_path = match common.file_name() {
        Some(n) if n == ".git" => common.parent().map(Path::to_path_buf),
        // A submodule (`.git/modules/<name>`): its folder is `core.worktree` (wave 3, strand D).
        _ => core_worktree(&common),
    }
    .ok_or_else(|| AppError::unsupported("a bare repository has no working tree to list"))?;

    let (branch, head) = head_of(&common, &common);
    let mut out = vec![WorktreeInfo {
        path: main_path.display().to_string(),
        branch,
        head,
        main: true,
        locked: false,
        missing: !main_path.exists(),
    }];
    let mut linked = Vec::new();
    if let Ok(entries) = fs::read_dir(common.join("worktrees")) {
        for entry in entries.flatten() {
            let admin = entry.path();
            let Ok(pointer) = fs::read_to_string(admin.join("gitdir")) else {
                continue;
            };
            let dot_git = PathBuf::from(pointer.trim());
            let folder = dot_git.parent().map(Path::to_path_buf).unwrap_or(dot_git);
            let missing = !folder.exists();
            let (branch, head) = head_of(&admin, &common);
            linked.push(WorktreeInfo {
                path: plain(&folder).display().to_string(),
                branch,
                head,
                main: false,
                locked: admin.join("locked").exists(),
                missing,
            });
        }
    }
    linked.sort_by(|a, b| a.path.cmp(&b.path));
    out.extend(linked);
    Ok(out)
}

/// `core.worktree` of the Git folder `common`, resolved against it (how Git finds the folder
/// of a submodule whose repository lives in the parent's `.git/modules`).
fn core_worktree(common: &Path) -> Option<PathBuf> {
    let file =
        gix::config::File::from_path_no_includes(common.join("config"), gix::config::Source::Local)
            .ok()?;
    let value = file.string("core.worktree")?;
    let p = PathBuf::from(value.to_string());
    let p = if p.is_absolute() { p } else { common.join(p) };
    Some(plain(&fs::canonicalize(&p).unwrap_or(p)))
}

// ---------------------------------------------------------------------------------------------
// Settings of this device (`<config dir>/settings.json`)

/// File name of the device settings in the config folder.
pub const SETTINGS_FILE: &str = "settings.json";
const SETTINGS_VERSION: u32 = 1;
/// The shortest interval between two background fetches of one repository.
pub const MIN_FETCH_INTERVAL_SECS: u32 = 60;

#[derive(Serialize, Deserialize)]
struct SettingsFile {
    version: u32,
    #[serde(default)]
    sync: SyncSettings,
    /// The built-in terminal's choices (wave 7); absent until the page saved once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    terminal: Option<TerminalSettings>,
    /// Keys of other parts of the app stay as they are.
    #[serde(flatten)]
    other: BTreeMap<String, serde_json::Value>,
}

fn read_settings(config_dir: &Path) -> Result<SettingsFile, AppError> {
    let file = config_dir.join(SETTINGS_FILE);
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(SettingsFile {
                version: SETTINGS_VERSION,
                sync: SyncSettings::default(),
                terminal: None,
                other: BTreeMap::new(),
            });
        }
        Err(e) => return Err(e.into()),
    };
    let parsed: SettingsFile = serde_json::from_str(&text)
        .map_err(|e| AppError::invalid(format!("{} is damaged: {e}", file.display())))?;
    if parsed.version > SETTINGS_VERSION {
        return Err(AppError::invalid(format!(
            "{} was written by a newer RepoTailor (version {})",
            file.display(),
            parsed.version
        )));
    }
    Ok(parsed)
}

/// Atomic write: a temporary file next to the target, then a rename.
fn write_atomic(file: &Path, text: &str) -> Result<(), AppError> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    fs::rename(&tmp, file)?;
    Ok(())
}

impl SyncSettings {
    /// The stored settings; defaults when there is no file. A damaged or newer file is an error
    /// and is never overwritten.
    pub fn load(config_dir: &Path) -> Result<Self, AppError> {
        Ok(read_settings(config_dir)?.sync)
    }

    /// Stores `self` (interval raised to the minimum) and answers what was stored.
    pub fn save(&self, config_dir: &Path) -> Result<Self, AppError> {
        let mut file = read_settings(config_dir)?;
        file.version = SETTINGS_VERSION;
        file.sync = Self {
            background_fetch: self.background_fetch,
            interval_secs: self.interval_secs.max(MIN_FETCH_INTERVAL_SECS),
        };
        let json =
            serde_json::to_string_pretty(&file).map_err(|e| AppError::invalid(e.to_string()))?;
        write_atomic(&config_dir.join(SETTINGS_FILE), &json)?;
        Ok(file.sync)
    }
}

/// Sizes of the terminal font the page offers.
pub const TERMINAL_MIN_FONT_SIZE: u32 = 9;
pub const TERMINAL_MAX_FONT_SIZE: u32 = 28;

/// The choices of the built-in terminal (settings page `terminal`), the `terminal` key of
/// `settings.json`. Off by default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSettings {
    pub enabled: bool,
    /// The program to run instead of `$SHELL`; empty = the user's shell.
    pub shell: String,
    pub font_size: u32,
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            shell: String::new(),
            font_size: 13,
        }
    }
}

impl TerminalSettings {
    /// What was stored; `None` while nothing was (the app then looks for the choices an older
    /// version kept in the window). A damaged or newer file is an error and is never overwritten.
    pub fn load(config_dir: &Path) -> Result<Option<Self>, AppError> {
        Ok(read_settings(config_dir)?.terminal)
    }

    /// Stores `self` (font size within the offered range, shell trimmed) and answers what was
    /// stored. Other keys of the file stay.
    pub fn save(&self, config_dir: &Path) -> Result<Self, AppError> {
        let mut file = read_settings(config_dir)?;
        file.version = SETTINGS_VERSION;
        let stored = Self {
            enabled: self.enabled,
            shell: self.shell.trim().to_owned(),
            font_size: self
                .font_size
                .clamp(TERMINAL_MIN_FONT_SIZE, TERMINAL_MAX_FONT_SIZE),
        };
        file.terminal = Some(stored.clone());
        let json =
            serde_json::to_string_pretty(&file).map_err(|e| AppError::invalid(e.to_string()))?;
        write_atomic(&config_dir.join(SETTINGS_FILE), &json)?;
        Ok(stored)
    }
}

// ---------------------------------------------------------------------------------------------
// Recent repositories (`<config dir>/recent.json`)

pub const RECENT_FILE: &str = "recent.json";
const RECENT_MAX: usize = 20;

#[derive(Serialize, Deserialize)]
struct RecentFile {
    version: u32,
    repositories: Vec<RepoTab>,
}

fn read_recent(config_dir: &Path) -> Result<Vec<RepoTab>, AppError> {
    let file = config_dir.join(RECENT_FILE);
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let parsed: RecentFile = serde_json::from_str(&text)
        .map_err(|e| AppError::invalid(format!("{} is damaged: {e}", file.display())))?;
    if parsed.version > 1 {
        return Err(AppError::invalid(format!(
            "{} was written by a newer RepoTailor",
            file.display()
        )));
    }
    Ok(parsed.repositories)
}

/// The repositories opened before, newest first. Folders that are gone are left out.
pub fn recent(config_dir: &Path) -> Result<Vec<RepoTab>, AppError> {
    let mut list = read_recent(config_dir)?;
    list.retain(|t| Path::new(&t.id).exists());
    Ok(list)
}

/// Remembers the open tabs as the most recent repositories (the active one first). A damaged
/// file is left alone.
pub fn record_recent(config_dir: &Path, set: &RepoSet) -> Result<(), AppError> {
    let old = read_recent(config_dir)?;
    let mut list: Vec<RepoTab> = Vec::new();
    if let Some(active) = set.active_tab() {
        list.push(active.clone());
    }
    list.extend(
        set.tabs
            .iter()
            .filter(|t| Some(&t.id) != set.active.as_ref())
            .cloned(),
    );
    list.extend(old);
    let mut seen = HashSet::new();
    list.retain(|t| seen.insert(t.id.clone()));
    list.truncate(RECENT_MAX);
    let json = serde_json::to_string_pretty(&RecentFile {
        version: 1,
        repositories: list,
    })
    .map_err(|e| AppError::invalid(e.to_string()))?;
    write_atomic(&config_dir.join(RECENT_FILE), &json)
}

// ---------------------------------------------------------------------------------------------
// Background fetch

/// Which repositories have an action running. Whoever runs an action on a repository (a pull,
/// a checkout, a commit) holds an [`ActivityGuard`] meanwhile; the background fetch rests then.
#[derive(Default)]
pub struct Activity {
    busy: Mutex<HashMap<String, usize>>,
}

impl Activity {
    pub fn begin(self: &std::sync::Arc<Self>, id: &str) -> ActivityGuard {
        *self.lock().entry(id.to_owned()).or_insert(0) += 1;
        ActivityGuard {
            activity: std::sync::Arc::clone(self),
            id: id.to_owned(),
        }
    }

    pub fn is_busy(&self, id: &str) -> bool {
        self.lock().contains_key(id)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, usize>> {
        self.busy.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// Marks a repository busy until dropped.
pub struct ActivityGuard {
    activity: std::sync::Arc<Activity>,
    id: String,
}

impl Drop for ActivityGuard {
    fn drop(&mut self) {
        let mut busy = self.activity.lock();
        if let Some(n) = busy.get_mut(&self.id) {
            *n -= 1;
            if *n == 0 {
                busy.remove(&self.id);
            }
        }
    }
}

/// Fetches the open repositories now and then so that "behind" stays current.
///
/// Undo class: a fetch writes only remote-tracking refs (`refs/remotes/<remote>/…`), never a local
/// branch, the index or a working file, and loses nothing a later fetch cannot bring back. A
/// fetch the user starts is undoable since wave 2 (the `Writer` opens the repository with
/// `Repo::with_push_undo`: journal entry, tracking refs set back); this background fetch opens
/// it without that, so the kit writes no journal entry and no operation is logged, the same as
/// `git fetch`. It is no command of its own (nothing to list in `WRITE_COMMANDS`): it runs inside
/// the app, only for the repositories that are open, only against their remote.
pub struct BackgroundFetch {
    activity: std::sync::Arc<Activity>,
    last: Mutex<HashMap<String, Instant>>,
    issues: Mutex<BTreeMap<String, String>>,
}

impl BackgroundFetch {
    pub fn new(activity: std::sync::Arc<Activity>) -> Self {
        Self {
            activity,
            last: Mutex::default(),
            issues: Mutex::default(),
        }
    }

    /// Repositories whose last fetch failed.
    pub fn issues(&self) -> Vec<FetchIssue> {
        self.issues
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .map(|(id, message)| FetchIssue {
                id: id.clone(),
                message: message.clone(),
            })
            .collect()
    }

    /// One pass over the open repositories (`repos`: tab ids, which are their paths): fetches
    /// each one that is due, unless background fetching is off or an action runs in it. Errors
    /// are recorded, not returned; returns the ids that were fetched successfully.
    pub fn tick(
        &self,
        repos: &[String],
        settings: &SyncSettings,
        creds: &dyn CredentialSource,
        now: Instant,
    ) -> Vec<String> {
        let mut done = Vec::new();
        if !settings.background_fetch {
            return done;
        }
        let interval = Duration::from_secs(u64::from(
            settings.interval_secs.max(MIN_FETCH_INTERVAL_SECS),
        ));
        self.issues
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|id, _| repos.contains(id));
        for id in repos {
            if self.activity.is_busy(id) {
                continue;
            }
            let due = {
                let mut last = self.last.lock().unwrap_or_else(|p| p.into_inner());
                let due = last
                    .get(id)
                    .is_none_or(|t| now.saturating_duration_since(*t) >= interval);
                if due {
                    last.insert(id.clone(), now);
                }
                due
            };
            if !due {
                continue;
            }
            match fetch_remote(Path::new(id), creds) {
                Ok(fetched) => {
                    self.issues
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .remove(id);
                    if fetched {
                        done.push(id.clone());
                    }
                }
                // SSH remotes wait for the SSH transport; that is not the user's problem.
                Err(AppError::Unsupported { .. }) => {}
                Err(e) => {
                    self.issues
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .insert(id.clone(), e.to_string());
                }
            }
        }
        done
    }
}

/// Fetches the remote of the repository at `path` (`origin`, else the first one) into its
/// remote-tracking refs. `false`: the repository has no remote.
pub fn fetch_remote(path: &Path, creds: &dyn CredentialSource) -> Result<bool, AppError> {
    let repo = crate::git::open(path)?;
    let remotes = repo.remotes()?;
    let Some(remote) = remotes
        .iter()
        .find(|r| r.name == "origin")
        .or_else(|| remotes.first())
    else {
        return Ok(false);
    };
    repo.apply(
        &GitAction::Fetch {
            remote: Some(remote.name.clone()),
        },
        &ActionOptions {
            unsaved: false,
            credentials: creds,
            identity: None,
        },
    )?;
    Ok(true)
}

// ---------------------------------------------------------------------------------------------
// Clone and init

/// Clones `request.url` into `parent` (`request.name` or the name from the URL) and returns the new
/// working tree. HTTPS, SSH (`ssh://` and `user@host:path`, through the connector the app installed
/// with `crate::ssh::install_connector`; without one they answer `unsupported`) and repositories
/// on this machine.
pub fn clone_repository(
    request: &CloneRequest,
    parent: &Path,
    creds: &dyn CredentialSource,
) -> Result<PathBuf, AppError> {
    let name = match request
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        Some(n) if n.contains(['/', '\\']) || n == "." || n == ".." => {
            return Err(AppError::invalid(format!(
                "{n:?} is not a folder name: leave out slashes"
            )));
        }
        Some(n) => Some(n.to_owned()),
        None => None,
    };
    if let Some(name) = &name
        && parent.join(name).exists()
    {
        return Err(AppError::invalid(format!(
            "{} already exists",
            parent.join(name).display()
        )));
    }
    let target = match name {
        // Into a folder of its own first: the default name may be taken, the wanted one is free.
        Some(name) => {
            let holder = parent.join(format!(
                ".repotailor-clone-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos())
            ));
            fs::create_dir(&holder)?;
            let result = crate::ssh::clone(&request.url, &holder, creds).and_then(|made| {
                let target = parent.join(&name);
                fs::rename(made, &target)?;
                Ok(target)
            });
            let _ = fs::remove_dir_all(&holder);
            result?
        }
        None => crate::ssh::clone(&request.url, parent, creds)?,
    };
    if let Some(branch) = request
        .branch
        .as_deref()
        .map(str::trim)
        .filter(|b| !b.is_empty())
    {
        let repo = crate::git::open(&target)?;
        // A branch that exists only on the remote is switched to by its remote name.
        let on_origin = format!("origin/{branch}");
        let wanted = if repo.rev_parse(&on_origin).is_ok() && repo.rev_parse(branch).is_err() {
            on_origin
        } else {
            branch.to_owned()
        };
        repo.apply(
            &GitAction::Switch { target: wanted },
            &ActionOptions {
                unsaved: false,
                credentials: creds,
                identity: None,
            },
        )?;
    }
    Ok(plain(&target))
}

/// `git init` in `dir` (an existing folder, empty or not). Returns the working tree.
pub fn init_repository(dir: &Path) -> Result<PathBuf, AppError> {
    tk_git::init(dir, &crate::git::options())?;
    Ok(plain(dir))
}
