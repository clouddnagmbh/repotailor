// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Git LFS without `git-lfs` (wave 3, strand E; docs/wellen/welle-3.md E-2 … E-6): pointer files
//! by the spec, the batch API against a local stub (HTTPS credentials, SSH
//! `git-lfs-authenticate`, progress, aborted downloads), smudge on checkout, switch, clone and
//! pull, clean on commit, upload before push, a repository as `git lfs` makes it, snapshots,
//! `track`/`untrack` with undo. Real `git` builds the fixtures and is the witness; when
//! `git-lfs` is installed it is compared with too, never needed.

mod lfs_support;
mod sync_fixture;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Once};

use lfs_support::*;
use rpt_app::lfs::{self, LfsPointer, pointer, store};
use sync_fixture::{fixture, git, read, write, writer};

const ATTRIBUTES: &str = "*.bin filter=lfs diff=lfs merge=lfs -text\n";

fn setup() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        lfs::install_credentials(Arc::new(TestCredentials));
        rpt_app::undo::install_operation_log(rpt_app::timemachine::operation_log());
    });
}

fn have_git_lfs() -> bool {
    Command::new("git-lfs")
        .arg("version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn common(dir: &Path) -> PathBuf {
    dir.join(".git")
}

fn blob_text(dir: &Path, rev_path: &str) -> String {
    let out = Command::new("git")
        .args(["cat-file", "-p", rev_path])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{rev_path}");
    String::from_utf8(out.stdout).unwrap()
}

/// The fixture of strand F with `*.bin` tracked and the stub as LFS server of both clones.
fn lfs_fixture(server: &Server) -> sync_fixture::Fixture {
    setup();
    let f = fixture();
    for dir in [&f.work, &f.other] {
        git(dir, &["config", "lfs.url", &server.url()]);
    }
    f
}

/// Commits `.gitattributes` and `a.bin` (with RepoTailor: clean stores the pointer).
fn commit_lfs_file(f: &sync_fixture::Fixture, content: &str) -> LfsPointer {
    write(&f.work, ".gitattributes", ATTRIBUTES);
    write(&f.work, "a.bin", content);
    writer()
        .commit(
            &f.work,
            "Add a.bin",
            &["/.gitattributes".to_owned(), "/a.bin".to_owned()],
        )
        .unwrap();
    pointer::of(content.as_bytes())
}

#[test]
fn e2_pointer_files_follow_spec_v1() {
    let server = Server::start();
    let f = lfs_fixture(&server);
    let p = commit_lfs_file(&f, "binary-ish content\n");
    // Byte for byte as the spec (and git-lfs) writes it.
    assert_eq!(
        blob_text(&f.work, "HEAD:a.bin"),
        format!(
            "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize {}\n",
            p.oid, p.size
        )
    );
    // The test data of the spec.
    let spec = "version https://git-lfs.github.com/spec/v1\noid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\nsize 12345\n";
    let parsed = pointer::parse(spec.as_bytes()).unwrap();
    assert_eq!(pointer::encode(&parsed), spec.as_bytes());
    // The object lives where git-lfs keeps it, and is the content.
    let object = common(&f.work).join(format!(
        "lfs/objects/{}/{}/{}",
        &p.oid[..2],
        &p.oid[2..4],
        p.oid
    ));
    assert_eq!(
        std::fs::read_to_string(&object).unwrap(),
        "binary-ish content\n"
    );
    // The working file keeps its content; Git sees nothing changed.
    assert_eq!(read(&f.work, "a.bin"), "binary-ish content\n");
    assert_eq!(rpt_app::git::read::status(&f.work).unwrap().files, vec![]);
    // A damaged object is never accepted (SHA-256 and size checked).
    let mut incoming = store::Incoming::new(&common(&f.other), &p).unwrap();
    incoming.write(b"binary-ish c0ntent\n").unwrap();
    assert!(incoming.finish().is_err());
    assert!(!store::has(&common(&f.other), &p));
}

#[test]
fn e3_batch_api_download_and_upload_against_a_local_stub() {
    let server = Server::start();
    let f = lfs_fixture(&server);
    let p = commit_lfs_file(&f, "uploaded over the batch API\n");
    // Upload before push, with the stored credentials.
    writer().push(&f.work).unwrap();
    assert!(server.has(&p.oid));
    let seen = server.seen();
    assert!(
        seen.iter()
            .any(|s| s.path == "/repo.git/info/lfs/objects/batch"
                && s.authorization.as_deref() == Some(BASIC)
                && String::from_utf8_lossy(&s.body).contains("\"operation\":\"upload\""))
    );
    assert!(seen.iter().any(|s| s.method == "PUT"));
    assert!(seen.iter().any(|s| s.path == "/verify"));

    // Someone else's clone made by plain `git` holds the pointer; Download fetches it.
    git(&f.other, &["pull", "-q", "--no-rebase"]);
    assert!(read(&f.other, "a.bin").starts_with("version https://git-lfs"));
    let status = lfs::status(&f.other).unwrap();
    assert!(status.enabled);
    assert_eq!(status.patterns, ["*.bin"]);
    assert_eq!(status.endpoint.as_deref(), Some(server.url().as_str()));
    let file = &status.files[0];
    assert_eq!(
        (file.path.as_str(), file.downloaded, file.checked_out),
        ("/a.bin", false, false)
    );

    // An aborted download leaves no half object and the pointer in place.
    server
        .state
        .cut_next_download
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(lfs::pull(&f.other, &[]).is_err());
    assert!(!store::has(&common(&f.other), &p));
    let tmp = common(&f.other).join("lfs/tmp");
    assert_eq!(std::fs::read_dir(&tmp).map(|d| d.count()).unwrap_or(0), 0);
    assert!(read(&f.other, "a.bin").starts_with("version https://git-lfs"));

    // Progress while a download runs.
    server
        .state
        .slow_ms
        .store(800, std::sync::atomic::Ordering::SeqCst);
    let other = f.other.clone();
    let running = std::thread::spawn(move || lfs::pull(&other, &["/a.bin".to_owned()]));
    let mut watched = None;
    for _ in 0..200 {
        if let Some(progress) = lfs::progress(&f.other).unwrap() {
            watched = Some(progress);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let done = running.join().unwrap().unwrap();
    let watched = watched.expect("the transfer showed its progress");
    assert_eq!(watched.direction, lfs::LfsDirection::Download);
    assert_eq!((watched.files, watched.bytes), (1, p.size));
    assert!(
        done.message.contains("Downloaded 1 LFS file"),
        "{}",
        done.message
    );
    assert_eq!(lfs::progress(&f.other).unwrap(), None);
    assert_eq!(read(&f.other, "a.bin"), "uploaded over the batch API\n");
    let status = lfs::status(&f.other).unwrap();
    assert!(status.files[0].downloaded && status.files[0].checked_out);
    // Git (without git-lfs) still sees the pointer it stores: nothing changed.
    assert_eq!(rpt_app::git::read::status(&f.other).unwrap().files, vec![]);
}

#[test]
fn e3_ssh_remotes_ask_git_lfs_authenticate() {
    let server = Server::start();
    setup();
    let f = fixture();
    let p = pointer::of(b"over ssh\n");
    server.put(b"over ssh\n");
    // A commit holding the pointer (as a clone without git-lfs sees it), on an SSH remote.
    write(&f.work, ".gitattributes", ATTRIBUTES);
    std::fs::write(f.work.join("a.bin"), pointer::encode(&p)).unwrap();
    git(&f.work, &["add", "-A"]);
    git(&f.work, &["commit", "-q", "-m", "pointer"]);
    git(
        &f.work,
        &[
            "remote",
            "set-url",
            "origin",
            "git@lfs.example:team/app.git",
        ],
    );
    let ssh = Arc::new(FakeSsh {
        href: server.url(),
        commands: Default::default(),
    });
    let connector = ssh.clone();
    let work = f.work.clone();
    rpt_app::ssh::install_connector(move |path| {
        path.starts_with(&work)
            .then(|| connector.clone() as Arc<dyn tk_git_types::ssh::SshConnector>)
    });
    lfs::pull(&f.work, &[]).unwrap();
    assert_eq!(read(&f.work, "a.bin"), "over ssh\n");
    assert_eq!(
        *ssh.commands.lock().unwrap(),
        ["git-lfs-authenticate 'team/app.git' download"]
    );
    let seen = server.seen();
    assert!(!seen.is_empty());
    assert!(
        seen.iter()
            .all(|s| s.authorization.as_deref() == Some(SSH_TOKEN))
    );
}

#[test]
fn e4_checkout_commit_and_push_handle_lfs_files() {
    let server = Server::start();
    let f = lfs_fixture(&server);
    let p = commit_lfs_file(&f, "version one\n");
    writer().push(&f.work).unwrap();

    // Switch: a branch without the file and back; with the object gone locally, the switch
    // downloads it.
    git(&f.work, &["branch", "plain", "HEAD~1"]);
    writer().checkout(&f.work, "plain").unwrap();
    assert!(!f.work.join("a.bin").exists());
    std::fs::remove_dir_all(common(&f.work).join("lfs/objects")).unwrap();
    writer().checkout(&f.work, "main").unwrap();
    assert_eq!(read(&f.work, "a.bin"), "version one\n");
    assert!(store::has(&common(&f.work), &p));

    // Offline: the pointer stays (with the hint in the LFS view), never a broken file.
    writer().checkout(&f.work, "plain").unwrap();
    std::fs::remove_dir_all(common(&f.work).join("lfs/objects")).unwrap();
    git(
        &f.work,
        &["config", "lfs.url", "http://127.0.0.1:9/nothing"],
    );
    writer().checkout(&f.work, "main").unwrap();
    assert_eq!(
        read(&f.work, "a.bin"),
        String::from_utf8(pointer::encode(&p)).unwrap()
    );
    let status = lfs::status(&f.work).unwrap();
    assert!(!status.files[0].downloaded && !status.files[0].checked_out);
    assert_eq!(rpt_app::git::read::status(&f.work).unwrap().files, vec![]);
    git(&f.work, &["config", "lfs.url", &server.url()]);
    lfs::pull(&f.work, &[]).unwrap();
    assert_eq!(read(&f.work, "a.bin"), "version one\n");

    // Pull brings someone else's LFS change as content.
    let theirs = b"version two from bob\n";
    server.put(theirs);
    git(&f.other, &["pull", "-q", "--no-rebase"]);
    std::fs::write(f.other.join("a.bin"), pointer::encode(&pointer::of(theirs))).unwrap();
    git(&f.other, &["commit", "-q", "-am", "bob's version"]);
    git(&f.other, &["push", "-q", "origin", "main"]);
    writer().pull(&f.work).unwrap();
    assert_eq!(read(&f.work, "a.bin").as_bytes(), theirs);

    // Clone: the checkout of a fresh clone smudges (the endpoint comes from `.lfsconfig`).
    write(
        &f.work,
        ".lfsconfig",
        &format!("[lfs]\n\turl = {}\n", server.url()),
    );
    writer()
        .commit(&f.work, "lfsconfig", &["/.lfsconfig".to_owned()])
        .unwrap();
    writer().push(&f.work).unwrap();
    let parent = tempfile::tempdir().unwrap();
    let cloned =
        rpt_app::ssh::clone(f.remote.to_str().unwrap(), parent.path(), &TestCredentials).unwrap();
    assert_eq!(read(&cloned, "a.bin").as_bytes(), theirs);

    // Push uploads first and stops when that fails: the remote branch stays.
    let before = f.remote_ref("refs/heads/main");
    write(&f.work, "a.bin", "version three\n");
    writer()
        .commit(&f.work, "three", &["/a.bin".to_owned()])
        .unwrap();
    server
        .state
        .refuse_uploads
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let refused = writer().push(&f.work).unwrap_err();
    assert!(refused.to_string().contains("LFS"), "{refused}");
    assert_eq!(f.remote_ref("refs/heads/main"), before);
}

/// A repository as `git lfs track` + `git add` + `git commit` leave it (with `git-lfs` when it
/// is installed, else the same bytes by hand: `.gitattributes`, the pointer blob, the object in
/// `.git/lfs/objects`), pushed to a bare remote that keeps the objects like git-lfs' standalone
/// file transfer.
fn git_lfs_fixture(content: &[u8]) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let base = tk_git::canonical(tmp.path()).unwrap();
    let remote = base.join("remote.git");
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare", "-b", "main"]);
    let seed = base.join("seed");
    std::fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init", "-q", "-b", "main"]);
    std::fs::write(seed.join("image.bin"), content).unwrap();
    std::fs::write(seed.join("notes.txt"), "plain text\n").unwrap();
    if have_git_lfs() {
        git(&seed, &["lfs", "install", "--local"]);
        git(&seed, &["lfs", "track", "*.bin"]);
        git(&seed, &["add", "-A"]);
    } else {
        std::fs::write(seed.join(".gitattributes"), ATTRIBUTES).unwrap();
        let p = store::insert(&seed.join(".git"), content).unwrap();
        std::fs::write(seed.join("image.bin"), pointer::encode(&p)).unwrap();
        git(&seed, &["add", "-A"]);
    }
    git(&seed, &["commit", "-q", "-m", "init"]);
    git(
        &seed,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&seed, &["push", "-q", "origin", "main"]);
    // The objects on the remote, where a file remote keeps them.
    let p = pointer::of(content);
    std::fs::create_dir_all(remote.join("lfs/objects")).unwrap();
    store::insert(&remote, content).unwrap();
    assert!(store::has(&remote, &p));
    (tmp, remote, seed)
}

#[test]
fn e5_a_git_lfs_repository_checks_out_byte_for_byte() {
    setup();
    let content: Vec<u8> = (0..5000u32).flat_map(|i| i.to_le_bytes()).collect();
    let (_tmp, remote, seed) = git_lfs_fixture(&content);
    let p = pointer::of(&content);
    assert_eq!(
        blob_text(&seed, "HEAD:image.bin").as_bytes(),
        pointer::encode(&p)
    );

    // Clone with RepoTailor: no git-lfs at run time, the files are the content.
    let parent = tempfile::tempdir().unwrap();
    let work =
        rpt_app::ssh::clone(remote.to_str().unwrap(), parent.path(), &TestCredentials).unwrap();
    assert_eq!(std::fs::read(work.join("image.bin")).unwrap(), content);
    assert_eq!(read(&work, "notes.txt"), "plain text\n");
    assert_eq!(rpt_app::git::read::status(&work).unwrap().files, vec![]);
    // The viewers show the content at a revision too.
    let blob = rpt_app::git::read::blob(&work, Some("HEAD"), "/image.bin").unwrap();
    assert_eq!(blob.size, content.len() as u64);
    assert!(!blob.lfs_pointer);

    // A snapshot of the time machine keeps the LFS file as a pointer; its object stays.
    let edited = b"an edited image\n";
    std::fs::write(work.join("image.bin"), edited).unwrap();
    let service = rpt_app::timemachine::GitTimeMachine::new(rpt_app::timemachine::operation_log());
    let snap = rpt_app::timemachine::TimeMachineService::snapshot(&service, &work).unwrap();
    let held = blob_text(&work, &format!("{}:files/image.bin", snap.commit));
    assert_eq!(held.as_bytes(), pointer::encode(&pointer::of(edited)));
    assert!(store::has(&common(&work), &pointer::of(edited)));
    assert!(store::has(&common(&work), &p));
}

#[test]
fn e6_track_and_untrack_equal_git_lfs_track() {
    setup();
    let f = fixture();
    write(&f.work, ".gitattributes", "*.txt text");
    let before = std::fs::read(f.work.join(".gitattributes")).unwrap();

    let done = lfs::track(&f.work, "*.psd").unwrap();
    assert_eq!(done.operation.action, lfs::ACTION_TRACK);
    let tracked = read(&f.work, ".gitattributes");
    assert_eq!(
        tracked,
        "*.txt text\n*.psd filter=lfs diff=lfs merge=lfs -text\n"
    );
    let spaced = lfs::track(&f.work, "my file.bin").unwrap();
    assert_eq!(spaced.operation.action, lfs::ACTION_TRACK);
    if have_git_lfs() {
        // The same as git-lfs, on a twin.
        let twin = tempfile::tempdir().unwrap();
        git(twin.path(), &["init", "-q"]);
        write(twin.path(), ".gitattributes", "*.txt text");
        git(twin.path(), &["lfs", "track", "*.psd"]);
        git(twin.path(), &["lfs", "track", "my file.bin"]);
        assert_eq!(
            read(twin.path(), ".gitattributes"),
            read(&f.work, ".gitattributes")
        );
    }
    assert!(lfs::track(&f.work, "*.psd").is_err(), "already tracked");
    assert_eq!(
        lfs::status(&f.work).unwrap().patterns,
        ["*.psd", "my[[:space:]]file.bin"]
    );

    let untracked = lfs::untrack(&f.work, "*.psd").unwrap();
    assert_eq!(untracked.operation.action, lfs::ACTION_UNTRACK);
    assert_eq!(
        read(&f.work, ".gitattributes"),
        "*.txt text\nmy[[:space:]]file.bin filter=lfs diff=lfs merge=lfs -text\n"
    );

    // Each is an operation with undo: back, step by step, to the bytes before.
    let w = writer();
    w.undo_operation(&f.work, &untracked.operation.id).unwrap();
    assert_eq!(
        read(&f.work, ".gitattributes"),
        format!("{tracked}my[[:space:]]file.bin filter=lfs diff=lfs merge=lfs -text\n")
    );
    w.undo_operation(&f.work, &spaced.operation.id).unwrap();
    assert_eq!(read(&f.work, ".gitattributes"), tracked);
    w.undo_operation(&f.work, &done.operation.id).unwrap();
    assert_eq!(
        std::fs::read(f.work.join(".gitattributes")).unwrap(),
        before
    );

    // Tracking in a repository without `.gitattributes`: undo removes the file again.
    std::fs::remove_file(f.work.join(".gitattributes")).unwrap();
    let fresh = lfs::track(&f.work, "*.zip").unwrap();
    assert_eq!(
        read(&f.work, ".gitattributes"),
        "*.zip filter=lfs diff=lfs merge=lfs -text\n"
    );
    w.undo_operation(&f.work, &fresh.operation.id).unwrap();
    assert!(!f.work.join(".gitattributes").exists());
}
