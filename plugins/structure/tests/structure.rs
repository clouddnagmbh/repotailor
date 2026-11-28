// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! G-4: the structure differs on fixtures.

use repotailor_plugin_structure::diff_files;
use rpt_plugin_sdk::{StructureChange as C, StructureNode};

fn find<'a>(nodes: &'a [StructureNode], label: &str) -> &'a StructureNode {
    nodes.iter().find(|n| n.label == label).unwrap_or_else(|| {
        panic!(
            "no node {label} in {:#?}",
            nodes
                .iter()
                .map(|n| (&n.label, n.change))
                .collect::<Vec<_>>()
        )
    })
}

fn run(differ: &str, old: &str, new: &str) -> Vec<StructureNode> {
    diff_files(differ, Some(old), Some(new)).unwrap()
}

#[test]
fn json_keys_added_removed_changed_and_nested() {
    let old = r#"{
  "name": "demo",
  "version": "1.0.0",
  "dependencies": { "a": "1", "b": "2" },
  "gone": true
}"#;
    let new = r#"{
  "name": "demo",
  "version": "1.1.0",
  "dependencies": { "a": "1", "c": "3" },
  "added": [1, 2]
}"#;
    let n = run("json", old, new);
    let v = find(&n, "version");
    assert_eq!(v.change, C::Changed);
    assert_eq!(
        (v.before.as_deref(), v.after.as_deref()),
        (Some("\"1.0.0\""), Some("\"1.1.0\""))
    );
    assert_eq!((v.old.unwrap().start, v.new.unwrap().start), (3, 3));
    let deps = find(&n, "dependencies");
    assert_eq!(deps.change, C::Changed);
    assert_eq!(find(&deps.children, "b").change, C::Removed);
    assert_eq!(find(&deps.children, "c").change, C::Added);
    assert!(
        deps.children.iter().all(|c| c.label != "a"),
        "unchanged keys are left out"
    );
    assert_eq!(find(&n, "gone").change, C::Removed);
    let added = find(&n, "added");
    assert_eq!(added.change, C::Added);
    assert_eq!(added.after.as_deref(), Some("[2 items]"));
    assert_eq!(added.address, "/added");
    assert!(n.iter().all(|x| x.label != "name"));
}

#[test]
fn reformatting_shows_no_change() {
    let compact = r#"{"a":1,"b":[1,2,{"c":null}]}"#;
    let pretty = "{\n  \"b\": [\n    1,\n    2,\n    { \"c\": null }\n  ],\n  \"a\": 1.0\n}\n";
    let n = run("json", compact, pretty);
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].change, C::Reformatted);
    // The same text is no change at all.
    assert!(run("json", compact, compact).is_empty());
}

#[test]
fn moved_elements_and_moved_subtrees_are_moved_but_key_order_is_layout() {
    // Key order is layout.
    let n = run(
        "json",
        r#"{"a":{"x":1},"b":2,"c":3}"#,
        r#"{"b":2,"c":3,"a":{"x":1}}"#,
    );
    assert_eq!(n[0].change, C::Reformatted);
    // A subtree that left one parent and arrived in another only moved.
    let n = run(
        "json",
        r#"{"old":{"settings":{"depth":3,"mode":"fast"}},"keep":1}"#,
        r#"{"old":{},"new":{"settings":{"depth":3,"mode":"fast"}},"keep":1}"#,
    );
    let added = find(&n, "new");
    assert_eq!(added.change, C::Added, "{n:#?}");
    let inner = find(&added.children, "settings");
    assert_eq!(
        (inner.change, inner.before.as_deref()),
        (C::Moved, Some("/old/settings"))
    );
    assert!(
        n.iter().all(|x| x.label != "old"),
        "its only change was the subtree leaving: {n:#?}"
    );

    let n = run("json", "[10, 20, 30, 40]", "[10, 30, 40, 20]");
    let kinds: Vec<_> = n.iter().map(|x| x.change).collect();
    assert_eq!(kinds, [C::Moved], "{n:#?}");
    assert_eq!(n[0].label, "[3]");
}

#[test]
fn records_with_an_id_are_matched_by_id() {
    let old = r#"[{"id":1,"v":"a"},{"id":2,"v":"b"},{"id":3,"v":"c"},{"id":5,"v":"e"}]"#;
    let new = r#"[{"id":2,"v":"B"},{"id":3,"v":"c"},{"id":1,"v":"a"},{"id":4,"v":"d"}]"#;
    let n = run("json", old, new);
    assert_eq!(find(&n, "[id=2]").change, C::Changed);
    assert_eq!(find(&n, "[id=4]").change, C::Added);
    assert_eq!(find(&n, "[id=5]").change, C::Removed);
    assert_eq!(find(&n, "[id=1]").change, C::Moved);
    assert!(n.iter().all(|x| x.label != "[id=3]"));
}

#[test]
fn sides_that_are_not_there_are_all_added_or_removed() {
    let n = diff_files("json", None, Some(r#"{"a":1}"#)).unwrap();
    assert_eq!((n[0].change, n[0].children.len()), (C::Added, 1));
    let n = diff_files("json", Some(r#"{"a":1}"#), None).unwrap();
    assert_eq!(n[0].change, C::Removed);
}

#[test]
fn invalid_input_is_an_error_naming_the_side_and_line() {
    let e = diff_files("json", Some("{\n\"a\": }"), Some("{}")).unwrap_err();
    assert!(e.starts_with("before: invalid JSON at line 2"), "{e}");
    assert!(diff_files("json", Some("[1,]"), Some("[]")).is_err());
    assert!(diff_files("json", Some(r#"{"a":1} x"#), Some("{}")).is_err());
    assert!(diff_files("nope", Some("x"), Some("y")).is_err());
}

#[test]
fn yaml_is_compared_by_structure_not_layout() {
    let old =
        "name: demo\nitems:\n  - id: 1\n    v: a\n  - id: 2\n    v: b\nflag: true # comment\n";
    let new = "flag: true\nname: demo\nitems:\n  - {id: 1, v: a}\n  - id: 2\n    v: c\n  - id: 3\n    v: d\n";
    let n = run("yaml", old, new);
    let items = find(&n, "items");
    assert_eq!(find(&items.children, "[id=2]").change, C::Changed);
    assert_eq!(find(&items.children, "[id=3]").change, C::Added);
    assert!(items.children.iter().all(|c| c.label != "[id=1]"));
    assert!(
        n.iter().all(|x| x.label != "flag"),
        "moved to the top: layout only"
    );
    let only_layout = run("yaml", "a: 1\nb: 2\n", "b: 2\n# note\na:   1\n");
    assert_eq!(only_layout[0].change, C::Reformatted);
}

#[test]
fn xml_elements_attributes_and_text() {
    let old =
        r#"<project name="x"><dep id="a">1</dep><dep id="b">2</dep><note>hi</note></project>"#;
    let new = "<project name=\"y\">\n  <dep id=\"a\">1</dep>\n  <dep id=\"c\">3</dep>\n  <note>hi</note>\n</project>";
    let n = run("xml", old, new);
    let project = find(&n, "project");
    assert_eq!(find(&project.children, "@name").change, C::Changed);
    let deps = find(&project.children, "dep");
    assert_eq!(find(&deps.children, "[@id=b]").change, C::Removed);
    assert_eq!(find(&deps.children, "[@id=c]").change, C::Added);
    assert!(project.children.iter().all(|c| c.label != "note"));
    assert!(diff_files("xml", Some("<a><b></a>"), Some("<a/>")).is_err());
}

#[test]
fn csv_rows_are_matched_by_the_first_column() {
    let old = "id,name,qty\n1,apple,3\n2,pear,5\n3,plum,7\n";
    let new = "id,name,qty\n1,apple,4\n3,plum,7\n4,fig,1\n";
    let n = run("csv", old, new);
    let r1 = find(&n, "[id=1]");
    assert_eq!(r1.change, C::Changed);
    assert_eq!(r1.children[0].label, "qty");
    assert_eq!(
        (
            r1.children[0].before.as_deref(),
            r1.children[0].after.as_deref()
        ),
        (Some("\"3\""), Some("\"4\""))
    );
    assert_eq!(find(&n, "[id=2]").change, C::Removed);
    assert_eq!(find(&n, "[id=4]").change, C::Added);
    assert!(n.iter().all(|x| x.label != "[id=3]"));
    assert_eq!(r1.new.unwrap().start, 2, "line of the row");
}

#[test]
fn toml_tables_keys_and_arrays() {
    let old = "[package]\nname = \"x\"\nversion = \"1.0.0\"\n\n[dependencies]\nserde = \"1\"\nrand = \"0.8\"\n";
    let new = "[dependencies]\nserde = \"1\"\ntoml = \"1\"\n\n[package]\nversion = \"1.0.1\"\nname = \"x\"\n";
    let n = run("toml", old, new);
    let deps = find(&n, "dependencies");
    assert_eq!(find(&deps.children, "rand").change, C::Removed);
    assert_eq!(find(&deps.children, "toml").change, C::Added);
    let package = find(&n, "package");
    assert_eq!(find(&package.children, "version").change, C::Changed);
    assert!(package.children.iter().all(|c| c.label != "name"));
}

#[test]
fn big_arrays_do_not_blow_up() {
    let old: Vec<String> = (0..20_000).map(|i| i.to_string()).collect();
    let mut new = old.clone();
    new.remove(10_000);
    new.push("\"x\"".into());
    let (a, b) = (
        format!("[{}]", old.join(",")),
        format!("[{}]", new.join(",")),
    );
    let n = run("json", &a, &b);
    assert!(!n.is_empty() && n.len() < 100, "{}", n.len());
}
