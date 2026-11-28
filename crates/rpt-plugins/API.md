# RepoTailor plugin API v1

Plugins are WebAssembly modules (`wasm32-unknown-unknown`), run by `tk-plugin-host` (wasmi).
API v1 has two contributions: a **differ** shows a file as a tree of changes instead of lines, a
**merger** merges a file when both sides changed it. Plugins are Apache-2.0 licensed code in this
repository (`plugins/`) or modules the user installs; the host never trusts them.

## What a plugin cannot do

No imports at all: no network, no files, no clock, no storage, no environment. A module that
imports anything is refused when it is installed. Every call runs in a fresh instance with a
fuel limit (4 000 000 000 wasm instructions, deterministic, the time limit) and a memory limit
(256 MiB); a call that exceeds either, traps or answers garbage is a failure of that call only.

## Failure is never an error for the user

- A differ that fails: the diff view shows the line diff and says why ("the plugin ran out of
  fuel", ...).
- A merger that fails or answers `merged: null`: the file is merged by Git's line merge (with
  conflict markers where Git has them).
- The reasons are kept as notices (`Registry::take_notices`) and shown by the app.

## Module

Custom section `rpt-plugin`: a JSON manifest.

```json
{
  "id": "structure",                 // unique among the installed plugins
  "name": "Structure diff",
  "version": "0.1.0",
  "api": 1,                          // must equal the host's API version
  "description": "...",
  "license": "Apache-2.0",           // SPDX id, shown on the Plugins page
  "contributes": {
    "differ": [{ "id": "json", "title": "JSON structure", "patterns": ["*.json"] }],
    "merger": [{ "id": "lock", "title": "Lock files", "patterns": ["Cargo.lock"] }]
  }
}
```

Patterns are globs on the file name or the path (`*` matches within a segment, `**` across
segments; a pattern without `/` matches the file name anywhere). The manifest is checked before
the module is loaded: valid JSON, `api` equal to the host's, every contribution with an `id` and
patterns (ids unique per kind), no `permissions.network` (v1 grants none), no imports, and the
exports below.

Exports: `rpt_alloc(len: i32) -> i32`, `rpt_dealloc(ptr: i32, len: i32)`, `rpt_call(ptr: i32,
len: i32) -> i64` and the linear `memory`. The host writes the request (UTF-8 JSON) into memory
obtained from `rpt_alloc`, calls `rpt_call`, and reads the reply from the returned `(ptr << 32) |
len`, then frees both with `rpt_dealloc`.

## Messages

Request (`hook` selects the contribution):

```json
{"hook": "diff",  "differ": "json", "path": "/package.json", "old": "{...}", "new": "{...}"}
{"hook": "merge", "merger": "lock", "path": "/Cargo.lock", "base": "...", "ours": "...", "theirs": "..."}
```

`old`, `new` and `base` are `null` when the file does not exist on that side. Only UTF-8 text
reaches a plugin; binary files, files over the viewer limit and Git LFS pointers do not.

Reply: `{"ok": <answer>}` or `{"error": "plain words"}`.

- diff answer: `{"nodes": [StructureNode]}`; a node is `{"change": "unchanged" | "added" |
  "removed" | "changed" | "moved" | "reformatted", "label", "address", "old": {"start","end"},
  "new": {"start","end"}, "before", "after", "children": [...], "hidden": true}`; `hidden` is optional (absent = `false`): detail the view only shows on request, such as a notebook's outputs. `address` is a stable
  JSON-pointer-like path; `reformatted` marks a node whose layout changed and nothing else (the
  view hides it with "ignore formatting"); `moved` carries both line ranges.
- merge answer: `{"merged": "text" | null, "conflicts": ["plain words per conflicted part"],
  "hint": "run `npm install` to regenerate the lock file"}`. With conflicts, `merged` holds our
  side in each conflicted part and the file gets Git's conflict stages. Without `merged` the
  line merge decides.

The Rust types are in `crates/rpt-plugin-sdk` (`Call`, `Answer`, `Manifest`, `StructureNode`), the
`export!` macro there generates the three exports around a handler `fn(Call) -> Result<Answer,
String>`. `rpt_app::plugins` is the service the app, the CLI and the MCP server call.

## Where plugins live

`<config>/plugins/` holds installed modules, `<config>/plugins.json` which are on (version 1,
written atomically; a damaged or newer file is reported and never overwritten). The bundled
plugins (`structure`, `lockfile`) are embedded in the app, on by default, and can be switched off
but not removed. Removing an installed plugin moves it to a trash folder.
