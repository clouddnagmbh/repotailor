# Bundled plugins

`sap` (SAP files as a tree of changes: CDS, UI5 XML views, i18n properties, abapGit objects; hand-written parsers for CDS, ABAP and `.properties`), `structure` (JSON, YAML, XML, CSV, TOML and Jupyter notebooks as a tree of changes; a notebook's cells are nodes, source line by line, outputs in a `hidden` node) and `lockfile` (merges
`package-lock.json`, `yarn.lock`, `pnpm-lock.yaml`, `Cargo.lock` entry by entry) are plugins of
the RepoTailor plugin API v1 (`crates/rpt-plugins/API.md`). Each is a Cargo workspace of its own
(not a member of the root workspace), pure Rust, depending only on `rpt-plugin-sdk`, `serde` and
small parsers (no C code, so no C compiler for wasm32 is needed).

## Build and bundle

```sh
rustup target add wasm32-unknown-unknown
node scripts/build-plugins.mjs          # rebuilds plugins/dist/{structure,lockfile,sap}.wasm
node scripts/build-plugins.mjs --check  # fails if plugins/dist is not what the sources build to
```

`plugins/dist/*.wasm` are checked in and embedded with `include_bytes!`
(`crates/rpt-plugins/src/bundled.rs`), so building the app needs no wasm32 toolchain. The build
is reproducible: `--locked`, release profile with `lto`, `opt-level = "s"`, `strip`, `codegen-units = 1`, `panic = "abort"`, and
`--remap-path-prefix` for the workspace, the Cargo home, the sysroot and the home folder. The
local gate (`scripts/check-all.sh`) runs the plugins' native tests (the logic is plain Rust,
tested without wasm), `cargo deny` in each plugin and `--check`.

A change to a plugin is therefore two things in one commit: the sources and the rebuilt
`plugins/dist` file.

## Not yet

The tree-sitter based diff of source code (syntax-aware, with moved code) is a plugin too but is
not built yet: it needs a C compiler for wasm32 (clang) to build the tree-sitter runtime and the
grammars. See `docs/wellen/welle-3.md`, G-4.
