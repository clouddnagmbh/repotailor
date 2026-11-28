// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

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
//! - Prompts are versioned files (`crates/rpt-app/prompts/<id>.md`, [`PROMPTS`], format of
//!   `tk_ai::prompts`); tests replay recorded answers, there is no real AI call in tests.
//! - Nothing is applied without the user: the message goes into the commit form, the
//!   explanation is text. No AI command changes the repository.
//! - Off per device and repository (`[ai] off = true` in `.git/repotailor/config`,
//!   [`DEVICE_OFF_KEY`]) and by the team file (`crate::team::ai_allowed`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tk_ai::{AiContextSource, AiError, AiMessage, AiPreviewMode, AiRequest, AiRole, ContextBlock};
/// The kit's AI types this module's API uses (the desktop shell and the CLI take them from here).
pub use tk_ai::{AiEvent, AiPreview, AiProviderKind, AiSettings, AiUsage};
use tk_net::transport::Transport;
use tk_net::transport::native::NativeTransport;
use tk_secrets::{SecretSlot, SecretStore};

use crate::AppError;

pub mod context;
mod settings;

/// `<config>/ai.json`.
pub const SETTINGS_FILE: &str = "ai.json";
/// The product's scope of AI keys in the keychain.
pub const SECRET_SPACE: &str = "repotailor/ai";
/// Key in `.git/repotailor/config` that turns AI off for this repository on this device.
pub const DEVICE_OFF_KEY: &str = "ai.off";
/// The Tauri event that carries a running task's [`AiTaskEvent`]s.
pub const EVENT: &str = "ai://event";
/// The prompt ids (files `crates/rpt-app/prompts/<id>.md`).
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
    /// `.repotailor.yml` says `ai.enabled: false`.
    pub file_off: bool,
    /// Turned off on this device for this repository.
    pub device_off: bool,
    /// At most this many bytes of context go into a call (a [`PolicySource`] can set it; the
    /// smaller of every limit wins, see [`merge_policy`] and [`PromptTask::max_context_bytes`]).
    /// Not part of the kit's shape: left out of the JSON while unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_context_bytes: Option<usize>,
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

// ---- a generic task ---------------------------------------------------------------------------

/// A check of the raw answer; `Err(why)` makes the call fail with that reason.
pub type AnswerCheck<'a> = &'a (dyn Fn(&str) -> Result<(), String> + 'a);

/// Any prompt run through the path of the Free tasks: masking (findings of `tk-scan` in the
/// context and every stored secret), the preview that must be confirmed, the policy (device off,
/// `.repotailor.yml`), a provider override, cancel and events. The caller supplies the prompt
/// (its own `sources`, in the format of `tk_ai::prompts`) and the context, and parses the answer.
#[derive(Clone)]
pub struct PromptTask<'a> {
    pub sources: tk_ai::prompts::Sources,
    /// The id of the prompt in `sources`.
    pub prompt: &'a str,
    /// Values for the `<<name>>` places of the prompt.
    pub vars: Vec<(String, String)>,
    /// What the user sees as the reason of the call.
    pub purpose: String,
    /// The user turn of the call.
    pub message: String,
    /// The context; appended to the system prompt (see [`context`] for diff and commit context).
    pub blocks: Vec<ContextBlock>,
    /// Values found in the context text that must never leave the device
    /// ([`context::Built::secrets`], [`context::scan_text`]); added to the stored secrets.
    pub secrets: Vec<String>,
    pub max_tokens: u32,
    /// Runs on the raw answer; a failure is `AppError::Invalid` ("The answer could not be used").
    pub check: Option<AnswerCheck<'a>>,
    /// At most this many bytes of `blocks` go into the call, cut at a line boundary like
    /// [`MAX_CONTEXT_BYTES`]; the smaller of this, `MAX_CONTEXT_BYTES` and the limit of the
    /// policy ([`AiPolicy::max_context_bytes`]) wins. `None`: only the other two.
    pub max_context_bytes: Option<usize>,
}

/// The raw answer of a [`PromptTask`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptAnswer {
    pub prompt: PromptRef,
    /// The answer as the model wrote it.
    pub text: String,
    pub usage: Option<AiUsage>,
}

// ---- embeddings -------------------------------------------------------------------------------

/// How many texts go into one request of a provider (the lowest limit of the kit's providers).
pub const EMBED_BATCH: usize = 100;
/// How many masked texts the preview shows, and how long each is.
pub const EMBED_SAMPLE: usize = 3;
pub const EMBED_SAMPLE_CHARS: usize = 200;

/// What [`Ai::embed_task`] would send, masked; nothing leaves. The preview the user confirms
/// first, like [`AiPreview`] of a call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbedPreview {
    /// Where the texts go: the profile, or the name of the override's destination.
    pub profile: String,
    /// The embedding model.
    pub model: String,
    /// Scheme, host and path of the endpoint, or the destination's name; never a key.
    pub endpoint: String,
    /// What the user is told the vectors are for.
    pub purpose: String,
    /// How many texts.
    pub count: u32,
    /// Size of all texts after masking.
    pub bytes: u64,
    /// How many secret occurrences masking replaced.
    pub masked: u32,
    /// The first masked texts, cut short.
    pub sample: Vec<String>,
    /// The settings ask for this preview to be confirmed before the call; always true for an
    /// override.
    pub required: bool,
}

/// The vectors of [`Ai::embed_task`], one per text, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbedAnswer {
    pub vectors: Vec<Vec<f32>>,
    /// The embedding model that made them.
    pub model: String,
}

/// What an embedding call is prepared with.
struct EmbedReady {
    preview: EmbedPreview,
    /// The masked texts, exactly what goes out.
    texts: Vec<String>,
    secrets: Vec<String>,
    /// The profile and its settings; `None` while an override serves the call.
    profile: Option<tk_ai::AiProfile>,
    embedder: Option<Box<dyn tk_ai::AiProvider>>,
}

/// `blocks` within `limit` bytes of context: a block that does not fit is cut at a line boundary
/// (and says so), the ones after it are left out.
fn limit_blocks(blocks: &[ContextBlock], limit: usize) -> Vec<ContextBlock> {
    let mut left = limit;
    let mut out = Vec::new();
    for block in blocks {
        if block.json.len() <= left {
            left -= block.json.len();
            out.push(block.clone());
            continue;
        }
        let (kept, _) = context::cut_lines(&block.json, left);
        if !kept.is_empty() {
            let mut b = block.clone();
            b.json = format!("{kept}\n(cut: the context is limited)");
            out.push(b);
        }
        break;
    }
    out
}

// ---- a provider of an add-on ------------------------------------------------------------------

/// Where calls go while a [`ProviderOverride`] is active; shown in the preview the user confirms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiDestination {
    pub name: String,
    pub model: String,
}

/// An add-on's own route for AI calls. While `destination` is `Some`, calls go to `provider`
/// instead of the profile the user configured, and no key is asked for. Masking, the policy and
/// the confirmation of the preview stay as they are.
pub trait ProviderOverride: Send + Sync {
    /// Where calls go now; `None`: not active, the user's configured provider serves them.
    fn destination(&self) -> Option<AiDestination>;
    /// The provider for one call; `None` as `destination`.
    fn provider(&self) -> Option<Box<dyn tk_ai::AiProvider>>;
    /// [`ProviderOverride::destination`] for a call about `worktree` (`None`: not about a
    /// repository). The core asks this one; the default is the answer for every repository.
    fn destination_for(&self, worktree: Option<&Path>) -> Option<AiDestination> {
        let _ = worktree;
        self.destination()
    }
    /// [`ProviderOverride::provider`] for a call about `worktree`.
    fn provider_for(&self, worktree: Option<&Path>) -> Option<Box<dyn tk_ai::AiProvider>> {
        let _ = worktree;
        self.provider()
    }
    /// The provider that turns text into vectors ([`Ai::embed_task`]) while the override is
    /// active for `worktree`. The default is `None`: embeddings are refused then, because the
    /// configured profile must not serve what the override took over.
    fn embedder_for(&self, worktree: Option<&Path>) -> Option<Box<dyn tk_ai::AiProvider>> {
        let _ = worktree;
        None
    }
}

static OVERRIDE: OnceLock<Arc<dyn ProviderOverride>> = OnceLock::new();

/// Installs the process-wide override. Only the first call succeeds.
pub fn install_provider_override(o: Arc<dyn ProviderOverride>) -> Result<(), AppError> {
    OVERRIDE.set(o).map_err(|_| AppError::Invalid {
        message: "an AI provider override is already installed".into(),
    })
}

/// The destination of the active override, if any, for no particular repository.
pub fn provider_destination() -> Option<AiDestination> {
    provider_destination_for(None)
}

/// The destination of the active override for calls about `worktree`, if any.
pub fn provider_destination_for(worktree: Option<&Path>) -> Option<AiDestination> {
    OVERRIDE.get().and_then(|o| o.destination_for(worktree))
}

// ---- a further policy source ------------------------------------------------------------------

/// A further source of the AI policy next to the device setting and `.repotailor.yml` (an
/// add-on's own rules). Its answer is merged with theirs and can only forbid: a `true` in
/// `file_off` or `device_off` turns AI off for the repository, a `false` changes nothing.
pub trait PolicySource: Send + Sync {
    /// The policy this source sets for `worktree`; `None`: it has no say here.
    fn policy(&self, worktree: &Path) -> Option<AiPolicy>;
}

static POLICY_SOURCE: OnceLock<Arc<dyn PolicySource>> = OnceLock::new();

/// Installs the process-wide policy source. Only the first call succeeds.
pub fn install_policy_source(source: Arc<dyn PolicySource>) -> Result<(), AppError> {
    POLICY_SOURCE.set(source).map_err(|_| AppError::Invalid {
        message: "an AI policy source is already installed".into(),
    })
}

/// `base` with every restriction of `extra` added; never fewer restrictions than `base`.
pub fn merge_policy(base: AiPolicy, extra: Option<AiPolicy>) -> AiPolicy {
    let extra = extra.unwrap_or_default();
    AiPolicy {
        file_off: base.file_off || extra.file_off,
        device_off: base.device_off || extra.device_off,
        max_context_bytes: match (base.max_context_bytes, extra.max_context_bytes) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        },
    }
}

// ---- the prompts -------------------------------------------------------------------------------

/// The prompt files, embedded (`crates/rpt-app/prompts/<id>.md`).
pub const SOURCES: tk_ai::prompts::Sources = &[
    (
        PROMPT_COMMIT_MESSAGE,
        include_str!("../prompts/commit-message.md"),
    ),
    (PROMPT_EXPLAIN, include_str!("../prompts/explain.md")),
];

/// The prompt `id` of this build.
pub fn prompt(id: &str) -> Option<tk_ai::prompts::Prompt> {
    tk_ai::prompts::get(SOURCES, id)
}

/// SHA-256 of a prompt file (hex): what the recordings of its version pin.
pub fn prompt_checksum(id: &str) -> Option<String> {
    let (_, text) = SOURCES.iter().find(|(i, _)| *i == id)?;
    Some(hex(&Sha256::digest(text.as_bytes())))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn id_of(task: &AiTask) -> &'static str {
    match task {
        AiTask::CommitMessage { .. } => PROMPT_COMMIT_MESSAGE,
        AiTask::Explain { .. } => PROMPT_EXPLAIN,
    }
}

fn purpose(task: &AiTask) -> &'static str {
    match task {
        AiTask::CommitMessage { .. } => "Suggest a commit message",
        AiTask::Explain { .. } => "Explain changes",
    }
}

fn max_tokens(task: &AiTask) -> u32 {
    match task {
        AiTask::CommitMessage { .. } => 2048,
        AiTask::Explain { .. } => 4096,
    }
}

// ---- answers -----------------------------------------------------------------------------------

/// Splits a model's answer into subject and body: code fences and quotes around the message are
/// dropped, the subject is the first line, the body the rest without leading blank lines.
pub fn split_message(text: &str) -> CommitMessageSuggestion {
    let mut t = text.trim();
    if let Some(rest) = t.strip_prefix("```") {
        let rest = rest.split_once('\n').map_or("", |(_, r)| r);
        t = rest.trim_end().strip_suffix("```").unwrap_or(rest).trim();
    }
    let t = t.trim();
    let (first, rest) = t.split_once('\n').unwrap_or((t, ""));
    let unquote = |s: &str| {
        let s = s.trim();
        for q in ['"', '\'', '`'] {
            if s.len() > 1 && s.starts_with(q) && s.ends_with(q) {
                return s[1..s.len() - 1].trim().to_owned();
            }
        }
        s.to_owned()
    };
    let body = rest.trim();
    CommitMessageSuggestion {
        subject: unquote(first),
        body: (!body.is_empty()).then(|| body.to_owned()),
    }
}

/// `e` with every secret masked out of its message.
fn mask_app(e: AppError, secrets: &[String]) -> AppError {
    match e {
        AppError::Io { message } => AppError::Io {
            message: tk_ai::redact(&message, secrets),
        },
        AppError::Invalid { message } => AppError::Invalid {
            message: tk_ai::redact(&message, secrets),
        },
        other => other,
    }
}

fn app_error(e: AiError) -> AppError {
    match e {
        AiError::NotConfigured => {
            AppError::invalid("AI is not set up. Choose a provider under Settings, AI.")
        }
        AiError::NoKey => {
            AppError::invalid("There is no API key for this profile. Add it under Settings, AI.")
        }
        AiError::Transport(m) => AppError::Io { message: m },
        AiError::Provider(m) => AppError::invalid(format!("The provider refused: {m}")),
        AiError::Answer(m) => AppError::invalid(format!("The answer could not be used: {m}")),
        AiError::Unsupported(m) => AppError::unsupported(m),
        AiError::Cancelled => AppError::invalid("cancelled"),
        AiError::OptedOut => AppError::invalid("AI is turned off for this repository."),
    }
}

fn secret_error(e: tk_secrets::SecretError) -> AppError {
    AppError::Io {
        message: e.to_string(),
    }
}

/// The host of a remote URL without user, port and path (`https://u@h:8443/x`, `u@h:path`).
fn host_of(url: &str) -> Option<String> {
    let u = url.trim();
    let rest = match u.split_once("://") {
        Some((_, r)) => r,
        None if u.contains('@') || u.contains(':') => u,
        None => return None,
    };
    let rest = rest.rsplit_once('@').map_or(rest, |(_, h)| h);
    let end = rest.find(['/', ':']).unwrap_or(rest.len());
    let host = &rest[..end];
    (!host.is_empty()).then(|| host.to_owned())
}

// ---- the service -------------------------------------------------------------------------------

/// Strand E's service: settings in `<config>/ai.json`, keys in the secret store, calls through
/// `T` (the native transport in the app; recorded answers in the tests).
pub struct Ai<T = NativeTransport> {
    config_dir: PathBuf,
    store: Arc<dyn SecretStore + Send + Sync>,
    transport: T,
    calls: tk_ai::Calls,
    /// Digests of the calls whose preview was shown, for the settings that ask for one each time.
    shown: Mutex<HashSet<String>>,
}

impl Ai<NativeTransport> {
    /// The service of the app: calls go out over the native transport.
    pub fn native(
        config_dir: &Path,
        store: Arc<dyn SecretStore + Send + Sync>,
    ) -> Result<Self, AppError> {
        let transport = NativeTransport::new().map_err(|e| AppError::Io {
            message: format!("the network layer could not start: {e}"),
        })?;
        Ok(Self::new(config_dir, store, transport))
    }
}

/// The service of the app: calls go out over the native transport.
pub type NativeAi = Ai<NativeTransport>;

/// What a prepared task is: the settings it ran under and the call.
struct Ready {
    settings: tk_ai::AiSettings,
    call: tk_ai::AiCall,
    secrets: Vec<String>,
    /// The configured profile; `None` while an override serves the call.
    profile: Option<tk_ai::AiProfile>,
    destination: Option<AiDestination>,
    /// Context the model sees about the task, for tests and the preview.
    prompt: tk_ai::prompts::Prompt,
}

/// What the task hands the kit (`AiContextSource`): the masked context and every secret in scope.
struct Source {
    allowed: bool,
    blocks: Vec<ContextBlock>,
    secrets: Vec<String>,
}

impl AiContextSource for Source {
    type Scope = ();

    fn allowed(&self) -> bool {
        self.allowed
    }

    fn context(&self, _scope: &()) -> Result<Vec<ContextBlock>, AiError> {
        Ok(self.blocks.clone())
    }

    fn secrets(&self) -> Vec<String> {
        self.secrets.clone()
    }
}

impl<T: Transport> Ai<T> {
    pub fn new(config_dir: &Path, store: Arc<dyn SecretStore + Send + Sync>, transport: T) -> Self {
        Self {
            config_dir: config_dir.to_path_buf(),
            store,
            transport,
            calls: tk_ai::Calls::default(),
            shown: Mutex::new(HashSet::new()),
        }
    }

    fn settings_path(&self) -> PathBuf {
        self.config_dir.join(SETTINGS_FILE)
    }

    fn get(&self, slot: &SecretSlot) -> Result<Option<String>, AppError> {
        Ok(self
            .store
            .get(slot)
            .map_err(secret_error)?
            .map(|k| k.trim().to_owned())
            .filter(|k| !k.is_empty()))
    }

    /// The key of a profile: its own, else the one of its provider.
    fn key_for(&self, profile: &tk_ai::AiProfile) -> Result<Option<String>, AppError> {
        if let Some(k) = self.get(&tk_ai::profile_key_slot(SECRET_SPACE, &profile.id))? {
            return Ok(Some(k));
        }
        self.get(&tk_ai::key_slot(SECRET_SPACE, profile.config.provider))
    }

    /// Every secret value in scope (a task masks its call with them): all AI keys, and the HTTPS credentials and review tokens of
    /// the hosts of the repository's remotes.
    pub fn stored_secrets(
        &self,
        worktree: &Path,
        settings: &tk_ai::AiSettings,
    ) -> Result<Vec<String>, AppError> {
        let mut slots: Vec<SecretSlot> = ALL_PROVIDERS
            .iter()
            .map(|p| tk_ai::key_slot(SECRET_SPACE, *p))
            .collect();
        slots.extend(
            settings
                .profiles
                .iter()
                .map(|p| tk_ai::profile_key_slot(SECRET_SPACE, &p.id)),
        );
        for r in crate::git::read::remotes(worktree)? {
            for url in std::iter::once(&r.url).chain(r.push_url.iter()) {
                let Some(host) = host_of(url) else { continue };
                slots.push(crate::sync::credential_slot(&host, "password"));
                slots.push(crate::sync::credential_slot(&host, "username"));
                slots.push(tk_review::token_slot(&host));
            }
        }
        let mut out = Vec::new();
        for slot in slots {
            if let Some(v) = self.get(&slot)? {
                out.push(v);
            }
        }
        Ok(out)
    }

    fn policy_of(&self, worktree: &Path) -> Result<AiPolicy, AppError> {
        let base = AiPolicy {
            file_off: !crate::team::ai_allowed(worktree),
            device_off: settings::device_off(worktree)?,
            max_context_bytes: None,
        };
        Ok(merge_policy(
            base,
            POLICY_SOURCE.get().and_then(|s| s.policy(worktree)),
        ))
    }

    /// Settings, policy, context and call of `task`; nothing is masked or sent yet.
    fn prepare(&self, worktree: &Path, id: &str, task: &PromptTask) -> Result<Ready, AppError> {
        let policy = self.policy_of(worktree)?;
        if policy.file_off || policy.device_off {
            return Err(app_error(AiError::OptedOut));
        }
        let destination = provider_destination_for(Some(worktree));
        let settings = match (settings::load(&self.settings_path())?, &destination) {
            (Some(s), _) => s,
            (None, Some(_)) => tk_ai::AiSettings::default(),
            (None, None) => return Err(app_error(AiError::NotConfigured)),
        };
        let prompt = tk_ai::prompts::get(task.sources, task.prompt)
            .ok_or_else(|| AppError::invalid(format!("the prompt {} is missing", task.prompt)))?;
        let mut secrets = self.stored_secrets(worktree, &settings)?;
        secrets.extend(task.secrets.iter().cloned());
        secrets.retain(|s| !s.is_empty());
        secrets.sort();
        secrets.dedup();
        let vars: Vec<(&str, &str)> = task
            .vars
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let limit = [
            Some(MAX_CONTEXT_BYTES),
            task.max_context_bytes,
            policy.max_context_bytes,
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(MAX_CONTEXT_BYTES);
        let source = Source {
            allowed: true,
            blocks: limit_blocks(&task.blocks, limit),
            secrets,
        };
        let request = AiRequest {
            id: id.to_owned(),
            purpose: task.purpose.clone(),
            profile: Some(tk_ai::ROLE_FAST.to_owned()),
            system: tk_ai::prompts::render(task.sources, prompt.id, &vars),
            messages: vec![AiMessage::text(AiRole::User, &task.message)],
            scope: (),
            tools: Vec::new(),
            json: None,
            max_tokens: Some(task.max_tokens),
        };
        if destination.is_some() {
            return Ok(Ready {
                settings,
                call: tk_ai::request_call(&request, &source.blocks),
                secrets: source.secrets,
                profile: None,
                destination,
                prompt,
            });
        }
        let prepared =
            tk_ai::prepare_request(&source, Some(&settings), &request).map_err(app_error)?;
        Ok(Ready {
            settings,
            call: prepared.call,
            secrets: prepared.secrets,
            profile: Some(prepared.profile),
            destination: None,
            prompt,
        })
    }

    fn preview_of(ready: &Ready) -> Result<AiPreview, AppError> {
        if let (None, Some(d)) = (&ready.profile, &ready.destination) {
            // The preview names where the call goes; the endpoint line carries the name too.
            let raw = serde_json::to_string(&ready.call).unwrap_or_default();
            let call = tk_ai::mask_call(ready.call.clone(), &ready.secrets).map_err(app_error)?;
            let json = serde_json::to_string(&call).unwrap_or_default();
            let count = |t: &str| t.matches("***").count() as u32;
            return Ok(AiPreview {
                profile: d.name.clone(),
                provider: AiProviderKind::OpenaiCompatible,
                model: d.model.clone(),
                endpoint: d.name.clone(),
                masked: count(&json).saturating_sub(count(&raw)),
                bytes: json.len() as u64,
                required: ready.settings.must_preview(&d.name),
                call,
            });
        }
        let profile = ready
            .profile
            .as_ref()
            .ok_or_else(|| app_error(AiError::NotConfigured))?;
        tk_ai::preview(&ready.settings, profile, ready.call.clone(), &ready.secrets)
            .map_err(app_error)
    }

    /// The preview of any task: the masked call, and where it goes.
    pub fn preview_task(&self, worktree: &Path, task: &PromptTask) -> Result<AiPreview, AppError> {
        let ready = self.prepare(worktree, "", task)?;
        let preview = Self::preview_of(&ready)?;
        self.shown().insert(Self::digest(&preview));
        Ok(preview)
    }

    /// Runs any task through the one path: policy, masking, the preview the user confirmed,
    /// the provider, cancel (`cancel(id)`) and events. Returns the raw answer.
    pub fn run_task(
        &self,
        worktree: &Path,
        id: &str,
        task: &PromptTask,
        on: &dyn Fn(&AiEvent),
    ) -> Result<PromptAnswer, AppError> {
        if id.trim().is_empty() {
            return Err(AppError::invalid("a call needs an id"));
        }
        let ready = self.prepare(worktree, id, task)?;
        let shown = Self::preview_of(&ready)?;
        // Nothing leaves before the user saw exactly this call, as often as the settings ask.
        // An override has no profile to confirm once, so there each call needs its preview.
        let id_of_target = shown.profile.clone();
        if ready.settings.must_preview(&id_of_target) {
            let seen = (ready.profile.is_none() || ready.settings.preview == AiPreviewMode::Always)
                && self.shown().remove(&Self::digest(&shown));
            if !seen {
                return Err(AppError::invalid(
                    "Show what will be sent and confirm it before the call.",
                ));
            }
        }
        let secrets = ready.secrets.clone();
        let (cancel, _guard) = self.calls.start(id);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let delta = |delta| on(&AiEvent::Delta { delta });
        let reply = match &ready.profile {
            Some(profile) => {
                let key = self.key_for(profile)?;
                if profile.config.provider.needs_key() && key.is_none() {
                    return Err(app_error(AiError::NoKey));
                }
                runtime.block_on(tk_ai::execute(
                    &self.transport,
                    profile,
                    key,
                    false,
                    shown.call,
                    &secrets,
                    &cancel,
                    &delta,
                ))
            }
            None => match OVERRIDE.get().and_then(|o| o.provider_for(Some(worktree))) {
                Some(provider) => runtime.block_on(tk_ai::execute_on(
                    provider.as_ref(),
                    shown.call,
                    &secrets,
                    &cancel,
                    &delta,
                )),
                None => Err(AiError::NotConfigured),
            },
        };
        let mask = |s: String| tk_ai::redact(&s, &secrets);
        let reply = match reply {
            Ok(r) if r.stop == tk_ai::AiStop::Refusal => {
                Err(AiError::Provider("the model declined to answer".into()))
            }
            Ok(r) if r.text.trim().is_empty() => {
                Err(AiError::Answer("the answer was empty".into()))
            }
            Ok(r) => match task.check.map(|c| c(&r.text)) {
                Some(Err(why)) => Err(AiError::Answer(why)),
                _ => Ok(r),
            },
            other => other,
        };
        match reply {
            Ok(reply) => {
                on(&AiEvent::Done {
                    reply: reply.clone(),
                });
                Ok(PromptAnswer {
                    prompt: PromptRef {
                        id: ready.prompt.id.to_owned(),
                        version: ready.prompt.version,
                    },
                    text: reply.text,
                    usage: reply.usage,
                })
            }
            Err(error) => {
                on(&AiEvent::Error {
                    error: error.clone(),
                });
                let e = app_error(error);
                Err(match e {
                    AppError::Io { message } => AppError::Io {
                        message: mask(message),
                    },
                    AppError::Invalid { message } => AppError::Invalid {
                        message: mask(message),
                    },
                    other => other,
                })
            }
        }
    }

    /// Policy, masking and destination of an embedding call; nothing is sent.
    fn prepare_embed(
        &self,
        worktree: &Path,
        texts: &[String],
        purpose: &str,
    ) -> Result<EmbedReady, AppError> {
        let policy = self.policy_of(worktree)?;
        if policy.file_off || policy.device_off {
            return Err(app_error(AiError::OptedOut));
        }
        if texts.is_empty() {
            return Err(AppError::invalid("there is nothing to embed"));
        }
        let destination = provider_destination_for(Some(worktree));
        let stored = settings::load(&self.settings_path())?;
        let settings = match (&stored, &destination) {
            (Some(s), _) => s.clone(),
            (None, Some(_)) => tk_ai::AiSettings::default(),
            (None, None) => return Err(app_error(AiError::NotConfigured)),
        };
        // Everything that must not leave: stored secrets and what the scanner finds in the texts.
        let mut secrets = self.stored_secrets(worktree, &settings)?;
        for (i, t) in texts.iter().enumerate() {
            context::scan_text(&format!("embed-{i}"), t, &mut secrets);
        }
        secrets.retain(|s| !s.is_empty());
        secrets.sort();
        secrets.dedup();
        let masked_texts: Vec<String> = texts.iter().map(|t| tk_ai::redact(t, &secrets)).collect();
        let count = |t: &str| t.matches("***").count() as u32;
        let masked = masked_texts
            .iter()
            .zip(texts)
            .map(|(m, raw)| count(m).saturating_sub(count(raw)))
            .sum();
        let sample = masked_texts
            .iter()
            .take(EMBED_SAMPLE)
            .map(|t| t.chars().take(EMBED_SAMPLE_CHARS).collect())
            .collect();
        let bytes = masked_texts.iter().map(|t| t.len() as u64).sum();
        let (profile, embedder, name, model, endpoint, required) = match destination {
            Some(d) => {
                // An active override took the calls over: only its own embedder may serve them.
                let embedder = OVERRIDE
                    .get()
                    .and_then(|o| o.embedder_for(Some(worktree)))
                    .ok_or_else(|| AppError::unsupported("embeddings with this provider"))?;
                (None, Some(embedder), d.name.clone(), d.model, d.name, true)
            }
            None => {
                let profile = tk_ai::resolve(Some(&settings), None)
                    .map_err(app_error)?
                    .clone();
                let model = profile
                    .config
                    .embedding_model
                    .clone()
                    .filter(|m| !m.trim().is_empty())
                    .ok_or_else(|| {
                        AppError::unsupported(format!(
                            "the AI profile {} has no embedding model",
                            profile.id
                        ))
                    })?;
                let endpoint = tk_ai::request_url(&profile.config, true)
                    .map(|u| tk_ai::endpoint_of(&u))
                    .unwrap_or_default();
                let required = settings.must_preview(&profile.id);
                (
                    Some(profile.clone()),
                    None,
                    profile.id.clone(),
                    model,
                    endpoint,
                    required,
                )
            }
        };
        Ok(EmbedReady {
            preview: EmbedPreview {
                profile: name,
                model,
                endpoint,
                purpose: purpose.to_owned(),
                count: texts.len() as u32,
                bytes,
                masked,
                sample,
                required,
            },
            texts: masked_texts,
            secrets,
            profile,
            embedder,
        })
    }

    fn embed_digest(preview: &EmbedPreview, texts: &[String]) -> String {
        let seen = format!(
            "embed\n{}\n{}\n{}\n{}",
            preview.profile,
            preview.model,
            preview.endpoint,
            serde_json::to_string(texts).unwrap_or_default()
        );
        hex(&Sha256::digest(seen.as_bytes()))
    }

    /// What [`Ai::embed_task`] would send for `texts`, masked: how many, how large, where to
    /// and a sample. Showing it is what confirms exactly this call; nothing leaves.
    pub fn embed_preview(
        &self,
        worktree: &Path,
        texts: &[String],
        purpose: &str,
    ) -> Result<EmbedPreview, AppError> {
        let ready = self.prepare_embed(worktree, texts, purpose)?;
        self.shown()
            .insert(Self::embed_digest(&ready.preview, &ready.texts));
        Ok(ready.preview)
    }

    /// Vectors for `texts` on the one path of the AI calls: the policy (device off,
    /// `.repotailor.yml`, a policy source), masking (the scanner's findings and every stored
    /// secret), the preview the user confirmed ([`Ai::embed_preview`], as often as the settings
    /// ask and for every call of an override), the embedding model of the profile and a provider
    /// override ([`ProviderOverride::embedder_for`]; without one, embeddings are refused while
    /// an override is active).
    pub fn embed_task(
        &self,
        worktree: &Path,
        texts: &[String],
        purpose: &str,
    ) -> Result<EmbedAnswer, AppError> {
        let ready = self.prepare_embed(worktree, texts, purpose)?;
        if ready.preview.required
            && !self
                .shown()
                .remove(&Self::embed_digest(&ready.preview, &ready.texts))
        {
            return Err(AppError::invalid(
                "Show what will be sent and confirm it before the call.",
            ));
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let cancel = tk_ai::CancelToken::default();
        let built;
        let provider: &dyn tk_ai::AiProvider = match (&ready.embedder, &ready.profile) {
            (Some(p), _) => p.as_ref(),
            (None, Some(profile)) => {
                let key = self.key_for(profile)?;
                if profile.config.provider.needs_key() && key.is_none() {
                    return Err(app_error(AiError::NoKey));
                }
                built = tk_ai::provider(&self.transport, &profile.config, key, false)
                    .map_err(|e| mask_app(app_error(e), &ready.secrets))?;
                built.as_ref()
            }
            (None, None) => return Err(app_error(AiError::NotConfigured)),
        };
        let mut vectors = Vec::with_capacity(ready.texts.len());
        for batch in ready.texts.chunks(EMBED_BATCH) {
            let got = runtime
                .block_on(tk_ai::execute_embed_on(
                    provider,
                    batch.to_vec(),
                    &ready.secrets,
                    &cancel,
                ))
                .map_err(|e| mask_app(app_error(e), &ready.secrets))?;
            if got.len() != batch.len() {
                return Err(AppError::invalid(
                    "the provider answered with a different number of vectors",
                ));
            }
            vectors.extend(got);
        }
        Ok(EmbedAnswer {
            vectors,
            model: ready.preview.model,
        })
    }

    /// The generic task of one of the two Free tasks.
    fn free_task(worktree: &Path, task: &AiTask) -> Result<PromptTask<'static>, AppError> {
        let built = context::build(worktree, task)?;
        Ok(PromptTask {
            sources: SOURCES,
            prompt: id_of(task),
            vars: vec![("what".to_owned(), built.what)],
            purpose: purpose(task).to_owned(),
            message: match task {
                AiTask::CommitMessage { .. } => "Write the commit message.",
                AiTask::Explain { .. } => "Explain these changes.",
            }
            .to_owned(),
            blocks: built.blocks,
            secrets: built.secrets,
            max_tokens: max_tokens(task),
            check: None,
            max_context_bytes: None,
        })
    }

    fn digest(preview: &AiPreview) -> String {
        // The destination is part of what the user saw: a preview of one target never confirms
        // a call to another.
        let json = serde_json::to_string(&preview.call).unwrap_or_default();
        let seen = format!(
            "{}\n{}\n{}\n{json}",
            preview.profile, preview.model, preview.endpoint
        );
        hex(&Sha256::digest(seen.as_bytes()))
    }

    fn shown(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.shown.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Every provider the kit knows (their keys are secrets in scope whether set up or not).
const ALL_PROVIDERS: &[AiProviderKind] = &[
    AiProviderKind::Anthropic,
    AiProviderKind::OpenaiCompatible,
    AiProviderKind::Openai,
    AiProviderKind::AzureOpenai,
    AiProviderKind::Gemini,
    AiProviderKind::Mistral,
    AiProviderKind::Bedrock,
];

impl<T: Transport + Send + Sync> AiService for Ai<T> {
    fn settings(&self) -> Result<Option<AiSettings>, AppError> {
        settings::load(&self.settings_path())
    }

    fn set_settings(&self, new: Option<&AiSettings>) -> Result<(), AppError> {
        // Reading first: a damaged file stops the save before anything is written.
        let old = settings::load(&self.settings_path())?;
        let Some(new) = new else {
            return settings::save(&self.settings_path(), None);
        };
        new.validate().map_err(app_error)?;
        let mut next = new.clone();
        next.carry_previewed(old.as_ref());
        settings::save(&self.settings_path(), Some(&next))
    }

    fn has_key(&self, provider: AiProviderKind) -> Result<bool, AppError> {
        Ok(self
            .get(&tk_ai::key_slot(SECRET_SPACE, provider))?
            .is_some())
    }

    fn delete_key(&self, provider: AiProviderKind) -> Result<(), AppError> {
        self.store
            .delete(&tk_ai::key_slot(SECRET_SPACE, provider))
            .map_err(secret_error)
    }

    fn has_profile_key(&self, profile: &str) -> Result<bool, AppError> {
        Ok(self
            .get(&tk_ai::profile_key_slot(SECRET_SPACE, profile))?
            .is_some())
    }

    fn set_profile_key(&self, profile: &str, key: &str) -> Result<(), AppError> {
        let ok_id = !profile.is_empty()
            && profile.len() <= 32
            && profile
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !ok_id {
            return Err(AppError::invalid(
                "a profile id is 1 to 32 characters of a-z, 0-9 and -",
            ));
        }
        let key = key.trim();
        if key.is_empty() {
            return Err(AppError::invalid("the key is empty"));
        }
        self.store
            .set(&tk_ai::profile_key_slot(SECRET_SPACE, profile), key)
            .map_err(secret_error)
    }

    fn delete_profile_key(&self, profile: &str) -> Result<(), AppError> {
        self.store
            .delete(&tk_ai::profile_key_slot(SECRET_SPACE, profile))
            .map_err(secret_error)
    }

    fn policy(&self, worktree: &Path) -> Result<AiPolicy, AppError> {
        self.policy_of(worktree)
    }

    fn set_device_opt_out(&self, worktree: &Path, off: bool) -> Result<(), AppError> {
        settings::set_device_off(worktree, off)
    }

    fn preview(&self, worktree: &Path, task: &AiTask) -> Result<AiPreview, AppError> {
        self.preview_task(worktree, &Self::free_task(worktree, task)?)
    }

    fn confirm_preview(&self, profile: &str) -> Result<(), AppError> {
        let path = self.settings_path();
        let mut settings =
            settings::load(&path)?.ok_or_else(|| app_error(AiError::NotConfigured))?;
        if !settings.profiles.iter().any(|p| p.id == profile) {
            return Err(AppError::not_found(format!("no AI profile {profile}")));
        }
        settings.confirm(profile);
        settings::save(&path, Some(&settings))
    }

    fn run(
        &self,
        worktree: &Path,
        id: &str,
        task: &AiTask,
        on: &dyn Fn(&AiEvent),
    ) -> Result<AiTaskResult, AppError> {
        if id.trim().is_empty() {
            return Err(AppError::invalid("a call needs an id"));
        }
        let answer = self.run_task(worktree, id, &Self::free_task(worktree, task)?, on)?;
        let (text, commit_message) = match task {
            AiTask::CommitMessage { .. } => {
                let m = split_message(&answer.text);
                let text = match &m.body {
                    Some(b) => format!("{}\n\n{b}", m.subject),
                    None => m.subject.clone(),
                };
                (text, Some(m))
            }
            AiTask::Explain { .. } => (answer.text.trim().to_owned(), None),
        };
        Ok(AiTaskResult {
            prompt: answer.prompt,
            text,
            commit_message,
            usage: answer.usage,
        })
    }

    fn cancel(&self, id: &str) -> Result<(), AppError> {
        self.calls.cancel(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_live_in_the_products_keychain_scope() {
        let slot = tk_ai::key_slot(SECRET_SPACE, tk_ai::AiProviderKind::Anthropic);
        assert_eq!(
            (slot.space.as_str(), slot.group.as_str(), slot.name.as_str()),
            ("repotailor/ai", "keys", "anthropic")
        );
        assert_eq!(PROMPTS, &["commit-message", "explain"]);
    }

    #[test]
    fn every_prompt_file_is_well_formed() {
        for id in PROMPTS {
            let p = prompt(id).unwrap_or_else(|| panic!("{id} does not parse"));
            assert_eq!(p.id, *id);
            assert!(p.version >= 1);
            assert_eq!(p.profile, "fast");
        }
    }

    #[test]
    fn answers_split_into_subject_and_body() {
        let m = split_message("```\n\"Fix the parser\"\n\nIt dropped the last token.\n```\n");
        assert_eq!(m.subject, "Fix the parser");
        assert_eq!(m.body.as_deref(), Some("It dropped the last token."));
        let m = split_message("Add tests");
        assert_eq!((m.subject.as_str(), m.body), ("Add tests", None));
    }

    #[test]
    fn hosts_of_remote_urls() {
        assert_eq!(
            host_of("https://u:p@github.com:443/a/b.git").as_deref(),
            Some("github.com")
        );
        assert_eq!(
            host_of("git@gitlab.com:a/b.git").as_deref(),
            Some("gitlab.com")
        );
        assert_eq!(
            host_of("ssh://git@host.example:2222/x").as_deref(),
            Some("host.example")
        );
        assert_eq!(host_of("/srv/repo.git"), None);
    }
}
