// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Product principle 2 (no account, ever): the Free build knows no CloudDNA service. Fails if the
// shipped files (the desktop binary and the embedded frontend) contain a CloudDNA host or the
// licence endpoint. The network side (a start with an empty profile talks to nobody) follows
// with the first network code (tk-net, strand K4).
//
// Usage: node scripts/check-no-vendor-hosts.mjs [file-or-folder...]
//   default: target/release/rpt-desktop(.exe) and apps/desktop/dist

import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const ROOT = fileURLToPath(new URL("..", import.meta.url));

/** What must never appear: CloudDNA domains and the licence service. */
export const FORBIDDEN = [/clouddna\.(at|com|de|io|dev)/i, /license\.clouddna/i, /smartassistant\.[a-z]+/i];

function* files(path) {
  if (statSync(path).isDirectory()) {
    for (const name of readdirSync(path)) yield* files(join(path, name));
  } else {
    yield path;
  }
}

/** Returns [{ file, match }] for every forbidden host found in `paths`. */
export function scan(paths) {
  const hits = [];
  for (const path of paths) {
    for (const file of files(path)) {
      const text = readFileSync(file).toString("latin1");
      for (const re of FORBIDDEN) {
        const m = text.match(re);
        if (m) hits.push({ file, match: m[0] });
      }
    }
  }
  return hits;
}

function main() {
  const args = process.argv.slice(2);
  const exe = process.platform === "win32" ? "rpt-desktop.exe" : "rpt-desktop";
  const paths = (args.length > 0 ? args : [join("target", "release", exe), join("apps", "desktop", "dist")]).map((p) => resolve(ROOT, p));
  const missing = paths.filter((p) => !existsSync(p));
  if (missing.length > 0) {
    console.error(`not found (build first: npm run build -w apps/desktop): ${missing.join(", ")}`);
    process.exit(2);
  }
  const hits = scan(paths);
  if (hits.length > 0) {
    console.error("Vendor hosts in the Free build (product principle 2):");
    for (const h of hits) console.error(`  ${h.file}: ${h.match}`);
    process.exit(1);
  }
  console.log(`no vendor hosts: ${paths.length} path(s) scanned`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  main();
}
