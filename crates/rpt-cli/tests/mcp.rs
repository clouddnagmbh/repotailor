// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! F-4 (docs/wellen/welle-4.md): the MCP server over stdio.

mod common;

use std::path::Path;

use common::{bytes_of, git, repo};
use serde_json::{Value, json};

/// Sends `messages` (one per line) and returns the answers.
fn talk(root: &Path, messages: &[Value]) -> Vec<Value> {
    let input: String = messages.iter().map(|m| format!("{m}\n")).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = rpt_cli::mcp::serve(root, &mut input.as_bytes(), &mut out, &mut err);
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).expect("every line is JSON"))
        .collect()
}

fn call(root: &Path, tool: &str, args: Value) -> Value {
    talk(
        root,
        &[json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool,"arguments":args}})],
    )
    .remove(0)
}

#[test]
fn initialize_negotiates_the_three_protocol_versions() {
    let (_d, wt) = repo();
    for v in rpt_cli::mcp::PROTOCOL_VERSIONS {
        let a = talk(
            &wt,
            &[json!({"jsonrpc":"2.0","id":7,"method":"initialize","params":{"protocolVersion":v}})],
        );
        assert_eq!(a[0]["id"], 7);
        assert_eq!(a[0]["result"]["protocolVersion"], *v);
        assert_eq!(a[0]["result"]["serverInfo"]["name"], "repotailor");
        assert!(a[0]["result"]["capabilities"]["tools"].is_object());
    }
    // An unknown version gets the newest; notifications get no answer; unknown methods fail.
    let a = talk(
        &wt,
        &[
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"nope"}),
        ],
    );
    assert_eq!(a.len(), 2);
    assert_eq!(a[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(a[1]["error"]["code"], rpt_cli::mcp::METHOD_NOT_FOUND);
}

#[test]
fn tools_list_is_read_only_with_input_schemas() {
    let (_d, wt) = repo();
    let a = talk(
        &wt,
        &[json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})],
    );
    let tools = a[0]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), rpt_cli::mcp::TOOLS.len());
    for t in tools {
        assert_eq!(t["annotations"]["readOnlyHint"], true, "{}", t["name"]);
        assert_eq!(t["inputSchema"]["type"], "object", "{}", t["name"]);
        assert!(t["description"].as_str().is_some_and(|d| !d.is_empty()));
    }
}

#[test]
fn tools_answer_with_structured_content_equal_to_the_core() {
    let (_d, wt) = repo();
    let r = call(&wt, "repo_status", json!({}));
    let want = serde_json::to_value(rpt_app::git::read::status(&wt).unwrap()).unwrap();
    assert_eq!(r["result"]["isError"], false);
    assert_eq!(r["result"]["structuredContent"], want);
    let text: Value =
        serde_json::from_str(r["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, want);

    let log = call(&wt, "log", json!({"limit": 1}));
    assert_eq!(
        log["result"]["structuredContent"],
        serde_json::to_value(rpt_app::git::read::log(&wt, 1).unwrap()).unwrap()
    );
    let blame = call(&wt, "blame", json!({"path": "a.txt"}));
    assert_eq!(blame["result"]["isError"], false, "{blame}");
    let found = call(&wt, "search_history", json!({"message": "first"}));
    assert_eq!(found["result"]["isError"], false, "{found}");
    assert!(
        found["result"]["structuredContent"]
            .to_string()
            .contains("first")
    );
}

#[test]
fn bad_calls_are_refused_in_plain_words() {
    let (_d, wt) = repo();
    // Unknown tool and unknown argument: protocol errors.
    let a = call(&wt, "git_push", json!({}));
    assert_eq!(a["error"]["code"], rpt_cli::mcp::INVALID_PARAMS);
    let a = call(&wt, "log", json!({"force": true}));
    assert_eq!(a["error"]["code"], rpt_cli::mcp::INVALID_PARAMS);
    // Paths that leave the repository: tool errors, nothing read.
    for path in [
        "../secret",
        "a/../../secret",
        "..\\secret",
        "C:\\Windows\\win.ini",
    ] {
        let a = call(&wt, "blame", json!({"path": path}));
        assert_eq!(a["result"]["isError"], true, "{path}: {a}");
        assert!(
            a["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("outside"),
            "{path}"
        );
    }
    // Another working tree than the repository's.
    let other = tempfile::tempdir().unwrap();
    let a = call(&wt, "repo_status", json!({"worktree": other.path()}));
    assert_eq!(a["result"]["isError"], true, "{a}");
    // Missing argument.
    assert_eq!(
        call(&wt, "show_commit", json!({}))["result"]["isError"],
        true
    );
    // A folder without a repository: the server does not start.
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(
        rpt_cli::mcp::serve(other.path(), &mut "".as_bytes(), &mut out, &mut err),
        1
    );
}

#[test]
fn a_linked_worktree_of_the_repository_is_allowed() {
    let (_d, wt) = repo();
    let linked = wt.with_file_name(format!(
        "{}-linked",
        wt.file_name().unwrap().to_string_lossy()
    ));
    git(
        &wt,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "other",
            linked.to_str().unwrap(),
        ],
    );
    let a = call(&wt, "repo_status", json!({"worktree": &linked}));
    assert_eq!(a["result"]["isError"], false, "{a}");
    assert_eq!(a["result"]["structuredContent"]["branch"], "other");
    let _ = std::fs::remove_dir_all(&linked);
}

#[test]
fn secrets_are_masked_everywhere() {
    let (_d, wt) = repo();
    let secret = "ghp_1A2b3C4d5E6f7G8h9I0jKlMnOpQrStUvWxYz"; // gitleaks:allow (fake token the masker must catch)
    std::fs::write(
        wt.join("a.txt"),
        format!("one\ntwo\ntoken = \"{secret}\"\n"),
    )
    .unwrap();
    for (tool, args) in [
        ("diff", json!({"path": "a.txt"})),
        ("repo_status", json!({})),
        ("blame", json!({"path": "a.txt"})),
    ] {
        let a = call(&wt, tool, args);
        assert!(!a.to_string().contains(secret), "{tool}: {a}");
    }
    let a = call(&wt, "diff", json!({"path": "a.txt"}));
    assert!(a.to_string().contains("***"), "{a}");
}

#[test]
fn git_is_byte_equal_after_every_tool() {
    let (_d, wt) = repo();
    let before = bytes_of(&wt.join(".git"));
    let work = std::fs::read(wt.join("b.txt")).unwrap();
    for t in rpt_cli::mcp::TOOLS {
        let args = match t.name {
            "show_commit" => json!({"rev": "HEAD"}),
            "diff" | "blame" => json!({"path": "a.txt"}),
            "search_history" => json!({"message": "first"}),
            "explain_command" => json!({"command": "git status"}),
            _ => json!({}),
        };
        let a = call(&wt, t.name, args);
        assert!(a.get("result").is_some(), "{}: {a}", t.name);
        assert_eq!(
            bytes_of(&wt.join(".git")),
            before,
            ".git changed after {}",
            t.name
        );
    }
    assert_eq!(std::fs::read(wt.join("b.txt")).unwrap(), work);
}
