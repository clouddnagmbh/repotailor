// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 6 follow-ups (docs/wellen/welle-6.md, W6-8 to W6-10): an override that knows the
//! repository (C2), embeddings on the generic path (C3) and a limit for the context (C5). The
//! override and the policy source are process-global, so they answer by the worktree they are
//! asked about and every test uses its own repository.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, Once};

use rpt_app::ai::{
    Ai, AiDestination, AiPolicy, AiService, AiTask, ExplainTarget, PolicySource, PromptTask,
    ProviderOverride, SECRET_SPACE, install_policy_source, install_provider_override, merge_policy,
};
use tk_ai::{
    AiCall, AiConfig, AiError, AiPreviewMode, AiProfile, AiProvider, AiProviderKind, AiSettings,
    ContextBlock,
};
use tk_net::LocalBoxFuture;
use tk_net::transport::{
    HttpRequest, HttpVersion, Response, ResponseHead, Timing, Transport, TransportError,
};
use tk_secrets::{SecretError, SecretSlot, SecretStore};

#[derive(Default)]
struct MemStore(Mutex<BTreeMap<String, String>>);

fn id(slot: &SecretSlot) -> String {
    format!("{}|{}|{}", slot.space, slot.group, slot.name)
}

impl SecretStore for MemStore {
    fn get(&self, slot: &SecretSlot) -> Result<Option<String>, SecretError> {
        Ok(self.0.lock().unwrap().get(&id(slot)).cloned())
    }
    fn set(&self, slot: &SecretSlot, value: &str) -> Result<(), SecretError> {
        self.0.lock().unwrap().insert(id(slot), value.to_owned());
        Ok(())
    }
    fn delete(&self, slot: &SecretSlot) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(&id(slot));
        Ok(())
    }
}

/// Answers every request like an OpenAI-compatible embeddings endpoint and keeps the bodies.
#[derive(Clone, Default)]
struct Embedder(Arc<Mutex<Vec<String>>>);

struct One(Option<bytes::Bytes>);

impl futures_core::Stream for One {
    type Item = Result<bytes::Bytes, TransportError>;
    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        std::task::Poll::Ready(self.0.take().map(Ok))
    }
}

impl Transport for Embedder {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl std::future::Future<Output = Result<Response, TransportError>> {
        let body = request
            .body
            .as_ref()
            .map(|b| b.bytes.to_vec())
            .unwrap_or_default();
        let text = String::from_utf8_lossy(&body).into_owned();
        self.0
            .lock()
            .unwrap()
            .push(format!("{} {text}", request.url));
        let n = serde_json::from_slice::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v["input"].as_array().map(Vec::len))
            .unwrap_or(0);
        let data: Vec<_> = (0..n)
            .map(|i| serde_json::json!({ "index": i, "embedding": [i as f32, 0.5] }))
            .collect();
        let answer = serde_json::json!({ "data": data }).to_string();
        let url = request.url.clone();
        async move {
            Ok(Response {
                head: ResponseHead {
                    status: 200,
                    version: HttpVersion::Http11,
                    headers: vec![("content-type".into(), "application/json".into())],
                    url,
                    redirects: Vec::new(),
                    timing: Timing {
                        dns: None,
                        connect: None,
                        tls: None,
                        ttfb: std::time::Duration::ZERO,
                    },
                },
                body: Box::pin(One(Some(bytes::Bytes::from(answer)))),
            })
        }
    }
}

// ---- the override: by worktree ---------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum Mode {
    /// The override does not serve this repository.
    Off,
    /// It serves it, with no embedder of its own.
    Calls,
    /// It serves it, with an embedder.
    CallsAndEmbeds,
}

static MODES: Mutex<Option<HashMap<PathBuf, Mode>>> = Mutex::new(None);
static ASKED: Mutex<Vec<Option<PathBuf>>> = Mutex::new(Vec::new());
static EMBEDDED: Mutex<Vec<Vec<String>>> = Mutex::new(Vec::new());

fn mode_of(w: Option<&Path>) -> Mode {
    ASKED.lock().unwrap().push(w.map(Path::to_path_buf));
    let modes = MODES.lock().unwrap();
    w.and_then(|w| modes.as_ref()?.get(w).copied())
        .unwrap_or(Mode::Off)
}

fn set_mode(w: &Path, mode: Mode) {
    MODES
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(w.to_path_buf(), mode);
}

struct Fake;

impl AiProvider for Fake {
    fn complete<'a>(&'a self, _: AiCall) -> LocalBoxFuture<'a, Result<String, AiError>> {
        Box::pin(async { Ok("fake answer".to_owned()) })
    }
    fn embed<'a>(
        &'a self,
        texts: Vec<String>,
    ) -> LocalBoxFuture<'a, Result<Vec<Vec<f32>>, AiError>> {
        EMBEDDED.lock().unwrap().push(texts.clone());
        Box::pin(async move { Ok(texts.iter().map(|_| vec![9.0]).collect()) })
    }
}

struct ByWorktree;

impl ProviderOverride for ByWorktree {
    // The worktree-free answers say "not active": only the `_for` ones know the repository.
    fn destination(&self) -> Option<AiDestination> {
        None
    }
    fn provider(&self) -> Option<Box<dyn AiProvider>> {
        None
    }
    fn destination_for(&self, w: Option<&Path>) -> Option<AiDestination> {
        matches!(mode_of(w), Mode::Calls | Mode::CallsAndEmbeds).then(|| AiDestination {
            name: "Add-on Cloud".into(),
            model: "addon-1".into(),
        })
    }
    fn provider_for(&self, w: Option<&Path>) -> Option<Box<dyn AiProvider>> {
        matches!(mode_of(w), Mode::Calls | Mode::CallsAndEmbeds)
            .then(|| Box::new(Fake) as Box<dyn AiProvider>)
    }
    fn embedder_for(&self, w: Option<&Path>) -> Option<Box<dyn AiProvider>> {
        matches!(mode_of(w), Mode::CallsAndEmbeds).then(|| Box::new(Fake) as Box<dyn AiProvider>)
    }
}

/// An override written before the `_for` methods existed: only the two old ones.
struct Old;
impl ProviderOverride for Old {
    fn destination(&self) -> Option<AiDestination> {
        Some(AiDestination {
            name: "old".into(),
            model: "m".into(),
        })
    }
    fn provider(&self) -> Option<Box<dyn AiProvider>> {
        Some(Box::new(Fake))
    }
}

// ---- the policy source: a limit by worktree --------------------------------------------------

static LIMITS: Mutex<Option<HashMap<PathBuf, usize>>> = Mutex::new(None);

struct Limits;
impl PolicySource for Limits {
    fn policy(&self, w: &Path) -> Option<AiPolicy> {
        let limit = LIMITS.lock().unwrap().as_ref()?.get(w).copied()?;
        Some(AiPolicy {
            max_context_bytes: Some(limit),
            ..Default::default()
        })
    }
}

fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        install_provider_override(Arc::new(ByWorktree)).unwrap();
        assert!(install_provider_override(Arc::new(Old)).is_err());
        install_policy_source(Arc::new(Limits)).unwrap();
    });
}

fn git(dir: &Path, args: &[&str]) {
    let st = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
        .args(args)
        .status()
        .unwrap();
    assert!(st.success(), "git {args:?}");
}

fn repo() -> tempfile::TempDir {
    let r = tempfile::tempdir().unwrap();
    git(r.path(), &["init", "-q"]);
    std::fs::write(r.path().join("a.txt"), "one\n").unwrap();
    git(r.path(), &["add", "."]);
    git(r.path(), &["commit", "-q", "-m", "c"]);
    r
}

const SECRET: &str = "sk-ant-api03-ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// An `Ai` with one OpenAI-compatible profile with an embedding model, previews always asked.
fn ai_with_profile(model: Option<&str>) -> (Ai<Embedder>, Embedder, tempfile::TempDir) {
    install();
    let config = tempfile::tempdir().unwrap();
    let store = Arc::new(MemStore::default());
    store
        .set(
            &tk_ai::key_slot(SECRET_SPACE, AiProviderKind::Anthropic),
            SECRET,
        )
        .unwrap();
    let transport = Embedder::default();
    let ai = Ai::new(config.path(), store, transport.clone());
    let settings = AiSettings {
        profiles: vec![AiProfile {
            id: "default".into(),
            label: "Default".into(),
            config: AiConfig {
                provider: AiProviderKind::OpenaiCompatible,
                model: "m".into(),
                base_url: Some("http://localhost:11434/v1".into()),
                embedding_model: model.map(str::to_owned),
            },
        }],
        preview: AiPreviewMode::Always,
        ..Default::default()
    };
    ai.set_settings(Some(&settings)).unwrap();
    (ai, transport, config)
}

const SOURCES: tk_ai::prompts::Sources = &[(
    "demo",
    "---\nid: demo\nversion: 1\nanswer: text\nprofile: fast\n---\nSay hello.\n",
)];

fn task(blocks: Vec<ContextBlock>, max_context_bytes: Option<usize>) -> PromptTask<'static> {
    PromptTask {
        sources: SOURCES,
        prompt: "demo",
        vars: Vec::new(),
        purpose: "Demo".into(),
        message: "Go.".into(),
        blocks,
        secrets: Vec::new(),
        max_tokens: 64,
        check: None,
        max_context_bytes,
    }
}

fn texts(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

// ---- C2 ----------------------------------------------------------------------------------------

#[test]
fn w6_8_the_override_is_asked_with_the_worktree_of_the_call() {
    let (ai, _, _c) = ai_with_profile(Some("emb"));
    let served = repo();
    let other = repo();
    set_mode(served.path(), Mode::Calls);
    set_mode(other.path(), Mode::Off);

    // The repository the override serves: the preview names its destination.
    let shown = ai
        .preview_task(served.path(), &task(Vec::new(), None))
        .unwrap();
    assert_eq!(shown.profile, "Add-on Cloud");
    // The other one is served by the configured profile, in the same process.
    let shown = ai
        .preview_task(other.path(), &task(Vec::new(), None))
        .unwrap();
    assert_eq!(shown.profile, "default");
    // The override saw both worktrees as given.
    let asked = ASKED.lock().unwrap();
    assert!(asked.contains(&Some(served.path().to_path_buf())));
    assert!(asked.contains(&Some(other.path().to_path_buf())));
    drop(asked);

    // The call goes to the provider of the repository the override serves.
    ai.preview_task(served.path(), &task(Vec::new(), None))
        .unwrap();
    let answer = ai
        .run_task(served.path(), "c1", &task(Vec::new(), None), &|_| {})
        .unwrap();
    assert_eq!(answer.text, "fake answer");
}

#[test]
fn w6_8_an_override_with_only_the_old_methods_still_compiles_and_answers_for_everyone() {
    // `Old` above has no `_for` methods: the defaults call the old ones.
    let o = Old;
    assert_eq!(o.destination_for(None).unwrap().name, "old");
    assert_eq!(
        o.destination_for(Some(Path::new("/r"))).unwrap().name,
        "old"
    );
    assert!(o.provider_for(Some(Path::new("/r"))).is_some());
    assert!(o.embedder_for(Some(Path::new("/r"))).is_none());
}

// ---- C3 ----------------------------------------------------------------------------------------

#[test]
fn w6_9_embeddings_take_the_generic_path_with_the_configured_profile() {
    let (ai, transport, _c) = ai_with_profile(Some("emb-model"));
    let r = repo();
    set_mode(r.path(), Mode::Off);
    let input = texts(&["alpha", &format!("beta {SECRET}"), "gamma"]);

    // Nothing leaves before the user saw exactly this call.
    let err = ai.embed_task(r.path(), &input, "Index").unwrap_err();
    assert!(err.to_string().contains("confirm"), "{err}");
    assert!(transport.0.lock().unwrap().is_empty());

    let preview = ai.embed_preview(r.path(), &input, "Index").unwrap();
    assert_eq!(preview.count, 3);
    assert_eq!(preview.profile, "default");
    assert_eq!(preview.model, "emb-model");
    // The endpoint of the profile (host and base); the embeddings path lies under it.
    assert!(
        preview.endpoint.starts_with("http://localhost:11434/v1"),
        "{}",
        preview.endpoint
    );
    assert!(preview.required);
    assert_eq!(preview.sample.len(), 3);
    assert!(preview.masked > 0);
    let shown = serde_json::to_string(&preview).unwrap();
    assert!(!shown.contains(SECRET), "{shown}");
    assert!(preview.bytes > 0 && preview.bytes < 200);

    // Another set of texts is not what was confirmed.
    assert!(
        ai.embed_task(r.path(), &texts(&["other"]), "Index")
            .is_err()
    );
    // The same call goes, masked, once.
    let answer = ai.embed_task(r.path(), &input, "Index").unwrap();
    assert_eq!(answer.model, "emb-model");
    assert_eq!(
        answer.vectors,
        vec![vec![0.0, 0.5], vec![1.0, 0.5], vec![2.0, 0.5]]
    );
    {
        let seen = transport.0.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert!(
            seen[0].starts_with("http://localhost:11434/v1/embeddings "),
            "{}",
            seen[0]
        );
        assert!(seen[0].contains("emb-model"));
        assert!(
            !seen[0].contains(SECRET),
            "masked before it left: {}",
            seen[0]
        );
        assert!(seen[0].contains("***"));
    }
    assert!(
        ai.embed_task(r.path(), &input, "Index").is_err(),
        "the preview is used up"
    );

    // The policy: team file off.
    std::fs::write(
        r.path().join(".repotailor.yml"),
        "version: 1\nai:\n  enabled: false\n",
    )
    .unwrap();
    let err = ai.embed_preview(r.path(), &input, "Index").unwrap_err();
    assert!(err.to_string().contains("turned off"), "{err}");
    std::fs::remove_file(r.path().join(".repotailor.yml")).unwrap();
    // Nothing to embed.
    assert!(ai.embed_preview(r.path(), &[], "Index").is_err());
}

#[test]
fn w6_9_a_profile_without_an_embedding_model_refuses() {
    let (ai, transport, _c) = ai_with_profile(None);
    let r = repo();
    set_mode(r.path(), Mode::Off);
    let err = ai
        .embed_preview(r.path(), &texts(&["a"]), "Index")
        .unwrap_err();
    assert!(err.to_string().contains("no embedding model"), "{err}");
    assert!(transport.0.lock().unwrap().is_empty());
}

#[test]
fn w6_9_an_active_override_without_an_embedder_refuses_and_one_with_it_serves() {
    let (ai, transport, _c) = ai_with_profile(Some("emb-model"));
    let calls_only = repo();
    let both = repo();
    set_mode(calls_only.path(), Mode::Calls);
    set_mode(both.path(), Mode::CallsAndEmbeds);
    let input = texts(&["alpha", &format!("beta {SECRET}")]);

    // The configured profile must not serve what the override took over.
    let err = ai
        .embed_preview(calls_only.path(), &input, "Index")
        .unwrap_err();
    assert!(err.to_string().contains("embeddings"), "{err}");
    assert!(ai.embed_task(calls_only.path(), &input, "Index").is_err());

    // With an embedder: the preview names the destination, is always required and the texts
    // reach the add-on's provider masked.
    let err = ai.embed_task(both.path(), &input, "Index").unwrap_err();
    assert!(err.to_string().contains("confirm"), "{err}");
    let preview = ai.embed_preview(both.path(), &input, "Index").unwrap();
    assert_eq!(preview.profile, "Add-on Cloud");
    assert_eq!(preview.model, "addon-1");
    assert!(preview.required);
    let answer = ai.embed_task(both.path(), &input, "Index").unwrap();
    assert_eq!(answer.vectors, vec![vec![9.0], vec![9.0]]);
    let embedded = EMBEDDED.lock().unwrap();
    let last = embedded.last().unwrap();
    assert_eq!(last.len(), 2);
    assert!(last.iter().all(|t| !t.contains(SECRET)), "{last:?}");
    drop(embedded);
    assert!(
        transport.0.lock().unwrap().is_empty(),
        "nothing went to the configured provider"
    );
}

// ---- C5 ----------------------------------------------------------------------------------------

fn block(lines: usize) -> ContextBlock {
    ContextBlock {
        heading: "Diff".into(),
        json: (0..lines)
            .map(|i| format!("line {i:04}"))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

fn system_of(preview: &tk_ai::AiPreview) -> String {
    preview.call.system.clone()
}

#[test]
fn w6_10_the_smaller_context_limit_wins() {
    let (ai, _, _c) = ai_with_profile(Some("emb"));
    let r = repo();
    set_mode(r.path(), Mode::Off);
    // 400 lines of 10 bytes: about 4 KB.
    let big = || vec![block(400)];

    let full = system_of(&ai.preview_task(r.path(), &task(big(), None)).unwrap());
    assert!(
        full.contains("line 0399"),
        "no limit but the default: all of it"
    );

    // The task's own limit cuts at a line boundary.
    let cut = system_of(&ai.preview_task(r.path(), &task(big(), Some(100))).unwrap());
    assert!(
        cut.contains("line 0000") && !cut.contains("line 0399"),
        "{cut}"
    );
    assert!(cut.contains("the context is limited"));
    assert!(!cut.contains("line 0010"), "100 bytes are 9 lines: {cut}");

    // The policy's limit (a policy source) applies to every task of the repository ...
    LIMITS
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(r.path().to_path_buf(), 50);
    let by_policy = system_of(&ai.preview_task(r.path(), &task(big(), None)).unwrap());
    assert!(
        by_policy.contains("line 0004") && !by_policy.contains("line 0005"),
        "{by_policy}"
    );
    // ... and the smaller of the two wins, whichever it is.
    let task_smaller = system_of(&ai.preview_task(r.path(), &task(big(), Some(20))).unwrap());
    assert!(
        task_smaller.contains("line 0001") && !task_smaller.contains("line 0002"),
        "{task_smaller}"
    );
    let policy_smaller = system_of(&ai.preview_task(r.path(), &task(big(), Some(5000))).unwrap());
    assert_eq!(policy_smaller, by_policy);

    // The Free tasks go through the same path: an explanation of a changed file is cut too.
    let r2 = repo();
    set_mode(r2.path(), Mode::Off);
    std::fs::write(r2.path().join("a.txt"), "one\n".repeat(500)).unwrap();
    let explain = AiTask::Explain {
        target: ExplainTarget::WorkingCopy { paths: Vec::new() },
    };
    let whole = ai.preview(r2.path(), &explain).unwrap().call.system.len();
    LIMITS
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(r2.path().to_path_buf(), 40);
    let limited = ai.preview(r2.path(), &explain).unwrap().call.system.len();
    assert!(limited + 200 < whole, "{limited} < {whole}");
}

#[test]
fn w6_10_policies_merge_with_the_smaller_limit() {
    let with = |n| AiPolicy {
        max_context_bytes: n,
        ..Default::default()
    };
    assert_eq!(merge_policy(with(None), None).max_context_bytes, None);
    assert_eq!(
        merge_policy(with(None), Some(with(Some(7)))).max_context_bytes,
        Some(7)
    );
    assert_eq!(
        merge_policy(with(Some(9)), Some(with(None))).max_context_bytes,
        Some(9)
    );
    assert_eq!(
        merge_policy(with(Some(9)), Some(with(Some(7)))).max_context_bytes,
        Some(7)
    );
    assert_eq!(
        merge_policy(with(Some(5)), Some(with(Some(7)))).max_context_bytes,
        Some(5)
    );
    // The limit is not part of the kit's shape: unset, it is not in the JSON.
    assert_eq!(
        serde_json::to_value(with(None)).unwrap(),
        serde_json::json!({ "file_off": false, "device_off": false })
    );
    let old: AiPolicy = serde_json::from_str(r#"{"file_off":true,"device_off":false}"#).unwrap();
    assert_eq!(old.max_context_bytes, None);
}
