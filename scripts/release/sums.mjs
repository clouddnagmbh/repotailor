// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Writes SHA256SUMS for the three installers of a release (wave 4, strand H) and fails if one is
// missing. The sums are not signed with GPG (decided: left out for 1.0); the macOS file carries its
// Apple notarization, the Windows files their Authenticode signature.
//
// Usage: node scripts/release/sums.mjs <version> [--dir <folder>]   (default folder: target/release-dist)

import { existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import { artifacts } from "./config.mjs";
import { ROOT, VERSION_RE, parseArgs, writeSums } from "./lib.mjs";

function main() {
  const [version, ...rest] = process.argv.slice(2);
  if (!version || !VERSION_RE.test(version)) throw new Error("usage: sums.mjs <version> [--dir <folder>] [--available]");
  const args = parseArgs(rest, { dir: "value", available: "flag" });
  const dir = resolve(ROOT, args.dir ?? "target/release-dist");
  const missing = artifacts(version).filter((f) => f !== "SHA256SUMS" && !existsSync(join(dir, f)));
  // Without --available every installer must be there; with it, the missing ones are named and left out.
  if (missing.length > 0 && !args.available) throw new Error(`missing in ${dir}: ${missing.join(", ")}`);
  if (missing.length > 0) console.error(`left out (not built yet): ${missing.join(", ")}`);
  process.stdout.write(writeSums(dir, version, { available: Boolean(args.available) }));
  console.log(`written: ${join(dir, "SHA256SUMS")}`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    main();
  } catch (e) {
    console.error(`sums: ${e.message}`);
    process.exit(1);
  }
}
