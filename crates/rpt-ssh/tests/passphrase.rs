// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! A-5: the passphrase of an encrypted key is asked once and kept in the keychain (slot
//! `repotailor/ssh/<fingerprint>`); it is in no file and no log. The test records every log line
//! (russh logs through `log`) and searches the home folder, `~/.ssh` and the config folder.

mod common;

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use common::*;
use rpt_app::ssh::{HostKeyDecision, SshService as _};
use rpt_ssh::{LocalSsh, fingerprint, passphrase_slot};
use tk_git_types::GitError;
use tk_secrets::SecretStore as _;

const PASSPHRASE: &str = "correct horse 42 battery";

/// Every log line of this test binary.
struct Capture(Mutex<Vec<String>>);

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        self.0
            .lock()
            .unwrap()
            .push(format!("{} {}", record.target(), record.args()));
    }
    fn flush(&self) {}
}

fn capture() -> &'static Capture {
    static LOG: OnceLock<&'static Capture> = OnceLock::new();
    LOG.get_or_init(|| {
        let log: &'static Capture = Box::leak(Box::new(Capture(Mutex::new(Vec::new()))));
        log::set_logger(log).unwrap();
        log::set_max_level(log::LevelFilter::Trace);
        log
    })
}

/// Every file below `dir` that contains `needle`.
fn files_with(dir: &Path, needle: &[u8]) -> Vec<String> {
    let mut hits = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if std::fs::read(&path)
                .is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle))
            {
                hits.push(path.display().to_string());
            }
        }
    }
    hits
}

#[test]
fn asked_once_kept_in_the_keychain_never_in_a_file_or_log() {
    need_git!();
    let log = capture();
    let server = Server::start();
    let author = tmp("pp-author");
    work(author.path(), &[("a.txt", "a\n")]);
    let origin = server.bare("origin.git");
    git(
        author.path(),
        &["push", "-q", origin.to_str().unwrap(), "main"],
    );

    let mut user = user(Answer::new(HostKeyDecision::TrustAlways));
    let key = ed25519("locked");
    write_key(user.ssh_dir(), "id_ed25519", &key, Some(PASSPHRASE));
    server.authorize(key.public_key());
    let id = fingerprint(key.public_key());
    let prompter = Arc::new(Passphrase {
        passphrase: Some(PASSPHRASE.into()),
        asked: AtomicUsize::new(0),
    });
    user.env.passphrases = Some(prompter.clone());

    // First connection: asked once, kept in the keychain.
    let parent = tmp("pp-parent");
    let first = clone(&server.url("origin.git"), parent.path(), &user.client()).unwrap();
    assert_eq!(prompter.asked.load(Ordering::SeqCst), 1);
    assert_eq!(
        user.secrets.get(&passphrase_slot(&id)).unwrap().as_deref(),
        Some(PASSPHRASE)
    );
    assert_eq!(passphrase_slot(&id).space, "repotailor");
    assert_eq!(passphrase_slot(&id).group, "ssh");
    assert_eq!(passphrase_slot(&id).name, id);
    std::fs::remove_dir_all(&first).unwrap();

    // Second connection: from the keychain, nobody asked.
    clone(&server.url("origin.git"), parent.path(), &user.client()).unwrap();
    assert_eq!(prompter.asked.load(Ordering::SeqCst), 1);

    // The settings page shows it as saved; forgetting it removes it, setting a wrong one fails.
    let ssh = LocalSsh::new(user.env.clone());
    let listed = ssh.keys().unwrap();
    assert!(listed[0].encrypted && listed[0].passphrase_saved);
    ssh.forget_passphrase(&id).unwrap();
    assert_eq!(user.secrets.get(&passphrase_slot(&id)).unwrap(), None);
    assert!(!ssh.keys().unwrap()[0].passphrase_saved);
    let wrong = ssh.set_passphrase(&id, "wrong").unwrap_err();
    assert!(!wrong.to_string().contains(PASSPHRASE));
    assert_eq!(user.secrets.get(&passphrase_slot(&id)).unwrap(), None);

    // Without a passphrase and nobody to ask: a sentence that says where to enter it.
    user.env.passphrases = None;
    let parent2 = tmp("pp-parent2");
    let err = clone(&server.url("origin.git"), parent2.path(), &user.client()).unwrap_err();
    match &err {
        GitError::Failed(m) => assert!(m.contains("passphrase") && m.contains("id_ed25519"), "{m}"),
        other => panic!("{other:?}"),
    }
    ssh.set_passphrase(&id, PASSPHRASE).unwrap();
    clone(&server.url("origin.git"), parent2.path(), &user.client()).unwrap();

    // Nowhere on disk (home, ~/.ssh, config folder, the clones), in no log line, no error.
    for dir in [user.home.path(), parent.path(), parent2.path()] {
        assert_eq!(files_with(dir, PASSPHRASE.as_bytes()), Vec::<String>::new());
    }
    let lines = log.0.lock().unwrap();
    assert!(lines.iter().all(|l| !l.contains(PASSPHRASE)));
    assert!(!format!("{err:?}").contains(PASSPHRASE));
}
