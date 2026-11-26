// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Measures the budgets that have a measurement on this machine and writes perf/results.json
// (and perf/report.json with the details). Then check with scripts/check-perf-budgets.mjs.
//
// Usage: node scripts/perf/run.mjs [--only desktop] [--runs N] [--binary PATH] [--check]
//   desktop   cold_start, idle_memory: the release build of apps/desktop (wave 0, strand G2)
// --check runs the budget gate afterwards (`--require-all --release` for the release gates).

import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { measureDesktop } from "./desktop.mjs";

const ROOT = fileURLToPath(new URL("../..", import.meta.url));
const PARTS = ["desktop"];

export function defaultBinary(platform = process.platform) {
  return resolve(ROOT, "target", "release", platform === "win32" ? "gt-desktop.exe" : "gt-desktop");
}

export function parseArgs(argv) {
  const opts = { only: [...PARTS], runs: 10, binary: defaultBinary(), check: false };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--only") opts.only = argv[++i].split(",");
    else if (a === "--runs") opts.runs = Number(argv[++i]);
    else if (a === "--binary") opts.binary = resolve(argv[++i]);
    else if (a === "--check") opts.check = true;
    else throw new Error(`unknown argument ${a}`);
  }
  const unknown = opts.only.filter((p) => !PARTS.includes(p));
  if (unknown.length > 0) throw new Error(`unknown part(s): ${unknown.join(", ")} (known: ${PARTS.join(", ")})`);
  if (!(opts.runs >= 2)) throw new Error("--runs needs at least 2 (the first is a warm-up)");
  return opts;
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const resultsPath = resolve(ROOT, "perf/results.json");
  const results = existsSync(resultsPath) ? JSON.parse(readFileSync(resultsPath, "utf8")) : {};
  const report = { platform: process.platform, measuredAt: new Date().toISOString(), parts: {} };
  if (opts.only.includes("desktop")) {
    console.log(`desktop: ${opts.binary}, ${opts.runs} starts, reopening this repository`);
    const r = await measureDesktop({ binary: opts.binary, repo: ROOT, runs: opts.runs });
    results.cold_start = r.cold_start;
    if (r.idle_memory !== undefined) results.idle_memory = r.idle_memory;
    report.parts.desktop = r.details;
    console.log(`desktop: cold_start ${r.cold_start} ms, idle_memory ${r.idle_memory} MB`);
  }
  writeFileSync(resultsPath, `${JSON.stringify(results, null, 2)}\n`);
  writeFileSync(resolve(ROOT, "perf/report.json"), `${JSON.stringify(report, null, 2)}\n`);
  if (opts.check) {
    const gate = spawnSync(process.execPath, [resolve(ROOT, "scripts/check-perf-budgets.mjs"), "--require-all", "--release"], {
      cwd: ROOT,
      stdio: "inherit",
    });
    process.exit(gate.status ?? 1);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  main().catch((e) => {
    console.error(e.message);
    process.exit(1);
  });
}
