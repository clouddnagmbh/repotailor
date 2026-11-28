// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! G-2: the plugin API v1 on the host: manifest checks, differ and merger calls, and the
//! fallbacks when a plugin crashes, runs out of fuel or answers garbage.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use rpt_plugin_sdk::StructureChange;
use rpt_plugins::{DiffOutcome, Registry};
use tk_git_types::GroupFiles;
use tk_plugin_host::Limits;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rpt-plugins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn dist(name: &str) -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../plugins/dist")
            .join(name),
    )
    .unwrap()
}

fn escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            0x20..=0x7e if b != b'"' && b != b'\\' => (b as char).to_string(),
            _ => format!("\\{b:02x}"),
        })
        .collect()
}

/// A plugin whose `rpt_call` does what `body` says; `reply` is the bytes it answers with.
fn wat_plugin(manifest: serde_json::Value, body: &str, reply: &str) -> Vec<u8> {
    let call = match body {
        "reply" => format!(
            "(i64.or (i64.shl (i64.const 8192) (i64.const 32)) (i64.const {}))",
            reply.len()
        ),
        "trap" => "unreachable".to_owned(),
        "loop" => "(loop $l (br $l)) (i64.const 0)".to_owned(),
        other => panic!("{other}"),
    };
    wat::parse_str(format!(
        r#"(module
  (memory (export "memory") 4)
  (data (i32.const 8192) "{reply}")
  (global $bump (mut i32) (i32.const 65536))
  (func (export "rpt_alloc") (param $len i32) (result i32) (local $p i32)
    (local.set $p (global.get $bump)) (global.set $bump (i32.add (global.get $bump) (local.get $len))) (local.get $p))
  (func (export "rpt_dealloc") (param i32 i32))
  (func (export "rpt_call") (param i32 i32) (result i64) {call})
  (@custom "rpt-plugin" "{manifest}"))"#,
        reply = escape(reply),
        manifest = escape(&manifest.to_string()),
    ))
    .unwrap()
}

fn manifest(id: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id, "name": id, "version": "1.0.0", "api": 1,
        "contributes": {
            "differ": [{"id": "d", "title": "D", "patterns": ["*.dat"]}],
            "merger": [{"id": "m", "title": "M", "patterns": ["*.dat"]}]
        }
    })
}

fn registry(name: &str, bundled: Vec<Vec<u8>>) -> (Arc<Registry>, PathBuf) {
    let root = temp(name);
    let r = Registry::open(root.join("plugins"), root.join("plugins.json"), bundled)
        .unwrap()
        .with_limits(Limits {
            fuel: 50_000_000,
            memory: 64 * 1024 * 1024,
        });
    (r, root)
}

#[test]
fn the_manifest_is_checked_before_a_plugin_is_installed() {
    let (r, root) = registry("manifest", vec![]);
    let bad = |m: serde_json::Value| {
        r.install(&wat_plugin(m, "trap", ""))
            .unwrap_err()
            .to_string()
    };
    let mut network = manifest("net");
    network["permissions"] = serde_json::json!({"network": ["example.com"]});
    assert!(bad(network).contains("cannot ask for network"));
    let mut newer = manifest("new");
    newer["api"] = serde_json::json!(2);
    assert!(bad(newer).contains("API version 2"));
    assert!(bad(manifest("Bad Id")).contains("invalid id"));
    let mut empty = manifest("e");
    empty["contributes"]["differ"][0]["patterns"] = serde_json::json!([]);
    assert!(bad(empty).contains("no id or no patterns"));
    assert!(r.install(b"not wasm").is_err());
    assert!(r.entries().is_empty());
    // A module for another host (a RequestTailor plugin) has no rpt-plugin section.
    let rt = wat::parse_str(r#"(module (@custom "rt-plugin" "{}"))"#).unwrap();
    assert!(
        r.install(&rt)
            .unwrap_err()
            .to_string()
            .contains("no rpt-plugin section")
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_differ_answers_with_nodes_or_the_line_diff_takes_over() {
    let nodes = r#"{"ok":{"nodes":[{"change":"added","label":"x","address":"/x"}]}}"#;
    let (r, root) = registry("diff", vec![]);
    r.install(&wat_plugin(manifest("good"), "reply", nodes))
        .unwrap();
    let d = r.differs("/some/file.dat");
    assert_eq!(d.len(), 1);
    assert!(r.differs("/some/file.txt").is_empty());
    match r.diff("good", "d", "/f.dat", None, Some("x")) {
        DiffOutcome::Nodes { nodes, .. } => assert_eq!(nodes[0].change, StructureChange::Added),
        other => panic!("{other:?}"),
    }
    for (id, body, reply, expect) in [
        ("crash", "trap", "", "trapped"),
        ("hang", "loop", "", "fuel"),
        ("junk", "reply", "not json at all", "not a reply"),
        (
            "refuses",
            "reply",
            r#"{"error":"cannot read this file"}"#,
            "cannot read this file",
        ),
        ("empty", "reply", "{}", "answered nothing"),
    ] {
        r.install(&wat_plugin(manifest(id), body, reply)).unwrap();
        match r.diff(id, "d", "/f.dat", Some("a"), Some("b")) {
            DiffOutcome::Fallback { reason, .. } => {
                assert!(reason.contains(expect), "{id}: {reason}")
            }
            other => panic!("{id}: {other:?}"),
        }
    }
    assert!(
        !r.take_notices().is_empty(),
        "a failed plugin leaves a hint"
    );
    // A plugin that is off, unknown or has no such differ falls back as well.
    r.set_enabled("good", false).unwrap();
    assert!(matches!(
        r.diff("good", "d", "/f.dat", None, None),
        DiffOutcome::Fallback { .. }
    ));
    assert!(r.differs("/f.dat").iter().all(|d| d.plugin != "good"));
    assert!(matches!(
        r.diff("nope", "d", "/f.dat", None, None),
        DiffOutcome::Fallback { .. }
    ));
    assert!(matches!(
        r.diff("crash", "zz", "/f.dat", None, None),
        DiffOutcome::Fallback { .. }
    ));
    let _ = std::fs::remove_dir_all(root);
}

fn files(items: &[(&str, &str)]) -> GroupFiles {
    items
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.as_bytes().to_vec()))
        .collect()
}

#[test]
fn a_merger_claims_its_files_and_falls_back_to_git_when_it_fails() {
    let (r, root) = registry("merge", vec![]);
    let reply = r#"{"ok":{"merged":"MERGED\n"}}"#;
    r.install(&wat_plugin(manifest("m1"), "reply", reply))
        .unwrap();
    let merger = r.file_merger();
    assert_eq!(
        merger.groups(&["a/b.txt", "c/d.dat"]),
        ["".to_owned()].into()
    );
    assert!(merger.groups(&["a/b.txt"]).is_empty());
    assert!(merger.claims("deep/x.dat") && !merger.claims("deep/x.txt"));

    let (base, ours, theirs) = (
        files(&[("x.dat", "1")]),
        files(&[("x.dat", "2")]),
        files(&[("x.dat", "3")]),
    );
    let m = merger.merge(&base, &ours, &theirs).unwrap();
    assert_eq!(m.files["x.dat"], b"MERGED\n");
    assert!(m.conflicts.is_empty() && m.whole_file.is_empty());

    // One side unchanged: no plugin call, the other side wins; a deleted side is Git's.
    let m = merger.merge(&base, &base, &theirs).unwrap();
    assert_eq!(m.files["x.dat"], b"3");
    let m = merger.merge(&base, &ours, &files(&[])).unwrap();
    assert!(m.whole_file.contains("x.dat") && !m.paths.contains("x.dat"));
    let m = merger
        .merge(
            &base,
            &files(&[("x.dat", "\u{0}")]),
            &files(&[("x.dat", "3")]),
        )
        .unwrap();
    assert!(m.files.contains_key("x.dat"), "NUL is still text");
    let binary: GroupFiles = BTreeMap::from([("x.dat".to_owned(), vec![0xff, 0xfe])]);
    let m = merger.merge(&base, &binary, &theirs).unwrap();
    assert!(m.whole_file.contains("x.dat"), "not UTF-8: Git decides");

    // Conflicts the plugin reports reach the index; a crash or fuel end leaves the file to Git.
    let with = |id: &str, body: &str, reply: &str| {
        let (r2, root2) = registry(id, vec![]);
        r2.install(&wat_plugin(manifest(id), body, reply)).unwrap();
        let m = r2.file_merger().merge(&base, &ours, &theirs).unwrap();
        let notices = r2.take_notices();
        let _ = std::fs::remove_dir_all(root2);
        (m, notices)
    };
    let (m, _) = with(
        "c1",
        "reply",
        r#"{"ok":{"merged":"ours\n","conflicts":["left-pad"],"hint":"regenerate"}}"#,
    );
    assert_eq!(m.conflicts["x.dat"], ["left-pad"]);
    for (id, body) in [("c2", "trap"), ("c3", "loop")] {
        let (m, notices) = with(id, body, "");
        assert!(m.whole_file.contains("x.dat"), "{id}");
        assert!(notices[0].contains("merged line by line"), "{notices:?}");
    }
    let (m, _) = with("c4", "reply", r#"{"ok":{"merged":null}}"#);
    assert!(m.whole_file.contains("x.dat"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn bundled_plugins_are_on_by_default_and_the_real_ones_work() {
    let (r, root) = registry(
        "bundled",
        vec![dist("structure.wasm"), dist("lockfile.wasm")],
    );
    let entries = r.entries();
    let ids: Vec<_> = entries
        .iter()
        .map(|e| (e.manifest.id.as_str(), e.bundled, e.enabled))
        .collect();
    assert_eq!(ids, [("structure", true, true), ("lockfile", true, true)]);

    // Structure: a JSON diff by keys.
    let d = r.differs("/package.json");
    assert_eq!(
        (d[0].plugin.as_str(), d[0].differ.id.as_str()),
        ("structure", "json")
    );
    let DiffOutcome::Nodes { nodes, .. } = r.diff(
        "structure",
        "json",
        "/package.json",
        Some(r#"{"a":1}"#),
        Some(r#"{"a":2,"b":3}"#),
    ) else {
        panic!("the structure plugin failed: {:?}", r.take_notices());
    };
    assert_eq!(nodes.len(), 2);
    // Invalid JSON: the plugin says why, the line diff takes over.
    let DiffOutcome::Fallback { reason, .. } =
        r.diff("structure", "json", "/package.json", Some("{"), Some("{}"))
    else {
        panic!("expected a fallback");
    };
    assert!(reason.contains("invalid JSON"), "{reason}");

    // Lockfile: both sides add a package; no conflict.
    let merger = r.file_merger();
    let base = "[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n";
    let ours = format!("{base}\n[[package]]\nname = \"b\"\nversion = \"1.0.0\"\n");
    let theirs = format!("{base}\n[[package]]\nname = \"c\"\nversion = \"1.0.0\"\n");
    let m = merger
        .merge(
            &files(&[("Cargo.lock", base)]),
            &files(&[("Cargo.lock", &ours)]),
            &files(&[("Cargo.lock", &theirs)]),
        )
        .unwrap();
    let text = String::from_utf8(m.files["Cargo.lock"].clone()).unwrap();
    assert!(
        text.contains("name = \"b\"") && text.contains("name = \"c\""),
        "{text}"
    );
    assert!(m.conflicts.is_empty());

    // Off means off: the merger no longer claims, the differ is gone; bundled cannot be removed.
    r.set_enabled("lockfile", false).unwrap();
    assert!(
        !merger.claims("Cargo.lock"),
        "the merger reads the registry at every merge"
    );
    r.set_enabled("structure", false).unwrap();
    assert!(r.differs("/package.json").is_empty());
    assert!(r.remove("structure").is_err());
    let e = r.entries();
    assert!(e.iter().all(|e| !e.enabled));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn removing_keeps_a_copy_and_a_damaged_module_is_reported() {
    let (r, root) = registry("remove", vec![]);
    let wasm = wat_plugin(manifest("mine"), "trap", "");
    r.install(&wasm).unwrap();
    r.remove("mine").unwrap();
    assert!(r.entries().is_empty());
    let trashed: Vec<_> = std::fs::read_dir(root.join("plugins/trash"))
        .unwrap()
        .collect();
    assert_eq!(trashed.len(), 1, "the module is in the trash folder");
    r.install(&wasm).unwrap();
    std::fs::write(root.join("plugins/mine.wasm"), b"junk").unwrap();
    r.reload().unwrap();
    let e = r.entries();
    assert_eq!(e.len(), 1);
    assert!(
        e[0].problem
            .as_deref()
            .unwrap()
            .contains("not a valid plugin"),
        "{:?}",
        e[0].problem
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn limits_are_the_hosts() {
    let _ = Limits::default();
    const { assert!(rpt_plugins::LIMITS.memory >= 64 * 1024 * 1024) };
}

/// Wave 4, G-5: the bundled `sap` plugin loads without imports, claims the SAP files before
/// `structure` does, answers the four differs and falls back to lines on broken input.
#[test]
fn the_bundled_sap_plugin_claims_sap_files_and_diffs_them() {
    let (r, root) = registry("sap", rpt_plugins::bundled::modules());
    let ids: Vec<_> = r.entries().iter().map(|e| e.manifest.id.clone()).collect();
    assert_eq!(ids, ["sap", "structure", "lockfile"]);
    let default = |path: &str| {
        let d = r.differs(path);
        (d[0].plugin.clone(), d[0].differ.id.clone(), d.len())
    };
    // The more specific differ comes first, the general one stays available.
    assert_eq!(
        default("/webapp/view/Main.view.xml"),
        ("sap".into(), "ui5-view".into(), 2)
    );
    assert_eq!(
        default("/src/zcl_a.clas.xml"),
        ("sap".into(), "abapgit".into(), 2)
    );
    assert_eq!(default("/db/schema.cds").1, "cds");
    assert_eq!(default("/webapp/i18n/i18n_de.properties").1, "i18n");
    assert_eq!(default("/src/zcl_a.clas.abap").1, "abapgit");
    assert_eq!(default("/package.json").0, "structure");
    assert_eq!(default("/pom.xml").0, "structure");
    let cases = [
        (
            "cds",
            "/a.cds",
            "entity A { x : String; }",
            "entity A { x : String; y : Integer; }",
            "A",
        ),
        ("i18n", "/i18n.properties", "a=1\n", "a=2\n", "a"),
        (
            "ui5-view",
            "/V.view.xml",
            "<View xmlns=\"sap.ui.core.mvc\"/>",
            "<View xmlns=\"sap.ui.core.mvc\" a=\"1\"/>",
            "View",
        ),
        (
            "abapgit",
            "/z.abap",
            "FORM f.\nENDFORM.",
            "FORM g.\nENDFORM.",
            "FORM",
        ),
    ];
    for (differ, path, old, new, _) in cases {
        let DiffOutcome::Nodes { nodes, .. } = r.diff("sap", differ, path, Some(old), Some(new))
        else {
            panic!("{differ} failed: {:?}", r.take_notices());
        };
        assert!(!nodes.is_empty(), "{differ}");
    }
    let DiffOutcome::Fallback { reason, .. } = r.diff(
        "sap",
        "ui5-view",
        "/V.view.xml",
        Some("<a><b></a>"),
        Some("<a/>"),
    ) else {
        panic!("expected a fallback");
    };
    assert!(reason.contains("invalid XML"), "{reason}");
    let _ = std::fs::remove_dir_all(root);
}

/// Wave 7, E-1: the built `structure` wasm claims `*.ipynb`, shows cells with their source line
/// by line and hides the outputs (`hidden`), and the node survives the wire.
#[test]
fn the_bundled_structure_plugin_diffs_notebooks() {
    let (r, _root) = registry("notebook", rpt_plugins::bundled::modules());
    let d = r.differs("/analysis/model.ipynb");
    assert_eq!(
        (d[0].plugin.as_str(), d[0].differ.id.as_str()),
        ("structure", "notebook")
    );
    let nb = |src: &str, count: u32, out: &str| {
        format!(
            r#"{{"cells":[{{"id":"a","cell_type":"code","metadata":{{}},"source":[{src}],"execution_count":{count},"outputs":[{{"output_type":"stream","name":"stdout","text":["{out}"]}}]}}],"metadata":{{"kernelspec":{{"name":"python3"}}}},"nbformat":4,"nbformat_minor":5}}"#
        )
    };
    let DiffOutcome::Nodes { nodes, .. } = r.diff(
        "structure",
        "notebook",
        "/model.ipynb",
        Some(&nb("\"x = 1\\n\",\"y = 2\"", 1, "a")),
        Some(&nb("\"x = 1\\n\",\"y = 3\"", 2, "b")),
    ) else {
        panic!("the structure plugin failed: {:?}", r.take_notices());
    };
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].label, "cell 1 (code)");
    let lines: Vec<_> = nodes[0].children.iter().filter(|c| !c.hidden).collect();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].label, "line 2");
    assert_eq!(lines[0].after.as_deref(), Some("y = 3"));
    let hidden: Vec<_> = nodes[0].children.iter().filter(|c| c.hidden).collect();
    assert_eq!(hidden.len(), 1);
    assert_eq!(hidden[0].label, "outputs changed");
    assert_eq!(nodes[0].change, StructureChange::Changed);
}
