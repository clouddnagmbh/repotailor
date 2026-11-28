// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! G-1 to G-4: the four SAP differs on fixtures of our own (`tests/fixtures`).

use repotailor_plugin_sap::diff_files;
use rpt_plugin_sdk::{StructureChange as C, StructureNode};

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("fixtures/", $name))
    };
}

fn run(differ: &str, path: &str, old: &str, new: &str) -> Vec<StructureNode> {
    diff_files(differ, path, Some(old), Some(new)).unwrap()
}

fn find<'a>(nodes: &'a [StructureNode], label: &str) -> &'a StructureNode {
    nodes.iter().find(|n| n.label == label).unwrap_or_else(|| {
        panic!(
            "no node {label} in {:?}",
            nodes
                .iter()
                .map(|n| (&n.label, n.change))
                .collect::<Vec<_>>()
        )
    })
}

fn has(nodes: &[StructureNode], label: &str) -> bool {
    nodes.iter().any(|n| n.label == label)
}

// -- G-1 CDS ------------------------------------------------------------------------------------

#[test]
fn cds_elements_associations_annotations_and_moves() {
    let n = run(
        "cds",
        "/db/books.cds",
        fixture!("books.old.cds"),
        fixture!("books.new.cds"),
    );
    let books = find(&n, "entity Books");
    assert_eq!(books.change, C::Changed);
    let c = &books.children;
    let price = find(c, "price");
    assert_eq!(price.change, C::Changed);
    assert_eq!(
        (price.before.as_deref(), price.after.as_deref()),
        (Some("Decimal ( 9 , 2 )"), Some("Decimal ( 11 , 2 )"))
    );
    let publisher = find(c, "association publisher");
    assert_eq!(publisher.change, C::Added);
    // `genre` moved up from the end; `items` moved with the others around it, one of them stays.
    assert_eq!(find(c, "genre").change, C::Moved);
    assert!(
        c.iter().filter(|x| x.change == C::Moved).count() <= 2,
        "{c:#?}"
    );
    // Unchanged members are left out.
    assert!(!has(c, "title") && !has(c, "author") && !has(c, "stock"));
    assert!(!has(&n, "entity Authors") && !has(&n, "namespace") && !has(&n, "type Rating"));
    // A new annotation on the service is a child node.
    let service = find(&n, "service CatalogService");
    assert_eq!(find(&service.children, "@title").change, C::Added);
    assert_eq!(
        find(&service.children, "@title").after.as_deref(),
        Some("'Catalog'")
    );
    // Every node carries lines on the side it exists.
    assert!(price.old.is_some() && price.new.is_some());
    assert!(publisher.old.is_none() && publisher.new.is_some());
}

#[test]
fn cds_nodes_for_every_kind_of_definition() {
    let nodes = diff_files("cds", "/a.cds", None, Some(fixture!("books.old.cds"))).unwrap();
    for label in [
        "namespace acme.bookshop",
        "using { managed, cuid }",
        "entity Books",
        "entity Authors",
        "type Rating",
        "aspect Tracked",
        "service CatalogService",
        "extend Books",
    ] {
        assert!(
            has(&nodes, label),
            "{label} in {:?}",
            nodes.iter().map(|n| &n.label).collect::<Vec<_>>()
        );
        assert_eq!(find(&nodes, label).change, C::Added);
    }
    let service = find(&nodes, "service CatalogService");
    let kids: Vec<_> = service.children.iter().map(|c| c.label.as_str()).collect();
    assert!(
        kids.contains(&"entity ListOfBooks") && kids.contains(&"action submitOrder"),
        "{kids:?}"
    );
    let books = find(&nodes, "entity Books");
    let kids: Vec<_> = books.children.iter().map(|c| c.label.as_str()).collect();
    assert!(
        kids.contains(&"@title") && kids.contains(&"composition items"),
        "{kids:?}"
    );
    assert_eq!(
        find(&nodes, "entity Books").after.as_deref(),
        Some(": managed , cuid")
    );
}

#[test]
fn cds_pure_reformatting_is_reformatted_not_changed() {
    let n = run(
        "cds",
        "/a.cds",
        fixture!("reformat.cds"),
        fixture!("reformat.pretty.cds"),
    );
    assert!(!n.is_empty());
    assert!(n.iter().all(|x| x.change == C::Reformatted), "{n:#?}");
    assert!(has(&n, "entity Books"));
}

#[test]
fn cds_moved_definitions_and_never_fails() {
    let old = "entity A { x : String; }\nentity B { y : String; }\nentity C { z : String; }\n";
    let new = "entity C { z : String; }\nentity A { x : String; }\nentity B { y : String; }\n";
    let n = run("cds", "/a.cds", old, new);
    assert_eq!(n.len(), 1, "{n:#?}");
    assert_eq!((n[0].change, n[0].label.as_str()), (C::Moved, "entity C"));
    assert_eq!((n[0].old.unwrap().start, n[0].new.unwrap().start), (3, 1));
    // Garbage in, no panic and no error.
    for junk in [
        "}}}",
        "entity",
        "@",
        "entity X {",
        "using",
        "@(a: ",
        "'unterminated",
        "/* open",
    ] {
        diff_files(
            "cds",
            "/a.cds",
            Some(junk),
            Some("entity X { a : Integer; }"),
        )
        .unwrap();
    }
}

#[test]
fn cds_annotation_values_nested_structure_and_enums() {
    let old = "@UI.LineItem: [ { Value: title }, { Value: stock } ]\nentity E { a : Integer; s : { x : String; y : String; }; }\n";
    let new = "@UI.LineItem: [ { Value: title } ]\nentity E { a : Integer; s : { x : String; z : String; }; }\n";
    let n = run("cds", "/a.cds", old, new);
    let e = find(&n, "entity E");
    assert_eq!(find(&e.children, "@UI.LineItem").change, C::Changed);
    let s = find(&e.children, "s");
    assert_eq!(find(&s.children, "y").change, C::Removed);
    assert_eq!(find(&s.children, "z").change, C::Added);
}

// -- G-2 UI5 views -------------------------------------------------------------------------------

#[test]
fn ui5_controls_by_id_attributes_and_bindings() {
    let n = run(
        "ui5-view",
        "/webapp/view/List.view.xml",
        fixture!("list.old.view.xml"),
        fixture!("list.new.view.xml"),
    );
    let view = find(&n, "sap.ui.core.mvc.View");
    let page = find(&view.children, "sap.m.Page #page");
    let content = find(&page.children, "content");
    let save = find(&content.children, "sap.m.Button #save");
    assert_eq!(
        save.address,
        "/sap.ui.core.mvc.View[1]/#page/content[1]/#save"
    );
    let text = find(&save.children, "text");
    assert_eq!(
        (text.before.as_deref(), text.after.as_deref()),
        (Some("Save"), Some("Save order"))
    );
    let icon = find(&content.children, "sap.ui.core.Icon");
    assert_eq!(find(&icon.children, "src").change, C::Changed);
    let input = find(&content.children, "sap.m.Input #note");
    assert_eq!(input.change, C::Added);
    // The unchanged binding on `save` and the untouched button are not reported.
    assert!(!has(&save.children, "enabled"));
    assert!(!has(&content.children, "sap.m.Button"));
}

#[test]
fn ui5_prefixes_attribute_order_and_layout_are_not_changes() {
    let n = run(
        "ui5-view",
        "/List.view.xml",
        fixture!("list.old.view.xml"),
        fixture!("list.pretty.view.xml"),
    );
    assert!(
        n.iter()
            .all(|x| x.change == C::Reformatted || !x.children.is_empty()),
        "{n:#?}"
    );
    fn only_reformatting(n: &StructureNode) -> bool {
        matches!(n.change, C::Reformatted)
            || n.children.iter().all(only_reformatting) && n.before.is_none()
    }
    assert!(n.iter().all(only_reformatting), "{n:#?}");
}

#[test]
fn ui5_fragments_without_ids_use_the_path_and_invalid_xml_is_an_error() {
    let old = r#"<core:FragmentDefinition xmlns="sap.m" xmlns:core="sap.ui.core"><Text text="a"/><Text text="b"/></core:FragmentDefinition>"#;
    let new = r#"<core:FragmentDefinition xmlns="sap.m" xmlns:core="sap.ui.core"><Text text="a"/><Text text="c"/></core:FragmentDefinition>"#;
    let n = run("ui5-view", "/x.fragment.xml", old, new);
    let root = find(&n, "sap.ui.core.FragmentDefinition");
    let second = find(&root.children, "sap.m.Text");
    assert_eq!(
        second.address,
        "/sap.ui.core.FragmentDefinition[1]/sap.m.Text[2]"
    );
    assert_eq!(find(&second.children, "text").after.as_deref(), Some("c"));
    let err = diff_files("ui5-view", "/x.fragment.xml", Some("<a><b></a>"), Some(new)).unwrap_err();
    assert!(err.contains("invalid XML"), "{err}");
}

// -- G-3 i18n ------------------------------------------------------------------------------------

#[test]
fn i18n_added_removed_changed_moved_and_escapes() {
    let n = run(
        "i18n",
        "/webapp/i18n/i18n.properties",
        fixture!("i18n.old.properties"),
        fixture!("i18n.new.properties"),
    );
    assert_eq!(find(&n, "added").change, C::Added);
    assert_eq!(find(&n, "gone").change, C::Removed);
    let title = find(&n, "title");
    assert_eq!(title.change, C::Changed);
    assert_eq!(
        (title.before.as_deref(), title.after.as_deref()),
        (Some("Orders"), Some("Order list"))
    );
    assert_eq!(title.old.unwrap().start, 3);
    assert_eq!(title.new.unwrap().start, 3);
    assert_eq!(find(&n, "greeting").old.unwrap().start, 4);
    assert_eq!(find(&n, "greeting").new.unwrap().start, 7);
    // The continuation line is one value; the escaped umlauts equal the real ones (layout only).
    assert!(!has(&n, "greeting") || find(&n, "greeting").change != C::Changed);
    let umlaut = find(&n, "umlaut");
    assert_eq!(umlaut.change, C::Reformatted);
    assert_eq!(find(&n, "greeting").change, C::Moved);
    // `key : value` with a colon separator reads like `key=value`.
    assert!(!has(&n, "colon"));
}

#[test]
fn i18n_unescaping_and_edge_cases() {
    let old = "a=x\\ty\nb=\\u0041\\uD83D\\uDE00\nc \\\n  = spaced\nd:\\\\end\n! comment\ne\n";
    let new = "a=x\ty\nb=A\u{1F600}\nc=spaced\nd=\\\\end\ne=\n";
    let n = run("i18n", "/i18n_de.properties", old, new);
    // The same values written differently: layout only, nothing changed.
    assert!(n.iter().all(|x| x.change == C::Reformatted), "{n:#?}");
    let n = run("i18n", "/i18n.properties", "k=a\\\nb\nm=1\n", "k=ab\nm=2\n");
    assert_eq!(n.len(), 2);
    assert_eq!(find(&n, "m").change, C::Changed);
    assert_eq!(find(&n, "k").change, C::Reformatted);
    // A key written twice: the last one wins.
    let n = run("i18n", "/i18n.properties", "k=1\nk=2\n", "k=2\n");
    assert!(n.is_empty(), "{n:#?}");
}

// -- G-4 abapGit ---------------------------------------------------------------------------------

#[test]
fn abapgit_metadata_as_a_structure_with_speaking_names() {
    let n = run(
        "abapgit",
        "/src/zcl_demo.clas.xml",
        fixture!("zcl_demo.old.clas.xml"),
        fixture!("zcl_demo.new.clas.xml"),
    );
    let props = find(&n, "Class properties");
    assert_eq!(props.change, C::Changed);
    let d = find(&props.children, "Description");
    assert_eq!(
        (d.before.as_deref(), d.after.as_deref()),
        (Some("Demo class"), Some("Demo class for orders"))
    );
    assert_eq!(find(&props.children, "Unicode checks").change, C::Removed);
    assert!(!has(&props.children, "Class name"));
    let pool = find(&n, "Text pool");
    assert_eq!(find(&pool.children, "item I/001").change, C::Removed);
    assert_eq!(find(&pool.children, "item I/003").change, C::Added);
    assert!(!has(&pool.children, "item I/002"));
}

#[test]
fn abap_source_as_blocks() {
    let n = run(
        "abapgit",
        "/src/zcl_demo.clas.abap",
        fixture!("zcl_demo.old.abap"),
        fixture!("zcl_demo.new.abap"),
    );
    let imp = find(&n, "CLASS ZCL_DEMO IMPLEMENTATION");
    let run_m = find(&imp.children, "METHOD RUN");
    assert_eq!(run_m.change, C::Changed);
    assert!(
        run_m
            .children
            .iter()
            .any(|c| c.change == C::Added && c.label.contains("Universe"))
    );
    assert!(
        run_m
            .children
            .iter()
            .any(|c| c.change == C::Removed && c.label.contains("World"))
    );
    assert_eq!(find(&n, "MODULE STATUS_0100 OUTPUT").change, C::Added);
    assert!(!has(&n, "FORM CHECK_INPUT") && !has(&n, "CLASS ZCL_DEMO DEFINITION"));
}

#[test]
fn abap_pretty_printer_changes_are_reformatted() {
    let n = run(
        "abapgit",
        "/zcl_demo.abap",
        fixture!("zcl_demo.old.abap"),
        fixture!("zcl_demo.pretty.abap"),
    );
    assert!(!n.is_empty());
    assert!(n.iter().all(|x| x.change == C::Reformatted), "{n:#?}");
    for label in [
        "CLASS ZCL_DEMO DEFINITION",
        "CLASS ZCL_DEMO IMPLEMENTATION",
        "FORM CHECK_INPUT",
    ] {
        assert!(has(&n, label), "{label}");
    }
}

#[test]
fn abap_literals_comments_and_odd_input() {
    // A period inside a literal ends nothing; comments are not statements.
    let old = "* header\nREPORT zdemo.\nWRITE 'a. b'. \" trailing\nFORM f.\nENDFORM.\n";
    let new = "REPORT zdemo.\nWRITE 'a. b'.\nFORM f.\n  \" now commented\nENDFORM.\n";
    let n = run("abapgit", "/zdemo.prog.abap", old, new);
    assert!(n.iter().all(|x| x.change == C::Reformatted), "{n:#?}");
    // An unclosed block and a lone ENDFORM do not fail.
    diff_files(
        "abapgit",
        "/x.abap",
        Some("FORM f.\nWRITE 1."),
        Some("ENDFORM.\nMETHOD"),
    )
    .unwrap();
}

#[test]
fn a_missing_side_is_an_empty_file_and_an_unknown_differ_is_an_error() {
    let n = diff_files("i18n", "/i18n.properties", None, Some("a=1\n")).unwrap();
    assert_eq!((n[0].change, n[0].label.as_str()), (C::Added, "a"));
    let n = diff_files("i18n", "/i18n.properties", Some("a=1\n"), None).unwrap();
    assert_eq!(n[0].change, C::Removed);
    assert!(diff_files("nope", "/x", Some(""), Some("")).is_err());
}
