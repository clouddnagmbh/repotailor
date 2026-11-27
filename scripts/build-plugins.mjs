#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors
//
// Builds the bundled plugins (plugins/<name>, each its own Cargo workspace) for
// wasm32-unknown-unknown and writes them to plugins/dist/<name>.wasm, the files the desktop
// app embeds. They are checked in so that building the app needs no wasm32 toolchain; the
// build is reproducible (paths remapped, locked), so `--check` rebuilds and compares:
//
//   node scripts/build-plugins.mjs          rebuild plugins/dist
//   node scripts/build-plugins.mjs --check  fail if plugins/dist differs from a fresh build
//
// Needs `rustup target add wasm32-unknown-unknown`. No C compiler (the plugins are pure Rust).
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const dist = join(root, "plugins", "dist");
const PLUGINS = [
  ["structure", "gittailor_plugin_structure"],
  ["lockfile", "gittailor_plugin_lockfile"],
];
const check = process.argv.includes("--check");

const sysroot = spawnSync("rustc", ["--print", "sysroot"], { encoding: "utf8" }).stdout.trim();
const cargoHome = process.env.CARGO_HOME ?? join(homedir(), ".cargo");
const remap = [
  [root, "/gittailor"],
  [cargoHome, "/cargo"],
  [sysroot, "/rustc"],
  [homedir(), "/home"],
]
  .map(([from, to]) => `--remap-path-prefix=${from}=${to}`)
  .join(" ");

const target = mkdtempSync(join(tmpdir(), "gt-plugins-"));
let failed = false;
try {
  for (const [dir, lib] of PLUGINS) {
    const run = spawnSync(
      "cargo",
      ["build", "--release", "--locked", "--target", "wasm32-unknown-unknown", "--manifest-path", join(root, "plugins", dir, "Cargo.toml")],
      {
        stdio: ["ignore", "inherit", "inherit"],
        env: { ...process.env, CARGO_TARGET_DIR: target, RUSTFLAGS: remap, CARGO_INCREMENTAL: "0" },
      },
    );
    if (run.status !== 0) {
      console.error(`build of plugin ${dir} failed`);
      process.exit(1);
    }
    const built = join(target, "wasm32-unknown-unknown", "release", `${lib}.wasm`);
    const out = join(dist, `${dir}.wasm`);
    if (check) {
      if (!existsSync(out) || !readFileSync(out).equals(readFileSync(built))) {
        console.error(`plugins/dist/${dir}.wasm is not what the source builds; run node scripts/build-plugins.mjs`);
        failed = true;
      }
    } else {
      mkdirSync(dist, { recursive: true });
      copyFileSync(built, out);
      console.log(`plugins/dist/${dir}.wasm  ${readFileSync(out).length} bytes`);
    }
  }
} finally {
  rmSync(target, { recursive: true, force: true });
}
if (check && !failed) console.log("plugins/dist matches the sources");
process.exit(failed ? 1 : 0);
