// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Who answers the questions a connection asks: host keys ([`HostKeyPrompter`]) and passphrases
//! ([`PassphrasePrompter`]).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use rpt_app::ssh::{HostKeyDecision, HostKeyPrompt, HostKeyPrompter, SshKey};

/// Rejects every unknown or changed host key: the MCP server and every run without someone to
/// ask (a CLI without a terminal).
#[derive(Debug, Clone, Copy, Default)]
pub struct RejectHostKeys;

impl HostKeyPrompter for RejectHostKeys {
    fn ask(&self, _prompt: &HostKeyPrompt) -> HostKeyDecision {
        HostKeyDecision::Reject
    }
}

/// Asks for the passphrase of an encrypted key that has none in the keychain (once: a passphrase
/// that works goes to the keychain). `None`: the user declined, the key is skipped.
pub trait PassphrasePrompter: Send + Sync {
    fn ask(&self, key: &SshKey) -> Option<String>;
}

type Notify = Arc<dyn Fn(&HostKeyPrompt) + Send + Sync>;

#[derive(Default)]
struct Queue {
    open: BTreeMap<String, (HostKeyPrompt, Option<HostKeyDecision>)>,
}

/// Host-key questions waiting for an answer from elsewhere: the desktop app shows each in a
/// dialog (it polls [`pending`](Self::pending) and gets `notify`), the answer comes back through
/// [`answer`](Self::answer). The connection waits on its own thread; without an answer within
/// `timeout` it is rejected.
#[derive(Clone)]
pub struct PendingHostKeys {
    inner: Arc<(Mutex<Queue>, Condvar)>,
    timeout: Duration,
    notify: Option<Notify>,
}

impl PendingHostKeys {
    pub fn new(timeout: Duration) -> Self {
        Self {
            inner: Arc::new((Mutex::new(Queue::default()), Condvar::new())),
            timeout,
            notify: None,
        }
    }

    /// Calls `notify` with every new question (the desktop app emits `ssh:host-key`).
    pub fn with_notify(mut self, notify: impl Fn(&HostKeyPrompt) + Send + Sync + 'static) -> Self {
        self.notify = Some(Arc::new(notify));
        self
    }

    pub fn pending(&self) -> Vec<HostKeyPrompt> {
        let queue = self.inner.0.lock().unwrap_or_else(|e| e.into_inner());
        queue
            .open
            .values()
            .filter(|(_, answer)| answer.is_none())
            .map(|(p, _)| p.clone())
            .collect()
    }

    /// Answers the question `id`; `false` when there is no such open question (answered, timed
    /// out, or never asked).
    pub fn answer(&self, id: &str, decision: HostKeyDecision) -> bool {
        let (lock, wake) = &*self.inner;
        let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
        match queue.open.get_mut(id) {
            Some((_, answer @ None)) => {
                *answer = Some(decision);
                wake.notify_all();
                true
            }
            _ => false,
        }
    }
}

impl HostKeyPrompter for PendingHostKeys {
    fn ask(&self, prompt: &HostKeyPrompt) -> HostKeyDecision {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = format!("hk-{}", NEXT.fetch_add(1, Ordering::Relaxed));
        let prompt = HostKeyPrompt {
            id: id.clone(),
            ..prompt.clone()
        };
        let (lock, wake) = &*self.inner;
        lock.lock()
            .unwrap_or_else(|e| e.into_inner())
            .open
            .insert(id.clone(), (prompt.clone(), None));
        if let Some(notify) = &self.notify {
            notify(&prompt);
        }
        let deadline = Instant::now() + self.timeout;
        let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some((_, Some(decision))) = queue.open.get(&id) {
                let decision = *decision;
                queue.open.remove(&id);
                return decision;
            }
            let now = Instant::now();
            if now >= deadline {
                queue.open.remove(&id);
                return HostKeyDecision::Reject;
            }
            queue = wake
                .wait_timeout(queue, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}
