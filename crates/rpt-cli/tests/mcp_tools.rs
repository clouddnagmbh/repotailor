// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 6, W6-1 (docs/wellen/welle-6.md): tools of an add-on in `repotailor mcp`. A test
//! provider with one reading and one writing tool shows up in `tools/list` with the right
//! hints, answers calls (masked), runs its write through the operations of the core with the
//! source and the actor of the client, and a name clash stops the server at start. Without a
//! provider nothing changes.

mod common;

use std::path::Path;
use std::sync::{Arc, Mutex};

use common::repo;
use rpt_app::oplog::{OperationLog, OperationSource};
use rpt_app::{timemachine, undo};
use rpt_cli::mcp::{ToolCtx, ToolError, ToolProvider, ToolSpec};
use serde_json::{Value, json};

/// The source and the actor of a process are global: one server at a time.
static ONE_SERVER: Mutex<()> = Mutex::new(());

const TOKEN: &str = "ghp_1A2b3C4d5E6f7G8h9I0jKlMnOpQrStUvWxYz"; // gitleaks:allow (fake token the masker must catch)

/// What the write tool saw in its context.
#[derive(Default)]
struct Seen(Mutex<Vec<(OperationSource, Option<String>)>>);

struct Notes(Arc<Seen>);

fn schema(props: Value) -> Value {
    json!({ "type": "object", "properties": props, "additionalProperties": false })
}

impl ToolProvider for Notes {
    fn tools(&self) -> Vec<ToolSpec> {
        vec![
            ToolSpec {
                name: "note_read".into(),
                description: "Echo a text".into(),
                input_schema: schema(json!({ "text": { "type": "string" } })),
                read_only: true,
            },
            ToolSpec {
                name: "note_write".into(),
                description: "Write a note file as one operation".into(),
                input_schema: schema(json!({ "text": { "type": "string" } })),
                read_only: false,
            },
        ]
    }

    fn call(&self, name: &str, args: &Value, ctx: &ToolCtx) -> Result<Value, ToolError> {
        let text = args.get("text").and_then(Value::as_str).unwrap_or("");
        match name {
            "note_read" => Ok(json!({ "echo": text, "token": TOKEN })),
            "note_write" => {
                self.0
                    .0
                    .lock()
                    .unwrap()
                    .push((ctx.source, ctx.actor.clone()));
                let (_, op) = undo::record_as(
                    ctx.actor.as_deref(),
                    &ctx.root,
                    "note",
                    "Write a note",
                    None,
                    |_| {
                        std::fs::write(ctx.root.join("note.txt"), text)
                            .map_err(|e| rpt_app::AppError::invalid(e.to_string()))
                    },
                    |_| "Wrote a note".into(),
                )?;
                let op = op.ok_or_else(|| ToolError::new("not logged"))?;
                Ok(json!({ "operation": op.id }))
            }
            other => Err(ToolError::new(format!("no tool {other} (token {TOKEN})"))),
        }
    }
}

struct Run {
    code: i32,
    answers: Vec<Value>,
    stderr: String,
}

fn talk_with(root: &Path, providers: &[Box<dyn ToolProvider>], messages: &[Value]) -> Run {
    let input: String = messages.iter().map(|m| format!("{m}\n")).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = rpt_cli::mcp::serve_with(root, providers, &mut input.as_bytes(), &mut out, &mut err);
    Run {
        code,
        answers: String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).expect("every line is JSON"))
            .collect(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
    }
}

fn list() -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})
}

fn call_msg(id: u64, tool: &str, args: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":tool,"arguments":args}})
}

fn init() -> Value {
    json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","clientInfo":{"name":"test-client","version":"1"}}})
}

fn notes() -> (Vec<Box<dyn ToolProvider>>, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    (vec![Box::new(Notes(seen.clone()))], seen)
}

#[test]
fn without_a_provider_tools_list_is_unchanged() {
    let _g = ONE_SERVER.lock().unwrap();
    let (_d, wt) = repo();
    let free = talk_with(&wt, &[], &[list()]);
    assert_eq!(free.code, 0);
    assert_eq!(free.answers[0]["result"], rpt_cli::mcp::tools_list());
    let tools = free.answers[0]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), rpt_cli::mcp::TOOLS.len());
    // `serve` is `serve_with` without providers.
    let input = format!("{}\n", list());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    assert_eq!(
        rpt_cli::mcp::serve(&wt, &mut input.as_bytes(), &mut out, &mut err),
        0
    );
    let served: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(served, free.answers[0]);
}

#[test]
fn a_provider_adds_tools_with_their_hints() {
    let _g = ONE_SERVER.lock().unwrap();
    let (_d, wt) = repo();
    let (providers, _) = notes();
    let run = talk_with(&wt, &providers, &[list()]);
    assert_eq!(run.code, 0, "{}", run.stderr);
    let tools = run.answers[0]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), rpt_cli::mcp::TOOLS.len() + 2);
    // The built-in ones come first and keep their hints.
    for t in &tools[..rpt_cli::mcp::TOOLS.len()] {
        assert_eq!(t["annotations"]["readOnlyHint"], true, "{}", t["name"]);
    }
    let read = &tools[tools.len() - 2];
    let write = &tools[tools.len() - 1];
    assert_eq!(read["name"], "note_read");
    assert_eq!(read["annotations"]["readOnlyHint"], true);
    assert_eq!(write["name"], "note_write");
    assert_eq!(write["annotations"]["readOnlyHint"], false);
    assert_eq!(write["inputSchema"]["type"], "object");
    assert_eq!(write["description"], "Write a note file as one operation");
}

#[test]
fn calls_run_and_every_output_is_masked() {
    let _g = ONE_SERVER.lock().unwrap();
    let (_d, wt) = repo();
    let (providers, _) = notes();
    let run = talk_with(
        &wt,
        &providers,
        &[
            call_msg(1, "note_read", json!({"text": "hello"})),
            call_msg(2, "note_read", json!({"text": format!("again {TOKEN}")})),
            call_msg(3, "nobody", json!({})),
            call_msg(4, "note_read", json!("not an object")),
            call_msg(5, "log", json!({"limit": 1})),
        ],
    );
    assert_eq!(run.code, 0, "{}", run.stderr);
    let a = &run.answers;
    assert_eq!(a[0]["result"]["isError"], false, "{}", a[0]);
    assert_eq!(a[0]["result"]["structuredContent"]["echo"], "hello");
    assert_eq!(a[0]["result"]["structuredContent"]["token"], "***");
    for answer in &a[..2] {
        assert!(!answer.to_string().contains(TOKEN), "{answer}");
    }
    assert_eq!(a[1]["result"]["structuredContent"]["echo"], "again ***");
    // Unknown tools and bad arguments fail as they do for the built-in tools.
    assert_eq!(a[2]["error"]["code"], rpt_cli::mcp::INVALID_PARAMS);
    assert_eq!(a[3]["error"]["code"], rpt_cli::mcp::INVALID_PARAMS);
    // A built-in tool still answers.
    assert_eq!(a[4]["result"]["isError"], false, "{}", a[4]);
}

#[test]
fn a_tool_error_is_a_masked_tool_result() {
    let _g = ONE_SERVER.lock().unwrap();
    let (_d, wt) = repo();
    struct Failing;
    impl ToolProvider for Failing {
        fn tools(&self) -> Vec<ToolSpec> {
            vec![ToolSpec {
                name: "fails".into(),
                description: "Always fails".into(),
                input_schema: schema(json!({})),
                read_only: true,
            }]
        }
        fn call(&self, _: &str, _: &Value, _: &ToolCtx) -> Result<Value, ToolError> {
            Err(ToolError::new(format!("went wrong with {TOKEN}")))
        }
    }
    let providers: Vec<Box<dyn ToolProvider>> = vec![Box::new(Failing)];
    let run = talk_with(&wt, &providers, &[call_msg(1, "fails", json!({}))]);
    let r = &run.answers[0]["result"];
    assert_eq!(r["isError"], true);
    assert!(!run.answers[0].to_string().contains(TOKEN));
    assert!(
        r["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("went wrong")
    );
}

#[test]
fn a_writing_tool_runs_as_an_operation_of_the_client() {
    let _g = ONE_SERVER.lock().unwrap();
    let (_d, wt) = repo();
    let log: Arc<dyn OperationLog> = timemachine::operation_log();
    undo::install_operation_log(log.clone());
    let (providers, seen) = notes();
    let run = talk_with(
        &wt,
        &providers,
        &[
            init(),
            call_msg(1, "note_write", json!({"text": "from an agent\n"})),
        ],
    );
    assert_eq!(run.code, 0, "{}", run.stderr);
    let r = &run.answers[1]["result"];
    assert_eq!(r["isError"], false, "{}", run.answers[1]);
    assert_eq!(
        std::fs::read_to_string(wt.join("note.txt")).unwrap(),
        "from an agent\n"
    );
    // The context carried the source and the actor of the client.
    assert_eq!(
        *seen.0.lock().unwrap(),
        vec![(OperationSource::Mcp, Some("mcp:test-client".to_owned()))]
    );
    // And the log says so.
    let id = r["structuredContent"]["operation"].as_str().unwrap();
    let op = log.get(&wt, id).unwrap().expect("the operation is logged");
    assert_eq!(op.action, "note");
    assert_eq!(op.source, OperationSource::Mcp);
    assert_eq!(op.actor.as_deref(), Some("mcp:test-client"));
}

#[test]
fn a_name_clash_stops_the_server_at_start() {
    let _g = ONE_SERVER.lock().unwrap();
    let (_d, wt) = repo();
    struct One(&'static str, Value);
    impl ToolProvider for One {
        fn tools(&self) -> Vec<ToolSpec> {
            vec![ToolSpec {
                name: self.0.into(),
                description: "x".into(),
                input_schema: self.1.clone(),
                read_only: true,
            }]
        }
        fn call(&self, _: &str, _: &Value, _: &ToolCtx) -> Result<Value, ToolError> {
            Ok(json!({}))
        }
    }
    let object = || schema(json!({}));
    let cases: Vec<(Vec<Box<dyn ToolProvider>>, &str)> = vec![
        (vec![Box::new(One("log", object()))], "hide a built-in"),
        (
            vec![
                Box::new(One("same", object())),
                Box::new(One("same", object())),
            ],
            "twice",
        ),
        (vec![Box::new(One("Bad Name", object()))], "tool name"),
        (
            vec![Box::new(One("fine", json!({"type": "string"})))],
            "object",
        ),
    ];
    for (providers, why) in cases {
        let run = talk_with(&wt, &providers, &[list()]);
        assert_eq!(run.code, rpt_cli::EXIT_REFUSED, "{why}");
        assert!(run.answers.is_empty(), "nothing is answered: {why}");
        assert!(run.stderr.contains(why), "{why}: {}", run.stderr);
    }
}
