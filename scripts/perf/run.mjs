// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Measures the budgets that have a measurement on this machine and writes perf/results.json
// (and perf/report.json with the details). Then check with scripts/check-perf-budgets.mjs.
//
// Usage: node scripts/perf/run.mjs [--only desktop,status,graph,graph-view,switch,keystrokes,snapshot,forecast,rebase,large-diff,stats,viz-map,sync-popover,palette] [--runs N] [--binary PATH] [--check]
//   desktop   cold_start, idle_memory: the release build of apps/desktop (wave 0, strand G2)
//   status    git_status_large: 50 000 files, 100 changed, rpt_app::git::read (./git.mjs)
//   graph     git_graph_native: first page of 100 000 commits, rpt_app::git::read (./git.mjs)
//   graph-view  git_graph_large (= git_graph_native + first rows on screen) and git_graph_frame:
//             Playwright in apps/dev on the mock with the kit's synthetic history (./graph-view.mjs);
//             needs git_graph_native from `graph` in the same run or in perf/results.json
//   switch    repo_switch: native reads plus the shell's drawing on the mock, in Chrome (./switch.mjs)
//   keystrokes  commit_keystrokes: Playwright in apps/dev on the mock (./keystrokes.mjs)
//   snapshot  snapshot_write: a time machine snapshot, natively (./snapshot.mjs; wave 2, strand A)
//   stats     stats_activity: the activity statistics of 100 000 commits, natively (./stats.mjs; wave 8, strand E)
//   viz-map   viz_branch_map: the branch map with 500 branches until drawn, in Chrome (./viz-map.mjs; wave 8, strand E)
//   forecast  conflict_forecast: the conflict radar's merge in memory, natively (./forecast.mjs; wave 2, strand D)
//   rebase    rebase_100: a rebase of 100 commits, natively (./rebase.mjs; wave 3, strand A)
//   palette    palette_open and branch_switcher: the palette and the branch switcher (./branch-switcher.mjs; wave 8, strand B)
//   large-diff large_diff_frame: scrolling the diff of a 10 MB file (./large-diff.mjs; wave 3, strand G)
//   sync-popover sync_popover: click until the sync popover is drawn (./sync-popover.mjs; wave 8, strand D)
// Without --only every part runs. Each part adds its values to perf/results.json.
// --check runs the budget gate afterwards (`--require-all --release` for the release gates).

import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { measureDesktop } from "./desktop.mjs";
import { measureGraph, measureStatus } from "./git.mjs";
import { measureGraphView } from "./graph-view.mjs";
import { measureSwitch } from "./switch.mjs";
import { measureForecast } from "./forecast.mjs";
import { measureStats } from "./stats.mjs";
import { measureVizMap } from "./viz-map.mjs";
import { measureBranchSwitcher } from "./branch-switcher.mjs";
import { measureLargeDiff } from "./large-diff.mjs";
import { measureSyncPopover } from "./sync-popover.mjs";
import { measureKeystrokes } from "./keystrokes.mjs";
import { measureRebase } from "./rebase.mjs";
import { measureSnapshot } from "./snapshot.mjs";

const ROOT = fileURLToPath(new URL("../..", import.meta.url));
export const PARTS = ["desktop", "status", "graph", "graph-view", "switch", "keystrokes", "snapshot", "forecast", "rebase", "large-diff", "stats", "viz-map", "sync-popover", "palette"];

export function defaultBinary(platform = process.platform) {
  return resolve(ROOT, "target", "release", platform === "win32" ? "rpt-desktop.exe" : "rpt-desktop");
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
  if (opts.only.includes("status")) {
    console.log("status: 50 000 tracked files, 100 changed (fixture build takes a while)");
    const r = await measureStatus({ root: ROOT });
    Object.assign(results, r.results);
    report.parts.status = r.details;
    console.log(`status: git_status_large ${r.results.git_status_large} ms`);
  }
  if (opts.only.includes("graph")) {
    console.log("graph: 100 000 commits (fixture build takes a while)");
    const r = await measureGraph({ root: ROOT });
    Object.assign(results, r.results);
    report.parts.graph = r.details;
    console.log(`graph: git_graph_native ${r.results.git_graph_native} ms`);
  }
  if (opts.only.includes("graph-view")) {
    console.log("graph-view: first rows with 100 000 commits (median of 5), scroll frames with 10 000 (Chrome, mock backend)");
    const r = await measureGraphView({ root: ROOT, nativeMs: results.git_graph_native });
    Object.assign(results, r.results);
    report.parts["graph-view"] = r.details;
    console.log(`graph-view: git_graph_large ${r.results.git_graph_large} ms (native ${r.details.native_ms} + view ${r.details.view_ms}), git_graph_frame ${r.results.git_graph_frame} ms`);
  }
  if (opts.only.includes("switch")) {
    console.log("switch: two repository tabs (native reads, then the shell in Chrome on the mock)");
    const r = await measureSwitch({ root: ROOT });
    Object.assign(results, r.results);
    report.parts.switch = r.details;
    console.log(`switch: repo_switch ${r.results.repo_switch} ms`);
  }
  if (opts.only.includes("keystrokes")) {
    console.log("keystrokes: from app start to a commit (Chrome, mock backend)");
    const r = await measureKeystrokes({ root: ROOT });
    Object.assign(results, r.results);
    report.parts.keystrokes = r.details;
    console.log(`keystrokes: commit_keystrokes ${r.results.commit_keystrokes}`);
  }
  for (const [part, measure] of [
    ["snapshot", measureSnapshot],
    ["forecast", measureForecast],
    ["rebase", measureRebase],
    ["large-diff", measureLargeDiff],
    ["stats", measureStats],
    ["viz-map", measureVizMap],
    ["sync-popover", measureSyncPopover],
    ["palette", measureBranchSwitcher],
  ]) {
    if (!opts.only.includes(part)) continue;
    const r = await measure({ root: ROOT });
    Object.assign(results, r.results);
    report.parts[part] = r.details;
    console.log(`${part}: ${Object.keys(r.results).length ? JSON.stringify(r.results) : `pending (${r.details.pending})`}`);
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
