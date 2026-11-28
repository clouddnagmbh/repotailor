// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 6, W6-4 (docs/wellen/welle-6.md): a further source of the AI policy is merged with the
//! device setting and `.repotailor.yml` and can only forbid, never allow. The source is
//! installed once per process, so everything runs in one test, in order.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use rpt_app::ai::{
    Ai, AiPolicy, AiService, AiTask, ExplainTarget, PolicySource, install_policy_source,
    merge_policy,
};
use tk_net::transport::{HttpRequest, Response, Transport, TransportError};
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

/// Counts what would be sent; the policy has to stop a call before this is reached.
#[derive(Clone, Default)]
struct Counting(Arc<Mutex<u32>>);

impl Transport for Counting {
    fn send(
        &self,
        _request: HttpRequest,
    ) -> impl std::future::Future<Output = Result<Response, TransportError>> {
        *self.0.lock().unwrap() += 1;
        async { Err(TransportError::Other("no network in this test".into())) }
    }
}

/// What the source answers now, per repository folder name.
#[derive(Default)]
struct Rules(Mutex<BTreeMap<String, AiPolicy>>);

struct Source(Arc<Rules>);

impl PolicySource for Source {
    fn policy(&self, worktree: &Path) -> Option<AiPolicy> {
        let name = worktree.file_name()?.to_str()?.to_owned();
        self.0.0.lock().unwrap().get(&name).copied()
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

fn repo(parent: &Path, name: &str) -> PathBuf {
    let dir = parent.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "c"]);
    dir
}

const OFF: AiPolicy = AiPolicy {
    file_off: true,
    device_off: false,
    max_context_bytes: None,
};
const ON: AiPolicy = AiPolicy {
    file_off: false,
    device_off: false,
    max_context_bytes: None,
};

#[test]
fn merging_can_only_add_restrictions() {
    let all = [
        ON,
        OFF,
        AiPolicy {
            file_off: false,
            device_off: true,
            max_context_bytes: None,
        },
        AiPolicy {
            file_off: true,
            device_off: true,
            max_context_bytes: None,
        },
    ];
    for base in all {
        assert_eq!(merge_policy(base, None), base);
        for extra in all {
            let m = merge_policy(base, Some(extra));
            assert!(m.file_off >= base.file_off && m.device_off >= base.device_off);
            assert_eq!(m.file_off, base.file_off || extra.file_off);
            assert_eq!(m.device_off, base.device_off || extra.device_off);
        }
    }
}

#[test]
fn a_source_can_forbid_and_never_allow() {
    let parent = tempfile::tempdir().unwrap();
    let free = repo(parent.path(), "free");
    let blocked = repo(parent.path(), "blocked");
    let team_off = repo(parent.path(), "team-off");
    std::fs::write(
        team_off.join(".repotailor.yml"),
        "version: 1\nai:\n  enabled: false\n",
    )
    .unwrap();

    let config = tempfile::tempdir().unwrap();
    let transport = Counting::default();
    let ai = Ai::new(
        config.path(),
        Arc::new(MemStore::default()),
        transport.clone(),
    );
    let explain = AiTask::Explain {
        target: ExplainTarget::Commit { rev: "HEAD".into() },
    };

    // 1. No source installed: the policy is that of the device and the file.
    assert_eq!(ai.policy(&free).unwrap(), ON);
    assert_eq!(ai.policy(&blocked).unwrap(), ON);
    assert_eq!(ai.policy(&team_off).unwrap(), OFF);

    // 2. A source that has no say changes nothing.
    let rules = Arc::new(Rules::default());
    install_policy_source(Arc::new(Source(rules.clone()))).unwrap();
    assert!(install_policy_source(Arc::new(Source(rules.clone()))).is_err());
    assert_eq!(ai.policy(&free).unwrap(), ON);
    assert_eq!(ai.policy(&team_off).unwrap(), OFF);

    // 3. It forbids for one repository; the others are untouched, and nothing is sent.
    rules.0.lock().unwrap().insert("blocked".into(), OFF);
    assert_eq!(ai.policy(&blocked).unwrap(), OFF);
    assert_eq!(ai.policy(&free).unwrap(), ON);
    for err in [
        ai.preview(&blocked, &explain).unwrap_err(),
        ai.run(&blocked, "c1", &explain, &|_| {}).unwrap_err(),
    ] {
        assert!(err.to_string().contains("turned off"), "{err}");
    }
    assert_eq!(*transport.0.lock().unwrap(), 0);

    // 4. It cannot allow: "on" from the source does not lift what the file or the device says.
    rules.0.lock().unwrap().insert("team-off".into(), ON);
    assert_eq!(ai.policy(&team_off).unwrap(), OFF);
    ai.set_device_opt_out(&free, true).unwrap();
    rules.0.lock().unwrap().insert("free".into(), ON);
    assert_eq!(
        ai.policy(&free).unwrap(),
        AiPolicy {
            file_off: false,
            device_off: true,
            max_context_bytes: None,
        }
    );

    // 5. Both restrictions together, and the device setting still turns off on its own.
    rules.0.lock().unwrap().insert(
        "free".into(),
        AiPolicy {
            file_off: true,
            device_off: false,
            max_context_bytes: None,
        },
    );
    assert_eq!(
        ai.policy(&free).unwrap(),
        AiPolicy {
            file_off: true,
            device_off: true,
            max_context_bytes: None,
        }
    );
    rules.0.lock().unwrap().clear();
    ai.set_device_opt_out(&free, false).unwrap();
    assert_eq!(ai.policy(&free).unwrap(), ON);
    assert_eq!(ai.policy(&blocked).unwrap(), ON);
}
