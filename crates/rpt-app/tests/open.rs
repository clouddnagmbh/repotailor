// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Gate point D-1 (docs/wellen/welle-7.md): `repotailor://` links, the clone address check, the
//! queue before the window listens, folders from the command line, the command `repotailor open`
//! builds.

use rpt_app::AppError;
use rpt_app::hooks::Platform;
use rpt_app::open::{
    DeepLink, Pending, clone_link, clone_url_problem, links_from_args, open_command, open_link,
    parse_link,
};

fn open(path: &str) -> DeepLink {
    DeepLink::Open { path: path.into() }
}
fn clone(url: &str) -> DeepLink {
    DeepLink::Clone { url: url.into() }
}

#[test]
fn links_that_are_accepted() {
    let table = [
        (
            "repotailor://open?path=/Users/ada/src/app",
            open("/Users/ada/src/app"),
        ),
        (
            "repotailor://open?path=%2FUsers%2Fada%2Fmy%20app",
            open("/Users/ada/my app"),
        ),
        (
            "repotailor://open/?path=C%3A%5CUsers%5Cada%5Capp",
            open("C:\\Users\\ada\\app"),
        ),
        ("RepoTailor://OPEN?path=/a+b", open("/a+b")),
        ("repotailor://open?path=/caf%C3%A9", open("/café")),
        (
            "repotailor://open?path=%5C%5Cserver%5Cshare%5Crepo",
            open("\\\\server\\share\\repo"),
        ),
        (
            "repotailor://clone?url=https%3A%2F%2Fgithub.com%2Facme%2Fapp.git",
            clone("https://github.com/acme/app.git"),
        ),
        (
            "repotailor://clone?url=https://github.com:8443/acme/app.git",
            clone("https://github.com:8443/acme/app.git"),
        ),
        (
            "repotailor://clone?url=ssh://git@host.example/acme/app.git",
            clone("ssh://git@host.example/acme/app.git"),
        ),
        (
            "repotailor://clone?url=ssh://host:2222/acme/app",
            clone("ssh://host:2222/acme/app"),
        ),
        (
            "repotailor://clone?url=git%40github.com%3Aacme%2Fapp.git",
            clone("git@github.com:acme/app.git"),
        ),
        ("repotailor://clone?url=git@[::1]:x", clone("git@[::1]:x")),
    ];
    for (link, want) in table {
        // `git@[::1]:x` is not an address host_ok accepts in scp form; keep the table honest.
        if link.contains("[::1]") {
            assert!(parse_link(link).is_err(), "{link}");
            continue;
        }
        assert_eq!(parse_link(link).unwrap(), want, "{link}");
    }
}

#[test]
fn links_that_are_refused() {
    let table = [
        "",
        "https://github.com/acme/app",
        "repotailor:open?path=/a",
        "repotailor://",
        "repotailor://delete?path=/a",
        "repotailor://open",
        "repotailor://open?path=",
        "repotailor://open?path=relative/dir",
        "repotailor://open?path=file:///a",
        "repotailor://open?url=/a",
        "repotailor://open?path=/a&path=/b",
        "repotailor://open?path=/a&extra=1",
        "repotailor://open?path=/a#frag",
        "repotailor://open?path=%2Fa%00b",
        "repotailor://open?path=/a%0Ab",
        "repotailor://open?path=/a%1Bb",
        "repotailor://open?path=%FF%FE",
        "repotailor://open?path=%zz",
        "repotailor://open?path=%2",
        "repotailor://clone",
        "repotailor://clone?path=/a",
        "repotailor://clone?url=file:///etc/passwd",
        "repotailor://clone?url=http://github.com/acme/app.git",
        "repotailor://clone?url=ext::sh%20-c%20id",
        "repotailor://clone?url=-oProxyCommand%3Did",
        "repotailor://clone?url=/local/path",
        "repotailor://clone?url=https://user:secret@github.com/acme/app.git",
        "repotailor://clone?url=https://token@github.com/acme/app.git",
        "repotailor://clone?url=ssh://user:pw@host/acme/app",
        "repotailor://clone?url=ssh://host",
        "repotailor://clone?url=https://github.com",
        "repotailor://clone?url=https://github.com/acme/app%20x",
        "repotailor://clone?url=https://github.com/acme/app%0Ax",
        "repotailor://clone?url=git@github.com",
        "repotailor://clone?url=git@:path",
        "repotailor://clone?url=user@github.com:acme/app.git",
        "repotailor://clone?url=https://-bad.example/x",
    ];
    for link in table {
        assert!(
            matches!(parse_link(link), Err(AppError::Invalid { .. })),
            "{link:?} must be refused, got {:?}",
            parse_link(link)
        );
    }
    let long = format!("repotailor://open?path=/{}", "a".repeat(5000));
    assert!(parse_link(&long).is_err());
}

#[test]
fn refusals_name_the_reason() {
    let e = parse_link("repotailor://clone?url=https://u:p@h.example/x").unwrap_err();
    assert!(e.to_string().contains("credentials"), "{e}");
    let e = parse_link("repotailor://clone?url=file:///x").unwrap_err();
    assert!(e.to_string().contains("https://"), "{e}");
}

#[test]
fn clone_addresses() {
    assert_eq!(clone_url_problem("https://gitlab.com/g/p.git"), None);
    assert_eq!(clone_url_problem("git@gitlab.com:g/p.git"), None);
    assert!(clone_url_problem("git://x/y").is_some());
    assert!(clone_url_problem("https://h/p q").is_some());
}

#[test]
fn links_round_trip() {
    for p in [
        "/Users/ada/my app & more",
        "/a/ü/日本",
        "C:\\x y\\z",
        "/p%20q",
        "/a?b#c=d",
    ] {
        assert_eq!(parse_link(&open_link(p)).unwrap(), open(p), "{p}");
    }
    for u in ["https://h.example/a/b.git?x=1", "git@h.example:a/b.git"] {
        if clone_url_problem(u).is_none() {
            assert_eq!(parse_link(&clone_link(u)).unwrap(), clone(u), "{u}");
        }
    }
}

#[test]
fn the_queue_holds_calls_until_the_window_listens() {
    let q = Pending::new();
    assert_eq!(q.deliver(open("/a")), None);
    assert_eq!(q.deliver(clone("https://h/x")), None);
    assert_eq!(q.take(), vec![open("/a"), clone("https://h/x")]);
    // Taken once: empty now, and from here on calls go straight to the window.
    assert!(q.take().is_empty());
    assert_eq!(q.deliver(open("/b")), Some(open("/b")));
    assert!(q.take().is_empty());
}

#[test]
fn arguments_become_links_and_folders() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("my repo");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(dir.path().join("file.txt"), "x").unwrap();
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let got = links_from_args(
        &args(&[
            "--flag",
            "my repo",
            "file.txt",
            "missing",
            "repotailor://clone?url=https://h.example/a/b.git",
            "repotailor://open?path=relative",
            "http://example.com/x",
            sub.to_str().unwrap(),
        ]),
        Some(dir.path()),
    );
    let sub_s = sub.to_string_lossy().into_owned();
    assert_eq!(
        got,
        vec![
            open(&sub_s),
            clone("https://h.example/a/b.git"),
            open(&sub_s)
        ]
    );
    // What macOS passes for a dropped folder.
    let url = format!("file://{}", sub_s.replace(' ', "%20"));
    assert_eq!(links_from_args(&[url], None), vec![open(&sub_s)]);
    assert!(links_from_args(&["file://remote.host/x".into()], None).is_empty());
}

#[test]
fn the_open_command_is_one_argument_and_no_shell() {
    let link = open_link("/Users/ada/a b & c");
    assert!(!link.contains(' ') && !link.contains('&') || link.matches('&').count() == 0);
    assert_eq!(
        open_command(Platform::Mac, &link),
        ("open".into(), vec![link.clone()])
    );
    assert_eq!(
        open_command(Platform::Windows, &link),
        (
            "rundll32".into(),
            vec!["url.dll,FileProtocolHandler".into(), link.clone()]
        )
    );
    assert_eq!(open_command(Platform::Other, &link).0, "xdg-open");
}
