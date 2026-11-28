// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand E: the AI basics (gate points E-1 to E-5). No test calls a provider: the calls go
//! through a transport that answers only what was recorded under `tests/ai_recordings/` and
//! refuses every other call. Fixture repositories are built with the `git` program (the comparison
//! and set-up tool of the tests; the app never needs it).
//!
//! A recording is `tests/ai_recordings/<prompt>-v<version>/<case>/` with `case.json` (repository
//! state, task, expected result), `request.txt` and `request.json` (the masked call the app must
//! send, byte for byte), and `response.sse` or `response.json` (the provider's recorded answer).
//! `prompt.sha256` in the version's folder pins the prompt file: change the text and raise the
//! version, or `e1` fails. `RPT_UPDATE_AI_RECORDINGS=1 cargo test -p rpt-app --test ai` writes
//! `request.*` of every case from what the app sends now (review the diff before committing it).

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use rpt_app::AppError;
use rpt_app::ai::{
    Ai, AiEvent, AiPolicy, AiService, AiSettings, AiTask, AiTaskResult, PROMPTS, SETTINGS_FILE,
};
use serde_json::Value;
use tk_ai::{AiConfig, AiPreviewMode, AiProfile, AiProviderKind};
use tk_net::transport::{
    HttpRequest, HttpVersion, Response, ResponseHead, Timing, Transport, TransportError,
};
use tk_secrets::{SecretError, SecretSlot, SecretStore};

fn recordings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ai_recordings")
}

fn update_mode() -> bool {
    std::env::var_os("RPT_UPDATE_AI_RECORDINGS").is_some()
}

// ---- the secret store ----------------------------------------------------------------------

#[derive(Default)]
struct MemStore(Mutex<BTreeMap<String, String>>);

impl MemStore {
    fn id(slot: &SecretSlot) -> String {
        format!("{}|{}|{}", slot.space, slot.group, slot.name)
    }

    fn values(&self) -> Vec<String> {
        self.0.lock().unwrap().values().cloned().collect()
    }
}

impl SecretStore for MemStore {
    fn get(&self, slot: &SecretSlot) -> Result<Option<String>, SecretError> {
        Ok(self.0.lock().unwrap().get(&Self::id(slot)).cloned())
    }
    fn set(&self, slot: &SecretSlot, value: &str) -> Result<(), SecretError> {
        self.0
            .lock()
            .unwrap()
            .insert(Self::id(slot), value.to_owned());
        Ok(())
    }
    fn delete(&self, slot: &SecretSlot) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(&Self::id(slot));
        Ok(())
    }
}

// ---- the transport that replays recordings --------------------------------------------------

struct Recorded {
    dir: PathBuf,
    /// `POST <url>` and the header names, one per line.
    head: String,
    body: Vec<u8>,
    status: u16,
    content_type: &'static str,
    response: Vec<u8>,
}

enum Mode {
    /// Answers exactly the recorded call (the head and the body byte for byte).
    Recorded(Recorded),
    /// Answers every call with this status and body.
    Fixed(u16, String),
    /// Never answers (for the cancel test).
    Hang,
}

struct Replay {
    mode: Mode,
    seen: Mutex<Vec<HttpRequest>>,
}

struct Chunks(VecDeque<Bytes>);

impl futures_core::Stream for Chunks {
    type Item = Result<Bytes, TransportError>;
    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        std::task::Poll::Ready(self.0.pop_front().map(Ok))
    }
}

fn head_of(r: &HttpRequest) -> String {
    let mut s = format!("{} {}\n", r.method, r.url);
    for (name, _) in &r.headers {
        s.push_str(&name.to_ascii_lowercase());
        s.push('\n');
    }
    s
}

fn answer(status: u16, content_type: &str, body: &[u8], url: &str) -> Response {
    // 64-byte pieces: the decoders must cope with chunk boundaries anywhere.
    let chunks = body.chunks(64).map(Bytes::copy_from_slice).collect();
    Response {
        head: ResponseHead {
            status,
            version: HttpVersion::Http11,
            headers: vec![("content-type".into(), content_type.into())],
            url: url.to_owned(),
            redirects: Vec::new(),
            timing: Timing {
                dns: None,
                connect: None,
                tls: None,
                ttfb: std::time::Duration::ZERO,
            },
        },
        body: Box::pin(Chunks(chunks)),
    }
}

impl Transport for Replay {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl std::future::Future<Output = Result<Response, TransportError>> {
        let result = match &self.mode {
            Mode::Hang => None,
            Mode::Fixed(status, body) => Some(Ok(answer(
                *status,
                "application/json",
                body.as_bytes(),
                &request.url,
            ))),
            Mode::Recorded(rec) => {
                let body = request
                    .body
                    .as_ref()
                    .map(|b| b.bytes.to_vec())
                    .unwrap_or_default();
                let head = head_of(&request);
                if update_mode() {
                    std::fs::write(rec.dir.join("request.txt"), &head).unwrap();
                    std::fs::write(rec.dir.join("request.json"), &body).unwrap();
                    Some(Ok(answer(
                        rec.status,
                        rec.content_type,
                        &rec.response,
                        &request.url,
                    )))
                } else if head == rec.head && body == rec.body {
                    Some(Ok(answer(
                        rec.status,
                        rec.content_type,
                        &rec.response,
                        &request.url,
                    )))
                } else {
                    Some(Err(TransportError::Other(format!(
                        "unrecorded call refused: {}",
                        head.lines().next().unwrap_or_default()
                    ))))
                }
            }
        };
        self.seen.lock().unwrap().push(request);
        async move {
            match result {
                Some(r) => r,
                None => std::future::pending().await,
            }
        }
    }
}

impl Replay {
    fn new(mode: Mode) -> Self {
        Self {
            mode,
            seen: Mutex::new(Vec::new()),
        }
    }
}

/// The transport and the service in one value, so a test reads what was sent.
struct Rig {
    ai: Ai<Shared>,
    replay: Arc<Replay>,
    store: Arc<MemStore>,
    config: tempfile::TempDir,
}

/// A handle on one [`Replay`] (the service owns its transport, the test keeps a handle).
struct Shared(Arc<Replay>);

impl Transport for Shared {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl std::future::Future<Output = Result<Response, TransportError>> {
        self.0.send(request)
    }
}

fn rig(mode: Mode) -> Rig {
    let config = tempfile::tempdir().unwrap();
    let store = Arc::new(MemStore::default());
    let replay = Arc::new(Replay::new(mode));
    let ai = Ai::new(config.path(), store.clone(), Shared(replay.clone()));
    Rig {
        ai,
        replay,
        store,
        config,
    }
}

// ---- fixture repositories -------------------------------------------------------------------

fn git_cmd(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org");
    c
}

fn git(dir: &Path, args: &[&str], time: Option<u32>) {
    let mut c = git_cmd(dir);
    c.args(args);
    if let Some(t) = time {
        let date = format!("{} +0000", 1_700_000_000 + t);
        c.env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date);
    }
    let out = c.output().expect("git is installed");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn write(root: &Path, rel: &str, text: Option<&str>) {
    let path = root.join(rel);
    match text {
        Some(t) => {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, t).unwrap();
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// `{ commits: [{ message, files }], remote?, work?, stage? }` as a repository on `main`.
fn build_repo(setup: &Value) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tk_git::canonical(tmp.path()).unwrap().join("app");
    std::fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main"], None);
    if let Some(url) = setup["remote"].as_str() {
        git(&root, &["remote", "add", "origin", url], None);
    }
    for (i, c) in setup["commits"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        for (path, text) in c["files"].as_object().unwrap() {
            write(&root, path, text.as_str());
        }
        git(&root, &["add", "-A"], None);
        git(
            &root,
            &[
                "commit",
                "-q",
                "--no-verify",
                "-m",
                c["message"].as_str().unwrap(),
            ],
            Some(i as u32 * 60),
        );
    }
    if let Some(work) = setup["work"].as_object() {
        for (path, text) in work {
            write(&root, path, text.as_str());
        }
    }
    for p in setup["stage"].as_array().into_iter().flatten() {
        git(&root, &["add", p.as_str().unwrap()], None);
    }
    (tmp, root)
}

/// Every byte under `root` (the `.git` folder included), by path.
fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, root, out);
            } else {
                let rel = p.strip_prefix(root).unwrap().to_string_lossy().into_owned();
                out.insert(rel, std::fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

// ---- recorded cases -------------------------------------------------------------------------

struct Case {
    dir: PathBuf,
    spec: Value,
}

fn cases() -> Vec<(String, Vec<Case>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(recordings()).unwrap() {
        let d = entry.unwrap().path();
        if !d.is_dir() {
            continue;
        }
        let mut list = Vec::new();
        for c in std::fs::read_dir(&d).unwrap() {
            let c = c.unwrap().path();
            if c.is_dir() {
                let spec =
                    serde_json::from_slice(&std::fs::read(c.join("case.json")).unwrap()).unwrap();
                list.push(Case { dir: c, spec });
            }
        }
        list.sort_by(|a, b| a.dir.cmp(&b.dir));
        out.push((d.file_name().unwrap().to_string_lossy().into_owned(), list));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn config_of(spec: &Value) -> AiConfig {
    AiConfig {
        provider: serde_json::from_value(spec["provider"]["provider"].clone()).unwrap(),
        model: spec["provider"]["model"].as_str().unwrap().to_owned(),
        base_url: spec["provider"]["base_url"].as_str().map(str::to_owned),
        embedding_model: None,
    }
}

fn profile(id: &str, config: AiConfig) -> AiProfile {
    AiProfile {
        id: id.to_owned(),
        label: format!("Test {id}"),
        config,
    }
}

fn settings_of(config: AiConfig) -> AiSettings {
    AiSettings {
        profiles: vec![profile("default", config)],
        ..Default::default()
    }
}

fn recorded(dir: &Path) -> Recorded {
    let read = |n: &str| std::fs::read(dir.join(n)).ok();
    let (response, content_type) = match read("response.sse") {
        Some(b) => (b, "text/event-stream"),
        None => (
            read("response.json").expect("a recorded response"),
            "application/json",
        ),
    };
    Recorded {
        dir: dir.to_path_buf(),
        head: read("request.txt")
            .map(|b| String::from_utf8(b).unwrap())
            .unwrap_or_default(),
        body: read("request.json").unwrap_or_default(),
        status: 200,
        content_type,
        response,
    }
}

fn task_of(spec: &Value) -> AiTask {
    serde_json::from_value(spec["task"].clone()).expect("a task")
}

/// Sets a case up (settings confirmed once, keys and credentials in the store) and runs its task.
struct Outcome {
    rig: Rig,
    result: Result<AiTaskResult, AppError>,
    events: Vec<AiEvent>,
    _tmp: tempfile::TempDir,
}

fn set_up(case: &Case, mode: Mode) -> (Rig, tempfile::TempDir, PathBuf) {
    let rig = rig(mode);
    let (tmp, root) = build_repo(&case.spec["setup"]);
    rig.ai
        .set_settings(Some(&settings_of(config_of(&case.spec))))
        .unwrap();
    if let Some(key) = case.spec["provider"]["key"].as_str() {
        rig.ai.set_profile_key("default", key).unwrap();
    }
    if let Some(p) = case.spec["store"]["git-password"].as_object() {
        let slot = rpt_app::sync::credential_slot(p["host"].as_str().unwrap(), "password");
        rig.store.set(&slot, p["value"].as_str().unwrap()).unwrap();
    }
    rig.ai.confirm_preview("default").unwrap();
    (rig, tmp, root)
}

fn run_case(case: &Case) -> Outcome {
    let (rig, tmp, root) = set_up(case, Mode::Recorded(recorded(&case.dir)));
    let events = Mutex::new(Vec::new());
    let result = rig.ai.run(&root, "call-1", &task_of(&case.spec), &|e| {
        events.lock().unwrap().push(e.clone())
    });
    Outcome {
        rig,
        result,
        events: events.into_inner().unwrap(),
        _tmp: tmp,
    }
}

fn body_text(r: &HttpRequest) -> String {
    String::from_utf8_lossy(&r.body.as_ref().unwrap().bytes).into_owned()
}

// ---- E-1: the prompt files ------------------------------------------------------------------

#[test]
fn e1_prompt_text_changes_need_a_new_version() {
    for id in PROMPTS {
        let p = rpt_app::ai::prompt(id).unwrap_or_else(|| panic!("the prompt {id} is malformed"));
        assert_eq!(p.id, *id);
        let dir = recordings().join(format!("{id}-v{}", p.version));
        assert!(
            dir.is_dir(),
            "prompt {id} is at version {}: it has no recordings (tests/ai_recordings/{id}-v{}). \
             A changed prompt text needs a new version and new recordings.",
            p.version,
            p.version
        );
        let pinned = std::fs::read_to_string(dir.join("prompt.sha256")).unwrap();
        assert_eq!(
            pinned.trim(),
            rpt_app::ai::prompt_checksum(id).unwrap(),
            "the text of prompt {id} changed without a new version: raise `version` in \
             prompts/{id}.md and record the cases again"
        );
        let n = std::fs::read_dir(&dir)
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().is_dir())
            .count();
        assert!(
            n >= 5,
            "{id} v{}: {n} recorded cases, five are the minimum",
            p.version
        );
    }
    // Every recorded folder belongs to a prompt of this build, at its current version.
    for (name, _) in cases() {
        let known = PROMPTS.iter().any(|id| {
            rpt_app::ai::prompt(id).is_some_and(|p| name == format!("{id}-v{}", p.version))
        });
        assert!(
            known,
            "recordings of a prompt version that no longer exists: {name}"
        );
    }
}

// ---- E-2: recorded cases replay byte for byte ------------------------------------------------

#[test]
fn e2_recorded_cases_replay_byte_for_byte() {
    for (name, list) in cases() {
        for case in list {
            let label = format!("{name}/{}", case.dir.file_name().unwrap().to_string_lossy());
            if !update_mode() {
                for f in ["request.txt", "request.json"] {
                    assert!(
                        case.dir.join(f).is_file(),
                        "{label}: {f} is missing (RPT_UPDATE_AI_RECORDINGS=1 writes it)"
                    );
                }
            }
            let out = run_case(&case);
            let result = out.result.unwrap_or_else(|e| panic!("{label}: {e}"));
            // Exactly one call, and it was the recorded one (the transport refuses any other).
            assert_eq!(out.rig.replay.seen.lock().unwrap().len(), 1, "{label}");
            assert_eq!(
                result.text,
                case.spec["expect"]["text"].as_str().unwrap(),
                "{label}"
            );
            let want = &case.spec["expect"]["commit_message"];
            match result.commit_message {
                Some(m) => {
                    assert_eq!(m.subject, want["subject"].as_str().unwrap(), "{label}");
                    assert_eq!(m.body.as_deref(), want["body"].as_str(), "{label}");
                }
                None => assert!(want.is_null(), "{label}: a commit message was expected"),
            }
            let task_id = if matches!(task_of(&case.spec), AiTask::CommitMessage { .. }) {
                "commit-message"
            } else {
                "explain"
            };
            assert_eq!(result.prompt.id, task_id, "{label}");
            // Streamed: text deltas came before the end.
            assert!(
                out.events
                    .iter()
                    .any(|e| matches!(e, AiEvent::Delta { .. })),
                "{label}: no streamed piece"
            );
            assert!(
                matches!(out.events.last(), Some(AiEvent::Done { .. })),
                "{label}"
            );
            // What must not be in the call is not.
            let sent = out.rig.replay.seen.lock().unwrap();
            let body = body_text(&sent[0]);
            for absent in case.spec["absent"].as_array().unwrap() {
                let absent = absent.as_str().unwrap();
                assert!(!body.contains(absent), "{label}: {absent} was sent");
                let headers = format!("{:?}", sent[0].headers);
                assert!(
                    !headers.contains(absent),
                    "{label}: {absent} was sent in a header"
                );
            }
            if let Some(key) = case.spec["provider"]["key"].as_str() {
                assert!(!body.contains(key), "{label}: the key is in the body");
                assert!(
                    sent[0].headers.iter().any(|(_, v)| v.contains(key)),
                    "{label}: the key is not in a header"
                );
            }
        }
    }
}

#[test]
fn e2_an_unrecorded_call_is_refused_and_nothing_else_is_answered() {
    if update_mode() {
        return; // the recording mode answers everything; this test must not rewrite a recording
    }
    let (name, list) = cases()
        .into_iter()
        .find(|(n, _)| n.starts_with("commit-message"))
        .unwrap();
    let case = &list[0];
    let (rig, _tmp, root) = set_up(case, Mode::Recorded(recorded(&case.dir)));
    // A different working copy makes a different call.
    write(&root, "other.txt", Some("not recorded\n"));
    let err = rig
        .ai
        .run(&root, "x", &task_of(&case.spec), &|_| {})
        .expect_err(&name);
    assert!(err.to_string().contains("unrecorded call refused"), "{err}");
    assert_eq!(rig.replay.seen.lock().unwrap().len(), 1);
}

// ---- E-3: nothing secret leaves, the first preview is confirmed ------------------------------

const TOKEN: &str = "RPT-CANARY-token-9c1d7e4a2b6f";
const PASSWORD: &str = "RPT-CANARY-pass-3f5b8a1d0e7c";
const REVIEW: &str = "RPT-CANARY-review-1a2b3c4d5e6f";
const OTHER_KEY: &str = "RPT-CANARY-otherkey-7d8e9f0a1b2c";
const ENV_VALUE: &str = "RPT-CANARY-envvalue-4e5f6a7b8c9d";
const SIGNED: &str = "RPT-CANARY-signed-0a9b8c7d6e5f";

fn planted_repo() -> (tempfile::TempDir, PathBuf) {
    let setup = serde_json::json!({
        "commits": [
            { "message": "Initial commit", "files": { "app.py": "print('hi')\n" } },
            { "message": format!("Wire the API\n\nthe token is {TOKEN}"), "files": {
                "client.py": format!("API_KEY = \"{TOKEN}\"\n"),
                "settings.yml": format!("database:\n  password: {ENV_VALUE}\n"),
            } },
        ],
        "remote": "https://user@example.org/team/app.git",
        "work": {
            "app.py": format!("print('hi')\nheaders = {{'Authorization': 'Bearer {SIGNED}'}}\n"),
            "deploy.env": format!("PASSWORD={PASSWORD}\nREVIEW_TOKEN={REVIEW}\n"),
        },
    });
    build_repo(&setup)
}

fn planted_rig(mode: Mode) -> (Rig, tempfile::TempDir, PathBuf) {
    let rig = rig(mode);
    let (tmp, root) = planted_repo();
    let config = AiConfig {
        provider: AiProviderKind::Anthropic,
        model: "claude-sonnet-5-5".into(),
        base_url: None,
        embedding_model: None,
    };
    rig.ai.set_settings(Some(&settings_of(config))).unwrap();
    rig.ai
        .set_profile_key("default", "sk-ant-RPT-CANARY-0123456789")
        .unwrap();
    // Secrets of the keychain in scope: the host's credentials and token, a key of another provider.
    rig.store
        .set(
            &rpt_app::sync::credential_slot("example.org", "password"),
            PASSWORD,
        )
        .unwrap();
    rig.store
        .set(&tk_review::token_slot("example.org"), REVIEW)
        .unwrap();
    rig.store
        .set(
            &tk_ai::key_slot("repotailor/ai", AiProviderKind::Gemini),
            OTHER_KEY,
        )
        .unwrap();
    (rig, tmp, root)
}

fn planted_values() -> [&'static str; 6] {
    [TOKEN, PASSWORD, REVIEW, OTHER_KEY, ENV_VALUE, SIGNED]
}

fn explain_tasks() -> Vec<AiTask> {
    use rpt_app::ai::ExplainTarget as T;
    vec![
        AiTask::CommitMessage {
            paths: vec![],
            staged: false,
        },
        AiTask::Explain {
            target: T::Commit { rev: "HEAD".into() },
        },
        AiTask::Explain {
            target: T::WorkingCopy { paths: vec![] },
        },
        AiTask::Explain {
            target: T::Diff {
                from: "HEAD~1".into(),
                to: Some("HEAD".into()),
                path: None,
            },
        },
    ]
}

#[test]
fn e3_no_secret_leaves_and_first_use_preview_is_required() {
    let answer = r#"{"content":[{"type":"text","text":"Done."}],"stop_reason":"end_turn"}"#;
    for task in explain_tasks() {
        let (rig, _tmp, root) = planted_rig(Mode::Fixed(200, answer.into()));
        // The preview shows what a call would send: masked, and nothing has left yet.
        let preview = rig.ai.preview(&root, &task).unwrap();
        assert!(rig.replay.seen.lock().unwrap().is_empty());
        assert!(
            preview.required,
            "the first use of a profile needs the preview"
        );
        assert!(preview.masked > 0, "{task:?}: nothing was masked");
        let shown = serde_json::to_string(&preview).unwrap();
        for s in planted_values() {
            assert!(!shown.contains(s), "{task:?}: {s} is in the preview");
        }
        assert!(shown.contains("***"));
        assert_eq!(preview.endpoint, "https://api.anthropic.com/v1/messages");

        // Not confirmed yet: the call is refused and nothing is sent.
        let err = rig.ai.run(&root, "c1", &task, &|_| {}).unwrap_err();
        assert!(err.to_string().contains("confirm"), "{err}");
        assert!(rig.replay.seen.lock().unwrap().is_empty());

        // Confirmed: it goes out, and what goes out is what the preview showed.
        rig.ai.confirm_preview(&preview.profile).unwrap();
        rig.ai.run(&root, "c2", &task, &|_| {}).unwrap();
        let sent = rig.replay.seen.lock().unwrap();
        assert_eq!(sent.len(), 1);
        let body: Value = serde_json::from_slice(&sent[0].body.as_ref().unwrap().bytes).unwrap();
        assert_eq!(body["system"].as_str().unwrap(), preview.call.system);
        assert_eq!(
            body["messages"][0]["content"].as_str().unwrap(),
            preview.call.messages[0].content
        );
        // The model's own key is the one thing that travels, and only as a header.
        let everything = format!("{} {:?}", body_text(&sent[0]), sent[0].headers);
        for s in planted_values() {
            assert!(!everything.contains(s), "{task:?}: {s} left the device");
        }
        assert!(!body_text(&sent[0]).contains("sk-ant-RPT-CANARY"));
        // The preview is not required again once confirmed.
        assert!(!rig.ai.preview(&root, &task).unwrap().required);
    }
}

#[test]
fn e3_every_secret_in_the_store_is_masked_even_when_the_scan_finds_nothing() {
    // A password the scanner cannot know is a secret: it is in the keychain for the remote's host.
    let answer = r#"{"content":[{"type":"text","text":"ok"}],"stop_reason":"end_turn"}"#;
    let (rig, _tmp, root) = planted_rig(Mode::Fixed(200, answer.into()));
    write(
        &root,
        "notes.txt",
        Some(&format!("remember {PASSWORD} for later\n")),
    );
    let task = AiTask::CommitMessage {
        paths: vec!["/notes.txt".into()],
        staged: false,
    };
    let preview = rig.ai.preview(&root, &task).unwrap();
    assert!(!serde_json::to_string(&preview).unwrap().contains(PASSWORD));
}

#[test]
fn e3_the_preview_is_needed_each_time_when_the_settings_say_so() {
    let answer = r#"{"content":[{"type":"text","text":"Done."}],"stop_reason":"end_turn"}"#;
    let (rig, _tmp, root) = planted_rig(Mode::Fixed(200, answer.into()));
    let mut s = rig.ai.settings().unwrap().unwrap();
    s.preview = AiPreviewMode::Always;
    rig.ai.set_settings(Some(&s)).unwrap();
    let task = AiTask::Explain {
        target: rpt_app::ai::ExplainTarget::Commit { rev: "HEAD".into() },
    };
    assert!(
        rig.ai.run(&root, "a", &task, &|_| {}).is_err(),
        "no preview was shown"
    );
    rig.ai.preview(&root, &task).unwrap();
    rig.ai.run(&root, "b", &task, &|_| {}).unwrap();
    // One preview, one call.
    assert!(rig.ai.run(&root, "c", &task, &|_| {}).is_err());
    assert_eq!(rig.replay.seen.lock().unwrap().len(), 1);
}

#[test]
fn e3_a_profile_that_sends_elsewhere_needs_the_preview_again() {
    let (rig, _tmp, _root) = planted_rig(Mode::Hang);
    rig.ai.confirm_preview("default").unwrap();
    assert_eq!(rig.ai.settings().unwrap().unwrap().previewed, ["default"]);
    let mut s = rig.ai.settings().unwrap().unwrap();
    s.profiles[0].config.model = "claude-opus-5-5".into();
    rig.ai.set_settings(Some(&s)).unwrap();
    assert!(rig.ai.settings().unwrap().unwrap().previewed.is_empty());
    // A settings change that keeps the target keeps the confirmation, whatever the caller sent.
    rig.ai.confirm_preview("default").unwrap();
    let mut s = rig.ai.settings().unwrap().unwrap();
    s.previewed = vec![];
    s.profiles[0].label = "Renamed".into();
    rig.ai.set_settings(Some(&s)).unwrap();
    assert_eq!(rig.ai.settings().unwrap().unwrap().previewed, ["default"]);
}

// ---- E-4: nothing is applied -----------------------------------------------------------------

#[test]
fn e4_ai_never_changes_the_repository() {
    let answer =
        r#"{"content":[{"type":"text","text":"Add a client\n\nBody."}],"stop_reason":"end_turn"}"#;
    let (rig, _tmp, root) = planted_rig(Mode::Fixed(200, answer.into()));
    rig.ai.confirm_preview("default").unwrap();
    let before = snapshot(&root);
    for task in explain_tasks() {
        rig.ai.preview(&root, &task).unwrap();
        let result = rig.ai.run(&root, "r", &task, &|_| {}).unwrap();
        // The message is an answer for the commit form; the explanation is text.
        assert_eq!(
            result.commit_message.is_some(),
            matches!(task, AiTask::CommitMessage { .. })
        );
    }
    rig.ai.policy(&root).unwrap();
    assert_eq!(snapshot(&root), before, "a byte of the repository changed");
    assert!(!root.join(".git/repotailor").exists());
    // The only thing the task commands write is on this device: the settings, outside the repository.
    assert!(rig.config.path().join(SETTINGS_FILE).is_file());
}

// ---- E-5: providers, keys, opt-outs ----------------------------------------------------------

const ALL: [AiProviderKind; 7] = [
    AiProviderKind::Anthropic,
    AiProviderKind::OpenaiCompatible,
    AiProviderKind::Openai,
    AiProviderKind::AzureOpenai,
    AiProviderKind::Gemini,
    AiProviderKind::Mistral,
    AiProviderKind::Bedrock,
];

#[test]
fn e5_every_provider_of_the_kit_can_be_set_up() {
    let r = rig(Mode::Hang);
    for kind in ALL {
        let base = kind
            .capabilities()
            .needs_base_url
            .then(|| "https://example.test/v1".to_owned());
        let config = AiConfig {
            provider: kind,
            model: "some-model".into(),
            base_url: base,
            embedding_model: None,
        };
        r.ai.set_settings(Some(&settings_of(config.clone())))
            .unwrap();
        let back = r.ai.settings().unwrap().unwrap();
        assert_eq!(back.profiles[0].config, config, "{kind:?}");
        assert_eq!(back.preview, AiPreviewMode::FirstUse);
    }
    // Nothing is chosen in advance: until the user sets one up, there is no AI.
    let fresh = rig(Mode::Hang);
    assert_eq!(fresh.ai.settings().unwrap(), None);
    let (_t, root) = build_repo(
        &serde_json::json!({ "commits": [{ "message": "c", "files": { "a": "1\n" } }] }),
    );
    let err = fresh
        .ai
        .run(
            &root,
            "x",
            &AiTask::Explain {
                target: rpt_app::ai::ExplainTarget::Commit { rev: "HEAD".into() },
            },
            &|_| {},
        )
        .unwrap_err();
    assert!(err.to_string().contains("not set up"), "{err}");
    // Settings the kit refuses are refused, and the file stays as it was.
    let before = std::fs::read(r.config.path().join(SETTINGS_FILE)).unwrap();
    let mut bad = settings_of(AiConfig {
        provider: AiProviderKind::Anthropic,
        model: " ".into(),
        base_url: None,
        embedding_model: None,
    });
    assert!(r.ai.set_settings(Some(&bad)).is_err());
    bad.profiles[0].config.model = "m".into();
    bad.profiles.push(bad.profiles[0].clone());
    assert!(r.ai.set_settings(Some(&bad)).is_err());
    assert_eq!(
        std::fs::read(r.config.path().join(SETTINGS_FILE)).unwrap(),
        before
    );
}

#[test]
fn e5_bedrock_is_set_up_but_says_it_arrives_later() {
    let r = rig(Mode::Hang);
    let config = AiConfig {
        provider: AiProviderKind::Bedrock,
        model: "m".into(),
        base_url: Some("https://bedrock-runtime.eu-central-1.amazonaws.com".into()),
        embedding_model: None,
    };
    r.ai.set_settings(Some(&settings_of(config))).unwrap();
    r.ai.set_profile_key("default", "bedrock-key").unwrap();
    r.ai.confirm_preview("default").unwrap();
    let (_t, root) = build_repo(
        &serde_json::json!({ "commits": [{ "message": "c", "files": { "a": "1\n" } }] }),
    );
    let err =
        r.ai.run(
            &root,
            "x",
            &AiTask::Explain {
                target: rpt_app::ai::ExplainTarget::Commit { rev: "HEAD".into() },
            },
            &|_| {},
        )
        .unwrap_err();
    assert!(
        matches!(err, AppError::Unsupported { .. } | AppError::Invalid { .. }),
        "{err}"
    );
}

#[test]
fn e5_keys_live_only_in_the_keychain_and_never_in_errors() {
    let key = "sk-ant-RPT-CANARY-keyvalue-5566778899";
    let echo = format!(
        r#"{{"type":"error","error":{{"type":"authentication_error","message":"invalid x-api-key {key}"}}}}"#
    );
    let r = rig(Mode::Fixed(401, echo));
    let (_t, root) = build_repo(&serde_json::json!({
        "commits": [{ "message": "c", "files": { "a": "1\n" } }],
        "work": { "a": "2\n" }
    }));
    r.ai.set_settings(Some(&settings_of(AiConfig {
        provider: AiProviderKind::Anthropic,
        model: "claude-sonnet-5-5".into(),
        base_url: None,
        embedding_model: None,
    })))
    .unwrap();
    assert!(!r.ai.has_profile_key("default").unwrap());
    r.ai.set_profile_key("default", key).unwrap();
    assert!(r.ai.has_profile_key("default").unwrap());
    assert!(
        r.store.values().iter().any(|v| v == key),
        "the key is in the keychain"
    );
    // A provider-level key is a separate slot; deleting it leaves the profile's.
    assert!(!r.ai.has_key(AiProviderKind::Anthropic).unwrap());
    r.ai.confirm_preview("default").unwrap();

    let events = Mutex::new(Vec::new());
    let err =
        r.ai.run(
            &root,
            "e",
            &AiTask::CommitMessage {
                paths: vec![],
                staged: false,
            },
            &|e| events.lock().unwrap().push(format!("{e:?}")),
        )
        .unwrap_err();
    let shown = format!("{err} {err:?} {:?}", events.lock().unwrap());
    assert!(shown.contains("401"), "{shown}");
    assert!(
        !shown.contains(key),
        "the key is in an error or an event: {shown}"
    );
    assert!(matches!(events.lock().unwrap().last(), Some(e) if e.contains("Error")));

    // No file of the device or of the repository holds it.
    for dir in [r.config.path(), root.as_path()] {
        for (path, bytes) in snapshot(dir) {
            assert!(
                !String::from_utf8_lossy(&bytes).contains(key),
                "the key is in {path}"
            );
        }
    }
    r.ai.delete_profile_key("default").unwrap();
    assert!(!r.ai.has_profile_key("default").unwrap());
    // A key needs a valid profile id and a value.
    assert!(r.ai.set_profile_key("Bad Id", "k").is_err());
    assert!(r.ai.set_profile_key("ok", "  ").is_err());
}

#[test]
fn e5_no_key_is_a_plain_error_and_nothing_is_sent() {
    let r = rig(Mode::Hang);
    let (_t, root) = build_repo(
        &serde_json::json!({ "commits": [{ "message": "c", "files": { "a": "1\n" } }] }),
    );
    r.ai.set_settings(Some(&settings_of(AiConfig {
        provider: AiProviderKind::Anthropic,
        model: "m".into(),
        base_url: None,
        embedding_model: None,
    })))
    .unwrap();
    r.ai.confirm_preview("default").unwrap();
    let err =
        r.ai.run(
            &root,
            "x",
            &AiTask::Explain {
                target: rpt_app::ai::ExplainTarget::Commit { rev: "HEAD".into() },
            },
            &|_| {},
        )
        .unwrap_err();
    assert!(err.to_string().contains("API key"), "{err}");
    assert!(r.replay.seen.lock().unwrap().is_empty());
}

#[test]
fn e5_off_on_this_device_for_one_repository() {
    let r = rig(Mode::Hang);
    let (_t, root) = build_repo(
        &serde_json::json!({ "commits": [{ "message": "c", "files": { "a": "1\n" } }] }),
    );
    let (_t2, other) = build_repo(
        &serde_json::json!({ "commits": [{ "message": "c", "files": { "a": "1\n" } }] }),
    );
    r.ai.set_settings(Some(&settings_of(AiConfig {
        provider: AiProviderKind::OpenaiCompatible,
        model: "m".into(),
        base_url: Some("http://localhost:11434/v1".into()),
        embedding_model: None,
    })))
    .unwrap();
    r.ai.confirm_preview("default").unwrap();
    assert_eq!(
        r.ai.policy(&root).unwrap(),
        AiPolicy {
            file_off: false,
            device_off: false,
            max_context_bytes: None,
        }
    );

    // Another section of the repository's own file stays through off and on again.
    let config = root.join(".git/repotailor/config");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(&config, "[protected]\n\tbranch = main\n").unwrap();
    r.ai.set_device_opt_out(&root, true).unwrap();
    assert_eq!(
        r.ai.policy(&root).unwrap(),
        AiPolicy {
            file_off: false,
            device_off: true,
            max_context_bytes: None,
        }
    );
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(
        text.contains("[protected]") && text.contains("[ai]") && text.contains("off = true"),
        "{text}"
    );
    // Git itself reads it the same way.
    let out = git_cmd(&root)
        .args(["config", "-f", ".git/repotailor/config", "--bool", "ai.off"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "true");

    // Off: nothing is built, nothing is sent, and the repository is the only one affected.
    let task = AiTask::Explain {
        target: rpt_app::ai::ExplainTarget::Commit { rev: "HEAD".into() },
    };
    for err in [
        r.ai.run(&root, "x", &task, &|_| {}).unwrap_err(),
        r.ai.preview(&root, &task).unwrap_err(),
    ] {
        assert!(err.to_string().contains("turned off"), "{err}");
    }
    assert!(r.replay.seen.lock().unwrap().is_empty());
    assert_eq!(r.ai.policy(&other).unwrap(), AiPolicy::default());

    r.ai.set_device_opt_out(&root, false).unwrap();
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        "[protected]\n\tbranch = main\n"
    );
    assert_eq!(r.ai.policy(&root).unwrap(), AiPolicy::default());

    // A file Git cannot read is never overwritten.
    std::fs::write(&config, "[ai\n\toff =").unwrap();
    assert!(r.ai.set_device_opt_out(&root, true).is_err());
    assert_eq!(std::fs::read_to_string(&config).unwrap(), "[ai\n\toff =");
}

/// E-5: `ai: { enabled: false }` in `.repotailor.yml` turns AI off for that repository: the policy
/// says `file_off`, no context is built and no request is sent (the transport never sees one).
#[test]
fn e5_the_team_file_turns_ai_off_for_the_repository() {
    let r = rig(Mode::Hang);
    let (_t, root) = build_repo(
        &serde_json::json!({ "commits": [{ "message": "c", "files": { "a": "1\n" } }] }),
    );
    let (_t2, other) = build_repo(
        &serde_json::json!({ "commits": [{ "message": "c", "files": { "a": "1\n" } }] }),
    );
    r.ai.set_settings(Some(&settings_of(AiConfig {
        provider: AiProviderKind::OpenaiCompatible,
        model: "m".into(),
        base_url: Some("http://localhost:11434/v1".into()),
        embedding_model: None,
    })))
    .unwrap();
    r.ai.confirm_preview("default").unwrap();
    assert_eq!(r.ai.policy(&root).unwrap(), AiPolicy::default());

    std::fs::write(
        root.join(".repotailor.yml"),
        "version: 1\nai:\n  enabled: false\n",
    )
    .unwrap();
    assert_eq!(
        r.ai.policy(&root).unwrap(),
        AiPolicy {
            file_off: true,
            device_off: false,
            max_context_bytes: None,
        }
    );
    let task = AiTask::Explain {
        target: rpt_app::ai::ExplainTarget::Commit { rev: "HEAD".into() },
    };
    for err in [
        r.ai.run(&root, "x", &task, &|_| {}).unwrap_err(),
        r.ai.preview(&root, &task).unwrap_err(),
    ] {
        assert!(err.to_string().contains("turned off"), "{err}");
    }
    assert!(r.replay.seen.lock().unwrap().is_empty());
    // Only that repository; and enabled: true (or no file) leaves AI on.
    assert_eq!(r.ai.policy(&other).unwrap(), AiPolicy::default());
    std::fs::write(
        root.join(".repotailor.yml"),
        "version: 1\nai:\n  enabled: true\n",
    )
    .unwrap();
    assert_eq!(r.ai.policy(&root).unwrap(), AiPolicy::default());
}

#[test]
fn e5_a_damaged_settings_file_is_never_overwritten() {
    let r = rig(Mode::Hang);
    let path = r.config.path().join(SETTINGS_FILE);
    std::fs::write(&path, "{ not json").unwrap();
    assert!(r.ai.settings().is_err());
    let ok = settings_of(AiConfig {
        provider: AiProviderKind::Anthropic,
        model: "m".into(),
        base_url: None,
        embedding_model: None,
    });
    assert!(r.ai.set_settings(Some(&ok)).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
}

#[test]
fn e5_turning_ai_off_removes_the_settings_and_keeps_a_copy() {
    let r = rig(Mode::Hang);
    let path = r.config.path().join(SETTINGS_FILE);
    let s = settings_of(AiConfig {
        provider: AiProviderKind::Anthropic,
        model: "m".into(),
        base_url: None,
        embedding_model: None,
    });
    r.ai.set_settings(Some(&s)).unwrap();
    r.ai.set_settings(None).unwrap();
    assert!(!path.exists());
    assert!(r.config.path().join("ai.json.bak").is_file());
    assert_eq!(r.ai.settings().unwrap(), None);
}

#[test]
fn e5_a_running_call_can_be_cancelled() {
    let r = Arc::new(rig(Mode::Hang));
    let (_t, root) = build_repo(&serde_json::json!({
        "commits": [{ "message": "c", "files": { "a": "1\n" } }],
        "work": { "a": "2\n" }
    }));
    r.ai.set_settings(Some(&settings_of(AiConfig {
        provider: AiProviderKind::OpenaiCompatible,
        model: "m".into(),
        base_url: Some("http://localhost:1/v1".into()),
        embedding_model: None,
    })))
    .unwrap();
    r.ai.confirm_preview("default").unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let worker = {
        let (r, events, root) = (r.clone(), events.clone(), root.clone());
        std::thread::spawn(move || {
            r.ai.run(
                &root,
                "slow",
                &AiTask::CommitMessage {
                    paths: vec![],
                    staged: false,
                },
                &|e| events.lock().unwrap().push(format!("{e:?}")),
            )
        })
    };
    let start = std::time::Instant::now();
    while !worker.is_finished() {
        assert!(start.elapsed().as_secs() < 20, "the call did not stop");
        r.ai.cancel("slow").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let err = worker.join().unwrap().unwrap_err();
    assert!(err.to_string().contains("cancelled"), "{err}");
    assert!(
        events
            .lock()
            .unwrap()
            .last()
            .is_some_and(|e| e.contains("Cancelled"))
    );
}
