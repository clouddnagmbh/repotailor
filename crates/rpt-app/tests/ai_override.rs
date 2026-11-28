// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 5 (W5-6): an add-on routes the AI calls through its own provider. The override is
//! process-global, so everything runs in one test, in order: first without an active override
//! (the configured path, unchanged), then with one.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rpt_app::ai::{
    Ai, AiDestination, AiService, AiTask, ExplainTarget, PromptTask, ProviderOverride,
    SECRET_SPACE, install_provider_override,
};
use tk_ai::{AiCall, AiConfig, AiError, AiProfile, AiProvider, AiProviderKind, AiSettings};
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

struct Empty;

impl futures_core::Stream for Empty {
    type Item = Result<bytes::Bytes, TransportError>;
    fn poll_next(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        std::task::Poll::Ready(None)
    }
}

/// Answers every call with status 500 and counts them.
#[derive(Clone, Default)]
struct Refusing(Arc<Mutex<u32>>);

impl Transport for Refusing {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl std::future::Future<Output = Result<Response, TransportError>> {
        *self.0.lock().unwrap() += 1;
        let url = request.url.clone();
        async move {
            Ok(Response {
                head: ResponseHead {
                    status: 500,
                    version: HttpVersion::Http11,
                    headers: vec![("content-type".into(), "text/plain".into())],
                    url,
                    redirects: Vec::new(),
                    timing: Timing {
                        dns: None,
                        connect: None,
                        tls: None,
                        ttfb: std::time::Duration::ZERO,
                    },
                },
                body: Box::pin(Empty),
            })
        }
    }
}

#[derive(Default)]
struct Shared {
    active: AtomicBool,
    calls: Mutex<Vec<String>>,
}

struct Fake(Arc<Shared>);

impl AiProvider for Fake {
    fn complete<'a>(&'a self, call: AiCall) -> LocalBoxFuture<'a, Result<String, AiError>> {
        self.0
            .calls
            .lock()
            .unwrap()
            .push(serde_json::to_string(&call).unwrap());
        Box::pin(async { Ok("fake answer".to_owned()) })
    }
}

struct Handle(Arc<Shared>);

impl ProviderOverride for Handle {
    fn destination(&self) -> Option<AiDestination> {
        self.0.active.load(Ordering::SeqCst).then(|| AiDestination {
            name: "Add-on Cloud".into(),
            model: "addon-1".into(),
        })
    }
    fn provider(&self) -> Option<Box<dyn AiProvider>> {
        self.0
            .active
            .load(Ordering::SeqCst)
            .then(|| Box::new(Fake(self.0.clone())) as Box<dyn AiProvider>)
    }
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

const SECRET: &str = "sk-ant-api03-ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

fn explain() -> AiTask {
    AiTask::Explain {
        target: ExplainTarget::WorkingCopy { paths: Vec::new() },
    }
}

#[test]
fn w5_6_an_addon_can_route_ai_calls_through_its_own_provider() {
    let repo = tempfile::tempdir().unwrap();
    let root = repo.path();
    git(root, &["init", "-q"]);
    std::fs::write(root.join("a.txt"), "one\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "c"]);
    std::fs::write(root.join("a.txt"), format!("one\ntwo {SECRET}\n")).unwrap();

    let config = tempfile::tempdir().unwrap();
    let store = Arc::new(MemStore::default());
    store
        .set(
            &tk_ai::key_slot(SECRET_SPACE, AiProviderKind::Anthropic),
            SECRET,
        )
        .unwrap();
    let transport = Refusing::default();
    let ai = Ai::new(config.path(), store, transport.clone());

    let shared = Arc::new(Shared::default());
    install_provider_override(Arc::new(Handle(shared.clone()))).unwrap();
    assert!(install_provider_override(Arc::new(Handle(shared.clone()))).is_err());

    // 1. Not active: nothing changes. Without settings the app says it is not set up; with
    //    settings the call goes to the configured provider's endpoint.
    let err = ai.preview(root, &explain()).unwrap_err();
    assert!(err.to_string().contains("not set up"), "{err}");
    let mut settings = AiSettings {
        profiles: vec![AiProfile {
            id: "default".into(),
            label: "Default".into(),
            config: AiConfig {
                provider: AiProviderKind::OpenaiCompatible,
                model: "m".into(),
                base_url: Some("http://localhost:11434/v1".into()),
                embedding_model: None,
            },
        }],
        ..Default::default()
    };
    settings.confirm("default");
    ai.set_settings(Some(&settings)).unwrap();
    ai.confirm_preview("default").unwrap();
    let shown = ai.preview(root, &explain()).unwrap();
    assert_eq!(shown.profile, "default");
    let _ = ai.run(root, "c1", &explain(), &|_| {});
    assert_eq!(*transport.0.lock().unwrap(), 1, "the configured path sent");
    assert!(shared.calls.lock().unwrap().is_empty());

    // 2. Active: the preview names the destination, no key is needed, the call reaches the
    //    fake provider masked, and it needs its preview each time.
    shared.active.store(true, Ordering::SeqCst);
    let err = ai.run(root, "c2", &explain(), &|_| {}).unwrap_err();
    assert!(err.to_string().contains("confirm"), "{err}");
    assert!(shared.calls.lock().unwrap().is_empty());
    let shown = ai.preview(root, &explain()).unwrap();
    assert_eq!(shown.profile, "Add-on Cloud");
    assert_eq!(shown.model, "addon-1");
    assert!(shown.masked > 0);
    assert!(!serde_json::to_string(&shown.call).unwrap().contains(SECRET));
    let result = ai.run(root, "c3", &explain(), &|_| {}).unwrap();
    assert_eq!(result.text, "fake answer");
    {
        let calls = shared.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert!(!calls[0].contains(SECRET), "masked before it left");
        assert!(calls[0].contains("two "));
    }
    assert_eq!(
        *transport.0.lock().unwrap(),
        1,
        "nothing went to the configured one"
    );
    assert!(
        ai.run(root, "c4", &explain(), &|_| {}).is_err(),
        "preview is used up"
    );

    // 3. A generic task takes the same path and returns the raw answer; its check applies.
    const SOURCES: tk_ai::prompts::Sources = &[(
        "demo",
        "---\nid: demo\nversion: 1\nanswer: text\nprofile: fast\n---\nSay hello about <<what>>.\n",
    )];
    fn task(check: Option<rpt_app::ai::AnswerCheck<'_>>) -> PromptTask<'_> {
        PromptTask {
            sources: SOURCES,
            prompt: "demo",
            vars: vec![("what".into(), "the demo".into())],
            purpose: "Demo".into(),
            message: "Go.".into(),
            blocks: Vec::new(),
            secrets: vec!["extra-secret-value".into()],
            max_tokens: 64,
            check,
            max_context_bytes: None,
        }
    }
    ai.preview_task(root, &task(None)).unwrap();
    let answer = ai.run_task(root, "c5", &task(None), &|_| {}).unwrap();
    assert_eq!(answer.text, "fake answer");
    assert_eq!(answer.prompt.id, "demo");
    ai.preview_task(root, &task(None)).unwrap();
    let bad = |_: &str| Err("not what was asked".to_owned());
    let err = ai
        .run_task(root, "c6", &task(Some(&bad)), &|_| {})
        .unwrap_err();
    assert!(err.to_string().contains("not what was asked"), "{err}");

    // 4. The policy still blocks: team file off, device off.
    ai.preview(root, &explain()).unwrap();
    let before = shared.calls.lock().unwrap().len();
    std::fs::write(
        root.join(".repotailor.yml"),
        "version: 1\nai:\n  enabled: false\n",
    )
    .unwrap();
    let err = ai.run(root, "c7", &explain(), &|_| {}).unwrap_err();
    assert!(err.to_string().contains("turned off"), "{err}");
    std::fs::remove_file(root.join(".repotailor.yml")).unwrap();
    ai.set_device_opt_out(root, true).unwrap();
    assert!(ai.preview(root, &explain()).is_err());
    assert!(ai.run(root, "c8", &explain(), &|_| {}).is_err());
    assert_eq!(shared.calls.lock().unwrap().len(), before);
}
