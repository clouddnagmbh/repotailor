// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Identities with rules (wave 1, strand E). Interface only.
//!
//! A profile is who commits (name, email), with which SSH key it connects and how it signs.
//! The right one is chosen per repository by rules; nothing is written to the user's Git
//! configuration, global or local (the commit carries the identity itself). The profiles are
//! the app's own data: `<config dir>/profiles.json` (`version` 1, written atomically, the previous
//! file kept as `profiles.json.bak`, a damaged or newer file is an error and never overwritten,
//! no secrets in it). A choice for one repository is `.git/gittailor/profile` (the profile id).

use std::path::Path;

use serde::{Deserialize, Serialize};
use tk_git_types::GitIdentity;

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
}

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
