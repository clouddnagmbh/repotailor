// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// H-3: no automatic update (decided 27.11.2026, product principle 2): no updater plugin, no update
// address, no version query in the sources of the app, its configuration and its capabilities,
// and no CloudDNA address in anything the release builds ship.

import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

import { FORBIDDEN } from "../check-no-vendor-hosts.mjs";
import { ROOT } from "./lib.mjs";

const read = (p) => readFileSync(join(ROOT, p), "utf8");

function* files(dir, skip = /node_modules|target|dist|gen|\.git$/) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (skip.test(name)) continue;
    if (statSync(path).isDirectory()) yield* files(path, skip);
    else yield path;
  }
}

test("no updater plugin in any manifest, lockfile, configuration or capability", () => {
  for (const p of [
    "Cargo.lock", "Cargo.toml", "apps/desktop/src-tauri/Cargo.toml", "apps/desktop/package.json", "package-lock.json",
    "apps/desktop/src-tauri/tauri.conf.json", "apps/desktop/src-tauri/tauri.release.conf.json",
  ]) {
    assert.doesNotMatch(read(p), /tauri-plugin-updater|plugin-updater|"updater"|tauri-plugin-process/i, p);
  }
  for (const f of readdirSync(join(ROOT, "apps/desktop/src-tauri/capabilities"))) {
    assert.doesNotMatch(read(`apps/desktop/src-tauri/capabilities/${f}`), /updater|process:/i, f);
  }
});

test("the release configuration, the scripts and the packaging carry no update address and no vendor host", () => {
  const checked = [
    ...[...files(join(ROOT, "scripts/release"))].filter((f) => f.endsWith(".mjs") && !f.endsWith(".test.mjs")),
    ...files(join(ROOT, "packaging")),
    ...files(join(ROOT, "website")),
    join(ROOT, "apps/desktop/src-tauri/tauri.release.conf.json"),
  ];
  for (const f of checked) {
    const text = readFileSync(f, "utf8");
    for (const re of FORBIDDEN) assert.doesNotMatch(text, re, f);
    assert.doesNotMatch(text, /latest\.json|update[-_]?(url|server|endpoint)|\bendpoints\b.*updater/i, f);
  }
});

test("the app sources do not query a version or an update", () => {
  for (const f of files(join(ROOT, "apps/desktop/src-tauri/src"))) {
    if (!f.endsWith(".rs")) continue;
    assert.doesNotMatch(readFileSync(f, "utf8"), /check_for_update|updater|releases\/latest|api\.github\.com/i, f);
  }
  for (const f of files(join(ROOT, "apps/ui/src"))) {
    if (!/\.(ts|svelte)$/.test(f) || /\.test\.ts$/.test(f)) continue;
    assert.doesNotMatch(readFileSync(f, "utf8"), /checkForUpdate|releases\/latest|api\.github\.com\/repos/i, f);
  }
});
