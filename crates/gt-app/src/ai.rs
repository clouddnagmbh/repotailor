// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! The AI basics of Free (wave 4, strand E; interface): two tasks with the user's own key or a
//! local model, on the kit's AI layer (`tk-ai`): suggest a commit message, explain a commit, a
//! diff or the working copy.
//!
//! The rules (docs/wellen/welle-4.md, decision 4; product principle 4):
//! - Off until the user sets up a provider; every provider of `tk-ai`, none preferred. Settings
//!   without keys in `<config>/ai.json` ([`SETTINGS_FILE`], `tk_ai::AiSettings`); keys only in
//!   the keychain (`tk_ai::key_slot(SECRET_SPACE, …)`, `tk_ai::profile_key_slot`).
//! - Every call is masked (findings of `tk-scan` in the diff and every secret in scope) and
//!   shown first as `tk_ai::AiPreview` when the settings ask for it (first use of a profile).
//! - Prompts are versioned files (`crates/gt-app/prompts/<id>.md`, [`PROMPTS`], format of
//!   `tk_ai::prompts`); tests replay recorded answers, there is no real AI call in tests.
//! - Nothing is applied without the user: the message goes into the commit form, the
//!   explanation is text. No AI command changes the repository.
//! - Off per device and repository (`[ai] off = true` in `.git/gittailor/config`,
//!   [`DEVICE_OFF_KEY`]) and by the team file (`crate::team::ai_allowed`).

use std::path::Path;

use serde::{Deserialize, Serialize};
/// The kit's AI types this module's API uses (the desktop shell and the CLI take them from here).
pub use tk_ai::{AiEvent, AiPreview, AiProviderKind, AiSettings, AiUsage};

use crate::AppError;

/// `<config>/ai.json`.
pub const SETTINGS_FILE: &str = "ai.json";
/// The product's scope of AI keys in the keychain.
pub const SECRET_SPACE: &str = "gittailor/ai";
/// Key in `.git/gittailor/config` that turns AI off for this repository on this device.
pub const DEVICE_OFF_KEY: &str = "ai.off";
/// The Tauri event that carries a running task's [`AiTaskEvent`]s.
pub const EVENT: &str = "ai://event";
/// The prompt ids (files `crates/gt-app/prompts/<id>.md`).
pub const PROMPT_COMMIT_MESSAGE: &str = "commit-message";
pub const PROMPT_EXPLAIN: &str = "explain";
pub const PROMPTS: &[&str] = &[PROMPT_COMMIT_MESSAGE, PROMPT_EXPLAIN];
/// Context beyond this many bytes of diff is cut (the preview says so).
pub const MAX_CONTEXT_BYTES: usize = 64 * 1024;

/// What an explanation is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "kebab-case")]
pub enum ExplainTarget {
    Commit {
        rev: String,
    },
    /// From `from` to `to` (`None`: the working tree), optionally one file.
    Diff {
        from: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    /// The uncommitted changes of `paths` (empty: all).
    WorkingCopy {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paths: Vec<String>,
    },
}

/// The two tasks of Free.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "task", rename_all = "kebab-case")]
pub enum AiTask {
    /// A message for the changes the commit form would commit: `paths` (repository-relative,
    /// leading `/`; empty: all), or with `staged` what the index holds.
    CommitMessage {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paths: Vec<String>,
        #[serde(default)]
        staged: bool,
    },
    Explain {
        target: ExplainTarget,
    },
}

/// Whether AI may be used in the active repository (the kit's `AiPolicy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AiPolicy {
    /// `.gittailor.yml` says `ai.enabled: false`.
    pub file_off: bool,
    /// Turned off on this device for this repository.
    pub device_off: bool,
}

/// Which prompt file answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptRef {
    pub id: String,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitMessageSuggestion {
    pub subject: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

/// The finished answer of a task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiTaskResult {
    pub prompt: PromptRef,
    /// The answer as text (Markdown for an explanation).
    pub text: String,
    /// For `commit-message`: the answer split into subject and body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_message: Option<CommitMessageSuggestion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<AiUsage>,
}

/// One event of a running task (Tauri event [`EVENT`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiTaskEvent {
    /// The id the caller gave `run`.
    pub id: String,
    pub event: AiEvent,
}

/// What the app, the CLI and the MCP server call (strand E). The settings part is what the
/// kit's settings dialog needs (`AiSettingsApi` of `@tailor-kit/ai-ui`).
pub trait AiService: Send + Sync {
    fn settings(&self) -> Result<Option<AiSettings>, AppError>;
    fn set_settings(&self, settings: Option<&AiSettings>) -> Result<(), AppError>;
    fn has_key(&self, provider: AiProviderKind) -> Result<bool, AppError>;
    fn delete_key(&self, provider: AiProviderKind) -> Result<(), AppError>;
    fn has_profile_key(&self, profile: &str) -> Result<bool, AppError>;
    fn set_profile_key(&self, profile: &str, key: &str) -> Result<(), AppError>;
    fn delete_profile_key(&self, profile: &str) -> Result<(), AppError>;
    fn policy(&self, worktree: &Path) -> Result<AiPolicy, AppError>;
    fn set_device_opt_out(&self, worktree: &Path, off: bool) -> Result<(), AppError>;
    /// Exactly what `run` would send, masked; nothing leaves.
    fn preview(&self, worktree: &Path, task: &AiTask) -> Result<AiPreview, AppError>;
    /// Remembers that the first-use preview of `profile` was confirmed.
    fn confirm_preview(&self, profile: &str) -> Result<(), AppError>;
    /// Runs `task`; `on` gets every event as it arrives. Refused while a required preview is
    /// not confirmed, or when the policy says off.
    fn run(
        &self,
        worktree: &Path,
        id: &str,
        task: &AiTask,
        on: &dyn Fn(&AiEvent),
    ) -> Result<AiTaskResult, AppError>;
    fn cancel(&self, id: &str) -> Result<(), AppError>;
}

/// Strand E's service (interface stub).
#[derive(Debug, Clone, Copy, Default)]
pub struct Ai;

fn coming() -> AppError {
    AppError::coming(4, "E", "AI")
}

impl AiService for Ai {
    fn settings(&self) -> Result<Option<AiSettings>, AppError> {
        Err(coming())
    }

    fn set_settings(&self, settings: Option<&AiSettings>) -> Result<(), AppError> {
        let _ = settings;
        Err(coming())
    }

    fn has_key(&self, provider: AiProviderKind) -> Result<bool, AppError> {
        let _ = provider;
        Err(coming())
    }

    fn delete_key(&self, provider: AiProviderKind) -> Result<(), AppError> {
        let _ = provider;
        Err(coming())
    }

    fn has_profile_key(&self, profile: &str) -> Result<bool, AppError> {
        let _ = profile;
        Err(coming())
    }

    fn set_profile_key(&self, profile: &str, key: &str) -> Result<(), AppError> {
        let _ = (profile, key);
        Err(coming())
    }

    fn delete_profile_key(&self, profile: &str) -> Result<(), AppError> {
        let _ = profile;
        Err(coming())
    }

    fn policy(&self, worktree: &Path) -> Result<AiPolicy, AppError> {
        let _ = worktree;
        Err(coming())
    }

    fn set_device_opt_out(&self, worktree: &Path, off: bool) -> Result<(), AppError> {
        let _ = (worktree, off);
        Err(coming())
    }

    fn preview(&self, worktree: &Path, task: &AiTask) -> Result<AiPreview, AppError> {
        let _ = (worktree, task);
        Err(coming())
    }

    fn confirm_preview(&self, profile: &str) -> Result<(), AppError> {
        let _ = profile;
        Err(coming())
    }

    fn run(
        &self,
        worktree: &Path,
        id: &str,
        task: &AiTask,
        on: &dyn Fn(&AiEvent),
    ) -> Result<AiTaskResult, AppError> {
        let _ = (worktree, id, task, on);
        Err(coming())
    }

    fn cancel(&self, id: &str) -> Result<(), AppError> {
        let _ = id;
        Err(coming())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys_live_in_the_products_keychain_scope() {
        let slot = tk_ai::key_slot(super::SECRET_SPACE, tk_ai::AiProviderKind::Anthropic);
        assert_eq!(
            (slot.space.as_str(), slot.group.as_str(), slot.name.as_str()),
            ("gittailor/ai", "keys", "anthropic")
        );
        assert_eq!(super::PROMPTS, &["commit-message", "explain"]);
    }
}
