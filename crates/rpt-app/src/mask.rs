// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Masking of text that leaves the core (product principle 4): the values `tk-scan` finds (keys,
//! tokens, passwords) and secrets the caller knows (stored ones) become `***`. The MCP server and
//! the CLI mask every output with it; the operation log masks the summary of a failed operation
//! with it (`mask_failure`), because an error text can carry a path or a URL with a secret.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use serde_json::Value;
use tk_scan::Scanner;

pub const MASK: &str = "***";
/// Shorter secrets would mask ordinary words.
const MIN_SECRET: usize = 6;

/// The environment variables whose values are treated as known secrets.
pub const SECRET_ENV: &[&str] = &[
    "GITHUB_TOKEN",
    "GH_TOKEN",
    "GITLAB_TOKEN",
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "GOOGLE_API_KEY",
    "MISTRAL_API_KEY",
];

/// Where the secrets stored on this device come from (the keychain): asked with the worktree of
/// the operation, never cached.
pub trait SecretSource: Send + Sync {
    fn secrets(&self, worktree: &Path) -> Vec<String>;
}

static SOURCE: OnceLock<Arc<dyn SecretSource>> = OnceLock::new();

/// Installs the source of stored secrets once per process (the app: the keychain slots of the AI
/// keys and of the remotes of the repository). A second call is `false` and changes nothing.
pub fn install_secret_source(source: Arc<dyn SecretSource>) -> bool {
    SOURCE.set(source).is_ok()
}

/// The summary of a failed operation without any secret: the scanner's findings, the secrets of
/// the environment and the installed source (`failed: <error>` stays readable around the `***`).
pub fn mask_failure(worktree: &Path, summary: &str) -> String {
    masker(worktree).text(summary)
}

/// A [`Masker`] with the secrets of the environment and the installed source for `worktree`.
pub fn masker(worktree: &Path) -> Masker {
    let mut secrets: Vec<String> = SECRET_ENV
        .iter()
        .filter_map(|n| std::env::var(n).ok())
        .collect();
    if let Some(source) = SOURCE.get() {
        secrets.extend(source.secrets(worktree));
    }
    Masker::new(secrets)
}

/// Masks strings of JSON values.
#[derive(Debug, Default, Clone)]
pub struct Masker {
    secrets: Vec<String>,
}

impl Masker {
    /// `secrets`: values known to be secret (for instance read from the keychain by the caller);
    /// ones shorter than six characters are ignored.
    pub fn new(secrets: impl IntoIterator<Item = String>) -> Self {
        let mut secrets: Vec<String> = secrets
            .into_iter()
            .filter(|s| s.chars().count() >= MIN_SECRET)
            .collect();
        // Longest first, so a secret that contains another is replaced whole.
        secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
        Self { secrets }
    }

    pub fn text(&self, text: &str) -> String {
        let scanner = Scanner::new("repotailor-scan:allow", "repotailor-scan:allow-next-line");
        let mut out = text.to_owned();
        // Scanner values first (they are what the snippet would mask), then stored secrets.
        let mut values: Vec<String> = scanner
            .scan_values("mcp", text)
            .into_iter()
            .flat_map(|(_, v)| v)
            .filter(|v| !v.is_empty())
            .collect();
        values.sort_by_key(|s| std::cmp::Reverse(s.len()));
        for v in values.iter().chain(self.secrets.iter()) {
            if out.contains(v.as_str()) {
                out = out.replace(v.as_str(), MASK);
            }
        }
        out
    }

    pub fn json(&self, v: &Value) -> Value {
        match v {
            Value::String(s) => Value::String(self.text(s)),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.json(x)).collect()),
            Value::Object(o) => {
                Value::Object(o.iter().map(|(k, x)| (k.clone(), self.json(x))).collect())
            }
            other => other.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_secrets_and_findings_are_masked() {
        let m = Masker::new(["hunter2-secret".to_owned(), "ab".to_owned()]);
        assert_eq!(m.text("x hunter2-secret y ab"), "x *** y ab");
        let masked = m.text("password: Zk3pQ9vLm2Xw8RtYb7Hd"); // gitleaks:allow (fake value the masker must catch)
        assert!(!masked.contains("Zk3pQ9vLm2"), "{masked}");
        let v = m.json(&serde_json::json!({"a": ["token hunter2-secret"]}));
        assert_eq!(v["a"][0], "token ***");
    }
}
