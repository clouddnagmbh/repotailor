// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Sets the product version everywhere in one go (the release commit, RELEASING.md) or checks that
// all places agree. Does not commit and does not tag.
//
// Usage: node scripts/release/bump.mjs <version> [--dry-run]   set Cargo.toml, tauri.conf.json and the package.json files
//        node scripts/release/bump.mjs --check                 fail unless every place carries the same version
// Afterwards run `cargo update --workspace` (refreshes the workspace members in Cargo.lock) and
// `npm install --package-lock-only --ignore-scripts`, then the local gate.

import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

import { ROOT, VERSION_FILES, VERSION_RE, agreedVersion, withVersion } from "./lib.mjs";

function main() {
  const args = process.argv.slice(2);
  if (args.includes("--check")) {
    console.log(`all places carry ${agreedVersion(ROOT, VERSION_FILES)}`);
    return;
  }
  const version = args.find((a) => !a.startsWith("--"));
  if (!version || !VERSION_RE.test(version)) throw new Error("usage: bump.mjs <version> [--dry-run] | --check");
  const dryRun = args.includes("--dry-run");
  for (const { file } of VERSION_FILES) {
    const path = join(ROOT, file);
    const text = readFileSync(path, "utf8");
    const next = withVersion(file, text, version);
    console.log(`${dryRun ? "[dry run] " : ""}${file}: ${next === text ? "already" : "->"} ${version}`);
    if (!dryRun && next !== text) writeFileSync(path, next);
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    main();
  } catch (e) {
    console.error(`bump: ${e.message}`);
    process.exit(1);
  }
}
