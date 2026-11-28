// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! E-1: the notebook differ on fixtures.

use repotailor_plugin_structure::diff_files;
use rpt_plugin_sdk::{StructureChange as C, StructureNode};

fn cell(id: &str, kind: &str, source: &[&str], extra: &str) -> String {
    let src: Vec<String> = source.iter().map(|l| format!("{l:?}")).collect();
    format!(
        r#"{{"id":"{id}","cell_type":"{kind}","metadata":{{}},"source":[{}]{extra}}}"#,
        src.join(",")
    )
}

fn code(id: &str, source: &[&str], count: u32, out: &str) -> String {
    cell(
        id,
        "code",
        source,
        &format!(
            r#","execution_count":{count},"outputs":[{{"output_type":"stream","name":"stdout","text":["{out}"]}}]"#
        ),
    )
}

fn nb(cells: &[String], kernel: &str) -> String {
    format!(
        r#"{{"cells":[{}],"metadata":{{"kernelspec":{{"name":"{kernel}","display_name":"x"}},"language_info":{{"name":"python","version":"3.11"}},"widgets":{{"a":1}}}},"nbformat":4,"nbformat_minor":5}}"#,
        cells.join(",")
    )
}

fn run(old: &str, new: &str) -> Vec<StructureNode> {
    diff_files("notebook", Some(old), Some(new)).unwrap()
}

fn find<'a>(nodes: &'a [StructureNode], label: &str) -> &'a StructureNode {
    nodes.iter().find(|n| n.label == label).unwrap_or_else(|| {
        panic!(
            "no {label} in {:#?}",
            nodes.iter().map(|n| &n.label).collect::<Vec<_>>()
        )
    })
}

#[test]
fn a_changed_source_line_shows_per_line() {
    let old = nb(
        &[
            code("a", &["import os\n", "print(1)\n", "x = 2"], 1, "1"),
            cell("b", "markdown", &["# Title"], ""),
        ],
        "python3",
    );
    let new = nb(
        &[
            code("a", &["import os\n", "print(2)\n", "x = 2"], 1, "1"),
            cell("b", "markdown", &["# Title"], ""),
        ],
        "python3",
    );
    let n = run(&old, &new);
    assert_eq!(n.len(), 1, "{n:#?}");
    let c = &n[0];
    assert_eq!((c.change, c.label.as_str()), (C::Changed, "cell 1 (code)"));
    assert_eq!(c.address, "/cells/0");
    let lines: Vec<_> = c.children.iter().filter(|x| !x.hidden).collect();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].label, "line 2");
    assert_eq!(lines[0].before.as_deref(), Some("print(1)"));
    assert_eq!(lines[0].after.as_deref(), Some("print(2)"));
    assert!(
        c.children.iter().all(|x| !x.hidden),
        "outputs did not change"
    );
}

#[test]
fn cells_added_removed_and_kinds_are_nodes() {
    let old = nb(
        &[
            cell("a", "markdown", &["intro"], ""),
            code("b", &["gone()"], 1, "x"),
            cell("c", "raw", &["raw text"], ""),
        ],
        "python3",
    );
    let new = nb(
        &[
            cell("a", "markdown", &["intro"], ""),
            cell("c", "raw", &["raw text"], ""),
            code("d", &["new()\n", "more()"], 2, "y"),
        ],
        "python3",
    );
    let n = run(&old, &new);
    let removed = find(&n, "cell 2 (code)");
    assert_eq!(removed.change, C::Removed);
    assert_eq!(removed.children[0].before.as_deref(), Some("gone()"));
    let added = find(&n, "cell 3 (code)");
    assert_eq!(added.change, C::Added);
    assert_eq!(added.children.len(), 2);
    assert!(
        n.iter()
            .all(|x| x.label != "cell 1 (markdown)" && x.label != "cell 2 (raw)")
    );
    // The raw cell moved up by one position only because the code cell before it is gone: no node.
}

#[test]
fn a_reordered_cell_is_moved() {
    let a = cell("a", "markdown", &["one"], "");
    let b = cell("b", "markdown", &["two"], "");
    let c = cell("c", "markdown", &["three"], "");
    let n = run(
        &nb(&[a.clone(), b.clone(), c.clone()], "k"),
        &nb(&[a, c, b], "k"),
    );
    assert_eq!(n.len(), 1, "{n:#?}");
    assert_eq!(n[0].change, C::Moved);
}

#[test]
fn a_cell_changing_its_type_is_one_node() {
    let n = run(
        &nb(
            &[cell(
                "a",
                "code",
                &["x"],
                r#","execution_count":null,"outputs":[]"#,
            )],
            "k",
        ),
        &nb(&[cell("a", "markdown", &["x"], "")], "k"),
    );
    let t = find(&n[0].children, "type");
    assert_eq!(
        (t.before.as_deref(), t.after.as_deref()),
        (Some("code"), Some("markdown"))
    );
}

#[test]
fn outputs_and_counts_are_summarised_and_hidden() {
    let old = nb(&[code("a", &["f()"], 1, "one")], "k");
    let new = nb(&[code("a", &["f()"], 7, "two")], "k");
    let n = run(&old, &new);
    assert_eq!(n.len(), 1);
    let out = &n[0].children;
    assert_eq!(out.len(), 1);
    assert!(out[0].hidden, "outputs hide by default");
    assert_eq!(out[0].label, "outputs changed");
    assert_eq!(out[0].before.as_deref(), Some("1 output, run 1"));
    assert_eq!(out[0].after.as_deref(), Some("1 output, run 7"));
    // Source untouched: no visible child.
    assert!(out.iter().all(|x| x.hidden));
}

#[test]
fn only_kernel_and_language_count_of_the_metadata() {
    let c = cell("a", "markdown", &["x"], "");
    let same = run(
        &nb(std::slice::from_ref(&c), "python3"),
        &nb(std::slice::from_ref(&c), "python3")
            .replace("\"widgets\":{\"a\":1}", "\"widgets\":{\"a\":2}"),
    );
    assert!(same.iter().all(|n| n.label != "kernel"), "{same:#?}");
    let n = run(
        &nb(std::slice::from_ref(&c), "python3"),
        &nb(std::slice::from_ref(&c), "julia"),
    );
    let k = find(&n, "kernel");
    assert_eq!(
        (k.before.as_deref(), k.after.as_deref()),
        (Some("\"python3\""), Some("\"julia\""))
    );
    assert!(!k.hidden);
}

#[test]
fn source_as_one_string_equals_source_as_lines() {
    let lines = nb(&[cell("a", "markdown", &["a\n", "b"], "")], "k");
    let one = lines.replace(r#"["a\n","b"]"#, r#""a\nb""#);
    assert_ne!(lines, one);
    assert!(
        run(&lines, &one).iter().all(|n| n.change == C::Reformatted),
        "{:?}",
        run(&lines, &one)
    );
}

#[test]
fn cells_without_ids_are_lined_up_by_content() {
    let strip = |s: String| s.replace(r#""id":"a","#, "").replace(r#""id":"b","#, "");
    let a = strip(cell("a", "markdown", &["first"], ""));
    let b = strip(cell("b", "markdown", &["second"], ""));
    let old = nb(&[a.clone(), b.clone()], "k");
    let new = nb(
        &[
            cell("x", "markdown", &["zero"], "").replace(r#""id":"x","#, ""),
            a,
            b,
        ],
        "k",
    );
    let n = run(&old, &new);
    assert_eq!(n.len(), 1, "{n:#?}");
    assert_eq!(
        (n[0].change, n[0].label.as_str()),
        (C::Added, "cell 1 (markdown)")
    );
}

#[test]
fn a_new_notebook_and_broken_input() {
    let n = diff_files(
        "notebook",
        None,
        Some(&nb(&[cell("a", "markdown", &["x"], "")], "k")),
    )
    .unwrap();
    assert!(n.iter().any(|x| x.change == C::Added));
    assert!(diff_files("notebook", Some("{"), Some("{}")).is_err());
    assert!(
        diff_files("notebook", Some("{}"), Some("{}"))
            .unwrap()
            .is_empty()
    );
    assert!(diff_files("notebook", Some(r#"{"cells":3}"#), Some("{}")).is_err());
}
