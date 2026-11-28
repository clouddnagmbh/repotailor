// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1, gate points F-4 and F-5: push and pull against a remote on this machine, compared
//! with real `git`. Push: the plan names the commits, fast-forward only, a refused push says in
//! plain words to pull first, never force. Pull: fast-forward, merge commit, conflict; the
//! conflict views' calls (`conflict`, `resolve`) and the commit conclude the merge. Plus the
//! seams of strands D and E through their traits (fakes here): the profile's identity and the
//! signer reach the commit. Over SSH (after gate point A-1): the same push through an installed
//! connector whose server side is the installed `git` (what an SSH server runs after login).

mod sync_fixture;

use rpt_app::AppError;
use rpt_app::sync::Writer;
use sync_fixture::*;
use tk_git::NoCredentials;
use tk_git_types::actions::{GitAction, GitBlockReason};
use tk_git_types::ssh::{SshConnector, SshStream, SshTarget};
use tk_git_types::{GitError, GitPullResult, GitResolution};

#[test]
fn f4_push_is_fast_forward_only() {
    let f = fixture();
    let w = writer();
    write(&f.work, "a.txt", "one\n");
    w.commit(&f.work, "First", &["a.txt".into()]).unwrap();
    write(&f.work, "a.txt", "two\n");
    let second = w.commit(&f.work, "Second", &["a.txt".into()]).unwrap();

    let plan = w.plan(&f.work, &GitAction::Push).unwrap();
    assert!(plan.blocked.is_none(), "{:?}", plan.blocked);
    assert!(plan.network && plan.undoable);
    assert!(
        plan.steps[0].contains("2 commits") && plan.steps[0].contains("origin/main"),
        "{:?}",
        plan.steps
    );
    assert_eq!(plan.refs[0].name, "refs/remotes/origin/main");
    assert_eq!(plan.refs[0].after.as_deref(), Some(second.oid.as_str()));
    // main is protected: the plan says what that means for its undo.
    assert!(
        plan.warnings.iter().any(|w| w.contains("protected")),
        "{:?}",
        plan.warnings
    );

    w.push(&f.work).unwrap();
    assert_eq!(f.remote_ref("main").as_deref(), Some(second.oid.as_str()));
    assert_eq!(git(&f.work, &["rev-parse", "origin/main"]), second.oid);

    // Someone else pushes; ours is behind and ahead: refused, in plain words, nothing forced.
    let theirs = f.they_push("b.txt", "bob\n", "Bob's");
    write(&f.work, "a.txt", "three\n");
    w.commit(&f.work, "Third", &["a.txt".into()]).unwrap();
    let e = w.push(&f.work).unwrap_err();
    assert!(
        matches!(&e, AppError::Git { message } if message.contains("Pull first")),
        "{e:?}"
    );
    assert_eq!(f.remote_ref("main").as_deref(), Some(theirs.as_str()));
    // After a fetch the plan knows before anything is sent.
    w.apply(&f.work, &GitAction::Fetch { remote: None })
        .unwrap();
    let plan = w.plan(&f.work, &GitAction::Push).unwrap();
    let b = plan.blocked.unwrap();
    assert_eq!(b.reason, GitBlockReason::Diverged);
    assert!(w.apply(&f.work, &GitAction::Push).is_err());
    assert_eq!(f.remote_ref("main").as_deref(), Some(theirs.as_str()));
}

/// Runs the requested service (`git-receive-pack '/path'`) with the installed `git` and hands
/// back its streams; the URL path is the path on this machine.
struct LocalGit;

impl SshConnector for LocalGit {
    fn exec(&self, _target: &SshTarget, command: &str) -> Result<SshStream, GitError> {
        let (service, quoted) = command.split_once(' ').unwrap();
        let path = quoted.trim_matches('\'').replace(r"'\''", "'");
        let mut child = std::process::Command::new("git")
            .arg(service.strip_prefix("git-").unwrap())
            .arg(path)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| GitError::Failed(e.to_string()))?;
        Ok(SshStream {
            reader: Box::new(child.stdout.take().unwrap()),
            writer: Box::new(child.stdin.take().unwrap()),
        })
    }
}

#[test]
fn f4_push_over_ssh_is_fast_forward_only_and_undone_with_a_lease() {
    let f = fixture();
    let url = format!("ssh://git@example.test{}", f.remote.display());
    git(&f.work, &["remote", "set-url", "origin", &url]);
    let work = f.work.clone();
    rpt_app::ssh::install_connector(move |wt| {
        (wt == work).then(|| std::sync::Arc::new(LocalGit) as std::sync::Arc<dyn SshConnector>)
    });
    let w = writer();
    let before = f.remote_ref("main");
    write(&f.work, "a.txt", "one\n");
    let first = w.commit(&f.work, "First", &["a.txt".into()]).unwrap();
    let plan = w.plan(&f.work, &GitAction::Push).unwrap();
    assert!(plan.blocked.is_none() && plan.network, "{:?}", plan.blocked);
    assert!(plan.steps[0].contains("1 commit"), "{:?}", plan.steps);
    let pushed = w.push(&f.work).unwrap();
    assert_eq!(f.remote_ref("main").as_deref(), Some(first.oid.as_str()));
    assert_eq!(git(&f.work, &["rev-parse", "origin/main"]), first.oid);

    // Undo goes back over SSH with a lease (main is protected: allowed for this repository).
    git(&f.work, &["config", "repotailor.undoProtectedPush", "true"]);
    w.undo(&f.work, &pushed.undo.unwrap().id).unwrap();
    assert_eq!(f.remote_ref("main"), before);

    // Someone else pushes; ours is refused in plain words, nothing forced.
    let theirs = f.they_push("b.txt", "bob\n", "Bob's");
    let e = w.push(&f.work).unwrap_err();
    assert!(
        matches!(&e, AppError::Git { message } if message.contains("Pull first")),
        "{e:?}"
    );
    assert_eq!(f.remote_ref("main").as_deref(), Some(theirs.as_str()));
}

#[test]
fn push_publishes_a_branch_without_upstream() {
    let f = fixture();
    let w = writer();
    w.create_branch(&f.work, "feature/x", true).unwrap();
    write(&f.work, "x.txt", "x\n");
    let c = w.commit(&f.work, "X", &["x.txt".into()]).unwrap();
    let r = w.push(&f.work).unwrap();
    assert!(r.undo.is_some(), "publish is undoable");
    assert_eq!(f.remote_ref("feature/x").as_deref(), Some(c.oid.as_str()));
    assert_eq!(
        git(
            &f.work,
            &["rev-parse", "--abbrev-ref", "feature/x@{upstream}"]
        ),
        "origin/feature/x"
    );
}

#[test]
fn f5_pull_fast_forward_merge_conflict() {
    let f = fixture();
    let w = writer();
    // Fast-forward.
    let theirs = f.they_push("b.txt", "bob\n", "Bob's");
    assert_eq!(
        w.pull(&f.work).unwrap(),
        GitPullResult::FastForward { commits: 1 }
    );
    assert_eq!(f.head(), theirs);
    assert_eq!(read(&f.work, "b.txt"), "bob\n");
    assert_eq!(w.pull(&f.work).unwrap(), GitPullResult::UpToDate);

    // A merge commit: different files on both sides.
    let theirs = f.they_push("c.txt", "c\n", "Bob's second");
    write(&f.work, "d.txt", "d\n");
    let ours = w.commit(&f.work, "Ada's", &["d.txt".into()]).unwrap();
    let merged = w.pull(&f.work).unwrap();
    assert!(matches!(merged, GitPullResult::Merged { .. }), "{merged:?}");
    assert_eq!(
        git(&f.work, &["log", "-1", "--format=%P"]),
        format!("{} {theirs}", ours.oid)
    );
    assert_eq!(git(&f.work, &["status", "--porcelain"]), "");

    // A conflict: the same line on both sides.
    w.push(&f.work).unwrap();
    f.they_push(
        "README.md",
        "# App\n\nline one\nBOB\nline three\n",
        "Bob edits",
    );
    write(&f.work, "README.md", "# App\n\nline one\nADA\nline three\n");
    w.commit(&f.work, "Ada edits", &["README.md".into()])
        .unwrap();
    let r = w.pull(&f.work).unwrap();
    let GitPullResult::Conflicts { paths } = r else {
        panic!("{r:?}")
    };
    assert_eq!(paths, ["README.md"]);
    assert!(f.work.join(".git/MERGE_HEAD").exists());
    assert!(git(&f.work, &["status", "--porcelain"]).contains("UU README.md"));
    // What the conflict view shows, then a side, then the commit that ends the merge.
    let c = w.conflict(&f.work, "README.md").unwrap();
    assert!(c.ours.as_deref().unwrap().contains("ADA"));
    assert!(c.theirs.as_deref().unwrap().contains("BOB"));
    assert!(c.base.as_deref().unwrap().contains("line two"));
    // Committing before the conflict is resolved is refused.
    let blocked = w
        .plan(
            &f.work,
            &GitAction::Commit {
                message: "Merge".into(),
                paths: vec![],
                staged: false,
            },
        )
        .unwrap();
    assert_eq!(blocked.blocked.unwrap().reason, GitBlockReason::InProgress);
    w.resolve(&f.work, "README.md", GitResolution::Theirs)
        .unwrap();
    let done = w
        .commit(&f.work, "Merge origin/main", &["README.md".into()])
        .unwrap();
    assert_eq!(done.summary, "Merge origin/main");
    assert!(!f.work.join(".git/MERGE_HEAD").exists());
    assert_eq!(
        git(&f.work, &["log", "-1", "--format=%P"])
            .split(' ')
            .count(),
        2
    );
    assert_eq!(
        read(&f.work, "README.md"),
        "# App\n\nline one\nBOB\nline three\n"
    );
    assert_eq!(git(&f.work, &["status", "--porcelain"]), "");
}

#[test]
fn the_profile_identity_and_the_signer_reach_the_commit_through_their_traits() {
    let f = fixture();
    let profiles = FakeProfiles(Some(profile("Profile Ada", "ada@work.example")));
    let signer = FakeSigner {
        asked: Default::default(),
    };
    let w = Writer {
        profiles: Some(&profiles),
        committed: None,
        signer: Some(&signer),
        credentials: &NoCredentials,
        identity: None,
        unsaved: false,
    };
    let config = read(&f.work, ".git/config");
    write(&f.work, "a.txt", "a\n");
    w.commit(&f.work, "Signed", &["a.txt".into()]).unwrap();
    assert_eq!(
        git(&f.work, &["log", "-1", "--format=%an <%ae>|%cn <%ce>"]),
        "Profile Ada <ada@work.example>|Profile Ada <ada@work.example>"
    );
    assert!(
        git(&f.work, &["cat-file", "commit", "HEAD"])
            .contains("gpgsig -----BEGIN SSH SIGNATURE-----")
    );
    assert_eq!(
        signer.asked.lock().unwrap().as_slice(),
        [Some("ada@work.example".to_owned())]
    );
    // The Git configuration is not written.
    assert_eq!(read(&f.work, ".git/config"), config);
    // Without a profile: the Git configuration's identity (Ada), unsigned.
    write(&f.work, "a.txt", "b\n");
    writer()
        .commit(&f.work, "Plain", &["a.txt".into()])
        .unwrap();
    assert_eq!(git(&f.work, &["log", "-1", "--format=%an"]), "Ada");
}

#[test]
fn every_commit_ends_a_one_commit_profile_choice() {
    let f = fixture();
    let seen = std::sync::Mutex::new(Vec::new());
    let finish = |p: &std::path::Path| seen.lock().unwrap().push(p.to_path_buf());
    let w = Writer {
        committed: Some(&finish),
        ..writer()
    };
    write(&f.work, "a.txt", "a\n");
    w.commit(&f.work, "One", &["a.txt".into()]).unwrap();
    w.apply(
        &f.work,
        &GitAction::Amend {
            message: Some("One, better".into()),
            paths: vec![],
            staged: false,
        },
    )
    .unwrap();
    // A refused commit and other actions do not end it.
    assert!(w.commit(&f.work, "Nothing", &["a.txt".into()]).is_err());
    w.create_branch(&f.work, "x", false).unwrap();
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        [f.work.clone(), f.work.clone()]
    );
}
