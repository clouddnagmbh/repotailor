// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 1 gate points E-1 (resolution order), E-3 (the profile drives A and D through
//! `ProfileLookup`) and E-4 (`profiles.json` is safe).

use std::fs;
use std::path::{Path, PathBuf};

use rpt_app::profiles::{
    Profile, ProfileList, ProfileLookup, ProfileReason, ProfileRule, ProfileSigning, Profiles,
    ProfilesService, ResolveContext, choose, parse_remote,
};
use rpt_app::signing::SigningFormat;
use tk_git_types::GitIdentity;

fn profile(id: &str, rules: Vec<ProfileRule>) -> Profile {
    Profile {
        id: id.into(),
        name: id.into(),
        identity: GitIdentity {
            name: format!("{id} name"),
            email: format!("{id}@example.com"),
        },
        ssh_key: None,
        signing: None,
        rules,
        extensions: Default::default(),
    }
}

fn folder(p: &str) -> ProfileRule {
    ProfileRule::Folder { path: p.into() }
}

fn remote(host: &str, owner: Option<&str>) -> ProfileRule {
    ProfileRule::Remote {
        host: host.into(),
        owner: owner.map(Into::into),
    }
}

struct Case {
    name: &'static str,
    profiles: Vec<Profile>,
    default_id: Option<&'static str>,
    worktree: &'static str,
    remotes: Vec<&'static str>,
    chosen: Option<&'static str>,
    want: Option<(&'static str, ProfileReason)>,
}

fn case(name: &'static str) -> Case {
    Case {
        name,
        profiles: vec![],
        default_id: None,
        worktree: "/work/acme/app",
        remotes: vec![],
        chosen: None,
        want: None,
    }
}

#[test]
fn e1_resolution_order_table() {
    use ProfileReason::{Chosen, Default, Folder, Remote};
    let cases = vec![
        Case {
            want: None,
            ..case("nothing at all")
        },
        Case {
            profiles: vec![profile("w", vec![folder("/work")])],
            want: Some(("w", Folder)),
            ..case("folder rule")
        },
        Case {
            profiles: vec![profile("w", vec![folder("/work/acme")])],
            worktree: "/work/acme-other/app",
            want: None,
            ..case("folder rule does not match a sibling with the same prefix")
        },
        Case {
            profiles: vec![
                profile("w", vec![folder("/work")]),
                profile("a", vec![folder("/work/acme")]),
            ],
            want: Some(("a", Folder)),
            ..case("the longer folder wins")
        },
        Case {
            profiles: vec![
                profile("a", vec![folder("/work/acme")]),
                profile("w", vec![folder("/work")]),
            ],
            want: Some(("a", Folder)),
            ..case("the longer folder wins whatever the list order")
        },
        Case {
            profiles: vec![profile("g", vec![remote("github.com", None)])],
            remotes: vec!["https://github.com/acme/app.git"],
            want: Some(("g", Remote)),
            ..case("remote rule by host")
        },
        Case {
            profiles: vec![
                profile("g", vec![remote("github.com", None)]),
                profile("a", vec![remote("github.com", Some("acme"))]),
            ],
            remotes: vec!["git@github.com:acme/app.git"],
            want: Some(("a", Remote)),
            ..case("host with owner before host alone (scp-like URL)")
        },
        Case {
            profiles: vec![profile("a", vec![remote("github.com", Some("acme"))])],
            remotes: vec!["https://github.com/other/app.git"],
            want: None,
            ..case("owner must match")
        },
        Case {
            profiles: vec![profile("g", vec![remote("GitHub.com", Some("ACME"))])],
            remotes: vec!["ssh://git@github.com:22/acme/app"],
            want: Some(("g", Remote)),
            ..case("host and owner compare case-insensitively, port and user ignored")
        },
        Case {
            profiles: vec![
                profile("w", vec![folder("/work")]),
                profile("g", vec![remote("github.com", None)]),
            ],
            remotes: vec!["https://github.com/acme/app"],
            want: Some(("g", Remote)),
            ..case("remote before folder")
        },
        Case {
            profiles: vec![profile("w", vec![folder("/work")]), profile("d", vec![])],
            default_id: Some("d"),
            want: Some(("w", Folder)),
            ..case("folder before default")
        },
        Case {
            profiles: vec![profile("d", vec![])],
            default_id: Some("d"),
            want: Some(("d", Default)),
            ..case("default when no rule matches")
        },
        Case {
            profiles: vec![
                profile("w", vec![folder("/work")]),
                profile("g", vec![remote("github.com", None)]),
                profile("c", vec![]),
            ],
            remotes: vec!["https://github.com/acme/app"],
            chosen: Some("c"),
            want: Some(("c", Chosen)),
            ..case("the choice for the repository beats every rule")
        },
        Case {
            profiles: vec![profile("w", vec![folder("/work")])],
            chosen: Some("gone"),
            want: Some(("w", Folder)),
            ..case("a choice naming a deleted profile is skipped")
        },
        Case {
            profiles: vec![
                profile("x", vec![remote("gitlab.com", None)]),
                profile("y", vec![remote("github.com", None)]),
            ],
            remotes: vec!["https://gitlab.com/a/b", "https://github.com/a/b"],
            want: Some(("x", Remote)),
            ..case("equal specificity: the list order decides")
        },
        Case {
            profiles: vec![profile(
                "m",
                vec![remote("nowhere.example", None), folder("/work")],
            )],
            want: Some(("m", Folder)),
            ..case("a profile applies when any of its rules matches")
        },
        Case {
            profiles: vec![profile("w", vec![folder("/work")])],
            remotes: vec!["/srv/git/app.git", "C:\\repos\\app"],
            want: Some(("w", Folder)),
            ..case("local remote paths have no host and never match")
        },
    ];
    assert!(cases.len() >= 12);
    for c in cases {
        let list = ProfileList {
            profiles: c.profiles,
            default_id: c.default_id.map(Into::into),
        };
        let ctx = ResolveContext {
            worktree: PathBuf::from(c.worktree),
            home: None,
            remote_urls: c.remotes.iter().map(|s| s.to_string()).collect(),
            chosen: c.chosen.map(Into::into),
        };
        let got = choose(&list, &ctx);
        let got_pair = got.profile.as_ref().map(|p| (p.id.as_str(), got.reason));
        assert_eq!(got_pair, c.want, "case: {}", c.name);
        if c.want.is_none() {
            assert_eq!(got.reason, ProfileReason::None, "case: {}", c.name);
        }
    }
}

#[test]
fn e1_home_is_expanded_in_folder_rules() {
    let list = ProfileList {
        profiles: vec![profile("h", vec![folder("~/code/acme")])],
        default_id: None,
    };
    let ctx = ResolveContext {
        worktree: PathBuf::from("/home/ada/code/acme/app"),
        home: Some(PathBuf::from("/home/ada")),
        ..Default::default()
    };
    assert_eq!(choose(&list, &ctx).reason, ProfileReason::Folder);
}

#[test]
fn e1_remote_urls_are_parsed() {
    let t = |u| parse_remote(u);
    assert_eq!(
        t("https://user:pw@github.com/acme/app.git"),
        Some(("github.com".into(), Some("acme".into())))
    );
    assert_eq!(
        t("git@gitlab.com:group/sub/app.git"),
        Some(("gitlab.com".into(), Some("group".into())))
    );
    assert_eq!(
        t("https://example.com/app.git"),
        Some(("example.com".into(), None))
    );
    assert_eq!(
        t("ssh://git@[::1]:2222/o/r"),
        Some(("::1".into(), Some("o".into())))
    );
    assert_eq!(t("/srv/git/app.git"), None);
    assert_eq!(t("C:\\repos\\app"), None);
    assert_eq!(t("file:///srv/app.git"), None);
}

// ---- E-1 through the real service: a repository with a remote and a chosen profile ----

fn git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn e1_service_reads_remotes_and_the_choice_of_the_repository() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    git(
        &repo,
        &["remote", "add", "origin", "git@github.com:acme/app.git"],
    );
    let svc = Profiles::load(&dir.path().join("cfg"), None);
    svc.save(&profile("acme", vec![remote("github.com", Some("acme"))]))
        .unwrap();
    svc.save(&profile("mine", vec![])).unwrap();

    let r = svc.resolve(&repo).unwrap();
    assert_eq!(
        (r.profile.unwrap().id, r.reason),
        ("acme".into(), ProfileReason::Remote)
    );

    let r = svc.assign(&repo, Some("mine")).unwrap();
    assert_eq!(
        (r.profile.unwrap().id, r.reason),
        ("mine".into(), ProfileReason::Chosen)
    );
    assert_eq!(
        fs::read_to_string(repo.join(".git/repotailor/profile")).unwrap(),
        "mine\n"
    );

    let r = svc.assign(&repo, None).unwrap();
    assert_eq!(r.reason, ProfileReason::Remote);
    assert!(svc.assign(&repo, Some("nobody")).is_err());
}

// ---- E-3: strands A and D ask `ProfileLookup`, nothing else ----

/// What strand A does: the SSH key of the repository, by fingerprint.
fn ssh_key_for(lookup: &dyn ProfileLookup, worktree: &Path) -> Option<String> {
    lookup.resolve(worktree).ok()?.profile?.ssh_key
}

/// What strand D does: whether and with which key to sign.
fn signing_for(
    lookup: &dyn ProfileLookup,
    worktree: &Path,
) -> Option<(SigningFormat, String, bool)> {
    let s = lookup.resolve(worktree).ok()?.profile?.signing?;
    Some((s.format, s.key, s.sign_commits))
}

#[test]
fn e3_the_profile_drives_the_ssh_key_and_the_signature() {
    let dir = tempfile::tempdir().unwrap();
    let work = dir.path().join("work");
    let private = dir.path().join("private");
    fs::create_dir_all(&work).unwrap();
    fs::create_dir_all(&private).unwrap();
    let svc = Profiles::load(&dir.path().join("cfg"), None);
    let mut w = profile("work", vec![folder(work.to_str().unwrap())]);
    w.ssh_key = Some("SHA256:work".into());
    w.signing = Some(ProfileSigning {
        format: SigningFormat::Ssh,
        key: "SHA256:work".into(),
        sign_commits: true,
    });
    svc.save(&w).unwrap();
    let mut p = profile("private", vec![folder(private.to_str().unwrap())]);
    p.ssh_key = Some("SHA256:private".into());
    svc.save(&p).unwrap();

    assert_eq!(ssh_key_for(&svc, &work).as_deref(), Some("SHA256:work"));
    assert_eq!(
        ssh_key_for(&svc, &private).as_deref(),
        Some("SHA256:private")
    );
    assert_eq!(
        signing_for(&svc, &work),
        Some((SigningFormat::Ssh, "SHA256:work".into(), true))
    );
    assert_eq!(signing_for(&svc, &private), None);
    assert_eq!(ssh_key_for(&svc, dir.path()), None);
}

// ---- E-4: the file ----

fn file_of(dir: &Path) -> PathBuf {
    dir.join("profiles.json")
}

#[test]
fn e4_file_is_versioned_atomic_and_keeps_the_previous_version() {
    let dir = tempfile::tempdir().unwrap();
    let svc = Profiles::load(dir.path(), None);
    assert!(svc.list().unwrap().profiles.is_empty());
    svc.save(&profile("a", vec![])).unwrap();
    let first = fs::read_to_string(file_of(dir.path())).unwrap();
    assert!(first.contains("\"version\": 1"));
    assert!(
        !dir.path().join("profiles.json.bak").exists(),
        "nothing to keep yet"
    );
    svc.save(&profile("b", vec![])).unwrap();
    assert_eq!(
        fs::read_to_string(dir.path().join("profiles.json.bak")).unwrap(),
        first
    );
    assert!(!dir.path().join("profiles.json.tmp").exists());
    // A restart sees what was written.
    let again = Profiles::load(dir.path(), None);
    assert_eq!(again.list().unwrap().profiles.len(), 2);
    again.set_default(Some("b")).unwrap();
    assert_eq!(
        Profiles::load(dir.path(), None)
            .list()
            .unwrap()
            .default_id
            .as_deref(),
        Some("b")
    );
    let after = again.delete("b").unwrap();
    assert_eq!(after.default_id, None, "deleting the default clears it");
}

#[test]
fn e4_a_damaged_or_newer_file_is_never_overwritten() {
    for bad in ["{ not json", "{\"version\": 2, \"profiles\": []}"] {
        let dir = tempfile::tempdir().unwrap();
        fs::write(file_of(dir.path()), bad).unwrap();
        let svc = Profiles::load(dir.path(), None);
        assert!(svc.problem().is_some());
        assert!(svc.list().is_err());
        assert!(svc.save(&profile("a", vec![])).is_err());
        assert!(svc.delete("a").is_err());
        assert!(svc.set_default(None).is_err());
        assert_eq!(fs::read_to_string(file_of(dir.path())).unwrap(), bad);
        assert!(!dir.path().join("profiles.json.bak").exists());
    }
}

#[test]
fn e4_the_file_holds_no_secrets_and_bad_input_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let svc = Profiles::load(dir.path(), None);
    let mut p = profile("a", vec![folder("~/x")]);
    p.ssh_key = Some("SHA256:abc".into());
    p.signing = Some(ProfileSigning {
        format: SigningFormat::Gpg,
        key: "ABCD1234".into(),
        sign_commits: false,
    });
    svc.save(&p).unwrap();
    let text = fs::read_to_string(file_of(dir.path())).unwrap();
    for word in ["passphrase", "password", "PRIVATE KEY", "token"] {
        assert!(!text.contains(word), "{word}");
    }
    let mut bad = profile("b", vec![]);
    bad.identity.email = "a<b>@x".into();
    assert!(svc.save(&bad).is_err());
    assert!(svc.save(&profile("c", vec![folder(" ")])).is_err());
    assert!(svc.set_default(Some("nobody")).is_err());
    assert_eq!(svc.list().unwrap().profiles.len(), 1);
}

#[test]
fn e6_commit_as_another_profile_once_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    let svc = Profiles::load(&dir.path().join("cfg"), None);
    svc.save(&profile("a", vec![])).unwrap();
    svc.save(&profile("b", vec![])).unwrap();
    svc.set_default(Some("a")).unwrap();

    let r = svc.assign_once(&repo, Some("b")).unwrap();
    assert_eq!(
        (r.profile.unwrap().id, r.reason),
        ("b".into(), ProfileReason::Chosen)
    );
    assert!(
        !repo.join(".git/repotailor").exists(),
        "nothing is written for one commit"
    );
    svc.finish_commit(&repo);
    let r = svc.resolve(&repo).unwrap();
    assert_eq!(
        (r.profile.unwrap().id, r.reason),
        ("a".into(), ProfileReason::Default)
    );
    assert!(svc.assign_once(&repo, Some("nobody")).is_err());
}

// ---- wave 6, W6-5: data of add-ons survive byte for byte --------------------------------------

fn extensions() -> std::collections::BTreeMap<String, serde_json::Value> {
    serde_json::from_str(
        r#"{
          "assistant": { "limits": [1, 2.5, 1e-7, 9007199254740993], "name": "Zoë ☃", "off": null },
          "x-1": ["a", { "b": [true, false] }],
          "zeta": "last"
        }"#,
    )
    .unwrap()
}

#[test]
fn w6_5_extensions_survive_load_change_and_save_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let svc = Profiles::load(dir.path(), None);
    let mut p = profile("a", vec![folder("~/x")]);
    p.extensions = extensions();
    svc.save(&p).unwrap();
    svc.save(&profile("b", vec![])).unwrap();

    let first = fs::read_to_string(file_of(dir.path())).unwrap();
    let block = |text: &str| -> String {
        let v: serde_json::Value = serde_json::from_str(text).unwrap();
        serde_json::to_string_pretty(&v["profiles"][0]["extensions"]).unwrap()
    };
    let wanted = block(&first);
    assert!(wanted.contains("Zoë"), "{wanted}");
    assert!(wanted.contains("9007199254740993"), "{wanted}");
    // A profile without data writes no key at all.
    let v: serde_json::Value = serde_json::from_str(&first).unwrap();
    assert!(v["profiles"][1].get("extensions").is_none());

    // Load again and write without a change: the file is the same bytes.
    let again = Profiles::load(dir.path(), None);
    assert_eq!(again.list().unwrap().profiles[0].extensions, extensions());
    again.set_default(None).unwrap();
    assert_eq!(fs::read_to_string(file_of(dir.path())).unwrap(), first);

    // Change the profile (another field, as the settings page does) and the data stays.
    let mut changed = again.list().unwrap().profiles[0].clone();
    changed.name = "Renamed".into();
    changed.identity.email = "new@example.com".into();
    changed.rules.clear();
    again.save(&changed).unwrap();
    // Change another profile and the default.
    again.set_default(Some("b")).unwrap();
    let mut b = again.list().unwrap().profiles[1].clone();
    b.name = "Bee".into();
    again.save(&b).unwrap();

    let last = fs::read_to_string(file_of(dir.path())).unwrap();
    assert_eq!(block(&last), wanted, "the data is byte for byte the same");
    let reloaded = Profiles::load(dir.path(), None).list().unwrap();
    assert_eq!(reloaded.profiles[0].name, "Renamed");
    assert_eq!(reloaded.profiles[0].extensions, extensions());
}

#[test]
fn w6_5_extension_keys_are_lowercase_words_and_values_are_not_checked() {
    let dir = tempfile::tempdir().unwrap();
    let svc = Profiles::load(dir.path(), None);
    for key in ["", "Upper", "with space", "under_score", "dot.ted", "ä"] {
        let mut p = profile("a", vec![]);
        p.extensions.insert(key.into(), serde_json::json!(1));
        assert!(svc.save(&p).is_err(), "`{key}` is refused");
    }
    assert!(svc.list().unwrap().profiles.is_empty());
    // Whatever the value is, the core keeps it.
    let mut p = profile("a", vec![]);
    p.extensions
        .insert("any-1".into(), serde_json::json!({"deep": [[[]]]}));
    svc.save(&p).unwrap();
    assert_eq!(
        svc.list().unwrap().profiles[0].extensions["any-1"],
        serde_json::json!({"deep": [[[]]]})
    );
    // A file from an add-on-aware version with data loads in full.
    let text = r#"{"version":1,"profiles":[{"id":"z","name":"Z","identity":{"name":"Z","email":"z@x"},"rules":[],"extensions":{"k":{"a":1}}}]}"#;
    fs::write(file_of(dir.path()), text).unwrap();
    let loaded = Profiles::load(dir.path(), None).list().unwrap();
    assert_eq!(
        loaded.profiles[0].extensions["k"],
        serde_json::json!({"a": 1})
    );
}
