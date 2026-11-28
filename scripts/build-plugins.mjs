#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors
//
// Builds the bundled plugins (plugins/<name>, each its own Cargo workspace) for
// wasm32-unknown-unknown and writes them to plugins/dist/<name>.wasm, the files the desktop
// app embeds. They are checked in so that building the app needs no wasm32 toolchain; the
// build is reproducible (built from a copy at a fixed path, paths remapped, symbols stripped,
// locked), so `--check` rebuilds and compares:
//
//   node scripts/build-plugins.mjs          rebuild plugins/dist
//   node scripts/build-plugins.mjs --check  fail if plugins/dist differs from a fresh build
//
// Needs `rustup target add wasm32-unknown-unknown`. No C compiler (the plugins are pure Rust).
import { spawnSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const dist = join(root, "plugins", "dist");
const PLUGINS = [
  ["structure", "repotailor_plugin_structure"],
  ["lockfile", "repotailor_plugin_lockfile"],
  ["sap", "repotailor_plugin_sap"],
];
const check = process.argv.includes("--check");

// Cargo hashes the absolute location of the path dependency (crates/rpt-plugin-sdk) into symbol
// names, and they decide the order of functions in the module. So the sources are built from a
// copy at one fixed path, the same in every worktree and checkout; a lock folder keeps two
// builds on one machine apart.
const src = process.platform === "win32" ? join(tmpdir(), "repotailor-plugins") : "/tmp/repotailor-plugins";
const lock = `${src}.lock`;
const until = Date.now() + 15 * 60_000;
for (;;) {
  try {
    mkdirSync(lock);
    break;
  } catch {
    if (Date.now() > until) {
      console.error(`${lock} is held for 15 minutes; remove it if no build is running`);
      process.exit(1);
    }
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 1000);
  }
}
const noTarget = (path) => !/[\\/]target([\\/]|$)/.test(path);

const sysroot = spawnSync("rustc", ["--print", "sysroot"], { encoding: "utf8" }).stdout.trim();
const cargoHome = process.env.CARGO_HOME ?? join(homedir(), ".cargo");
// rustc applies the last matching flag, so the most specific prefixes come last: otherwise the
// home folder would win over the repository root and the worktree's path would end up in the build.
const remap = [
  [homedir(), "/home"],
  [sysroot, "/rustc"],
  [cargoHome, "/cargo"],
  [src, "/repotailor"],
]
  .map(([from, to]) => `--remap-path-prefix=${from}=${to}`)
  // Symbol names carry hashes of the path dependencies' location; the plugin needs no names.
  .concat(["-C", "strip=symbols"])
  .join(" ");

const target = mkdtempSync(join(tmpdir(), "rpt-plugins-"));
let failed = false;
try {
  rmSync(src, { recursive: true, force: true });
  for (const dir of ["crates/rpt-plugin-sdk", ...PLUGINS.map(([dir]) => `plugins/${dir}`)]) {
    cpSync(join(root, dir), join(src, dir), { recursive: true, filter: noTarget });
  }
  // The SDK inherits package fields and lints from the root workspace: a root that holds only it.
  const inherited = readFileSync(join(root, "Cargo.toml"), "utf8").split(/^(?=\[)/m).filter((s) => s.startsWith("[workspace."));
  writeFileSync(join(src, "Cargo.toml"), `[workspace]\nmembers = ["crates/rpt-plugin-sdk"]\nresolver = "2"\n\n${inherited.join("")}`);
  for (const [dir, lib] of PLUGINS) {
    const run = spawnSync(
      "cargo",
      ["build", "--release", "--locked", "--target", "wasm32-unknown-unknown", "--manifest-path", join(src, "plugins", dir, "Cargo.toml")],
      {
        stdio: ["ignore", "inherit", "inherit"],
        env: { ...process.env, CARGO_TARGET_DIR: target, RUSTFLAGS: remap, CARGO_INCREMENTAL: "0" },
      },
    );
    if (run.status !== 0) {
      console.error(`build of plugin ${dir} failed`);
      failed = true;
      break;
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
  rmSync(src, { recursive: true, force: true });
  rmSync(lock, { recursive: true, force: true });
}
if (check && !failed) console.log("plugins/dist matches the sources");
process.exit(failed ? 1 : 0);
