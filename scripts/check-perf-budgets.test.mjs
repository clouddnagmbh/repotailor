// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RequestTailor Authors
// Copyright 2026 The GitTailor Authors

import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { evaluate, parseBudgets } from "./check-perf-budgets.mjs";

const budgets = parseBudgets(readFileSync(new URL("../perf/budgets.toml", import.meta.url), "utf8"));
const ROOT = fileURLToPath(new URL("..", import.meta.url));
const SCRIPT = fileURLToPath(new URL("./check-perf-budgets.mjs", import.meta.url));

test("budgets.toml carries the product budgets", () => {
  // Taken over from RequestTailor.
  assert.equal(budgets.cold_start.max, 500);
  assert.equal(budgets.idle_memory.max, 150);
  assert.equal(budgets.cold_start.unit, "ms");
  assert.equal(budgets.git_graph_large.max, 1500);
  assert.equal(budgets.git_status_large.max, 300);
  assert.equal(budgets.git_graph_native.max, 1500);
  assert.equal(budgets.git_status_large.pending, undefined);
  assert.equal(budgets.git_graph_large.pending, undefined);
  assert.equal(budgets.git_graph_frame.pending, undefined);
  assert.equal(budgets.git_graph_frame.max, 20);
  // New in GitTailor (IMPLEMENTIERUNG.md, section 7).
  assert.equal(budgets.commit_keystrokes.max, 3);
  assert.equal(budgets.repo_switch.max, 150);
  assert.equal(budgets.snapshot_write.max, 200);
  assert.equal(budgets.conflict_forecast.max, 500);
  assert.equal(budgets.rebase_100.max, 2000);
  assert.equal(budgets.large_diff_frame.max, 20);
});

test("a pending budget is not required yet, but a measured value must hold", () => {
  const pending = parseBudgets('[metrics.x]\nunit = "ms"\npending = "wave 15, strand B"\nmax = 10\n');
  assert.equal(evaluate(pending, {})[0].status, "pending");
  assert.equal(evaluate(pending, {})[0].pending, "wave 15, strand B");
  assert.equal(evaluate(pending, { x: 10 })[0].status, "ok");
  assert.equal(evaluate(pending, { x: 11 })[0].status, "over");
});

test("measurements at or under budget pass, over budget fails", () => {
  const rows = evaluate(budgets, { cold_start: 500, idle_memory: 151 });
  const status = Object.fromEntries(rows.map((r) => [r.name, r.status]));
  assert.equal(status.cold_start, "ok");
  assert.equal(status.idle_memory, "over");
  assert.equal(status.rebase_100, "not measured");
  assert.equal(status.large_diff_frame, "pending");
});

test("results for metrics without a budget are rejected", () => {
  assert.throws(() => evaluate(budgets, { startup: 1 }), /unknown metrics/);
  assert.throws(() => evaluate(budgets, [1]), /must be an object/);
});

test("a metric without a numeric max is rejected", () => {
  assert.throws(() => parseBudgets('[metrics.x]\nunit = "ms"\n'), /numeric max/);
  assert.throws(() => parseBudgets("[metrics.x]\nmax = fast\n"), /not a number/);
});

/** Every budget of budgets.toml as already measured: `pending` removed. */
const MEASURED = readFileSync(new URL("../perf/budgets.toml", import.meta.url), "utf8").replace(/^pending = .*$/gm, "");

/**
 * Runs the gate as CI does, on `results` written to a temporary file. With `budgetsText`, the
 * gate runs in a temporary root whose perf/budgets.toml is that text.
 */
function gate(results, args = [], budgetsText = null) {
  const dir = mkdtempSync(join(tmpdir(), "gt-perf-gate-"));
  try {
    const file = join(dir, "results.json");
    writeFileSync(file, JSON.stringify(results));
    let cwd = ROOT;
    if (budgetsText !== null) {
      mkdirSync(join(dir, "perf"));
      writeFileSync(join(dir, "perf", "budgets.toml"), budgetsText);
      cwd = dir;
    }
    return spawnSync(process.execPath, [SCRIPT, file, ...args], { cwd, encoding: "utf8" });
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

/** One value under budget for every metric. */
const ALL_OK = Object.fromEntries(Object.entries(budgets).map(([name, b]) => [name, b.max]));

test("gate: every budget met and measured passes with --require-all", () => {
  assert.equal(gate(ALL_OK, ["--require-all"], MEASURED).status, 0);
  assert.equal(gate(ALL_OK, ["--require-all"]).status, 0);
});

test("gate: cold_start and idle_memory are release gates: reported on CI, failing with --release", () => {
  assert.equal(budgets.cold_start.gate, "release");
  assert.equal(budgets.idle_memory.gate, "release");
  for (const [metric, value] of [["cold_start", 501], ["idle_memory", 150.1]]) {
    const ci = gate({ ...ALL_OK, [metric]: value }, ["--require-all"], MEASURED);
    assert.equal(ci.status, 0, ci.stderr);
    assert.match(ci.stdout, new RegExp(`REPORT ONLY \\(release gate\\): ${metric}`));
    const rel = gate({ ...ALL_OK, [metric]: value }, ["--require-all", "--release"], MEASURED);
    assert.equal(rel.status, 1, rel.stdout);
    assert.match(rel.stderr, new RegExp(metric));
  }
  // Missing: ignored on CI, required with --release.
  const { cold_start: _gone, ...without } = ALL_OK;
  assert.equal(gate(without, ["--require-all"], MEASURED).status, 0);
  assert.equal(gate(without, ["--require-all", "--release"], MEASURED).status, 1);
  assert.equal(gate(ALL_OK, ["--require-all", "--release"], MEASURED).status, 0);
});

test("gate: an exceeded budget fails the build, with or without --require-all", () => {
  for (const [metric, b] of Object.entries(budgets)) {
    if (b.gate === "release") continue;
    for (const args of [[], ["--require-all"]]) {
      const r = gate({ ...ALL_OK, [metric]: b.max + 0.1 }, args);
      assert.equal(r.status, 1, `${metric} ${args.join(" ")}`);
      assert.match(r.stderr, new RegExp(`FAILED: ${metric}`));
    }
  }
});

test("gate: a missing measurement fails with --require-all only", () => {
  const { rebase_100: _gone, ...partial } = ALL_OK;
  const strict = gate(partial, ["--require-all"], MEASURED);
  assert.equal(strict.status, 1);
  assert.match(strict.stderr, /FAILED: rebase_100/);
  assert.equal(gate(partial, [], MEASURED).status, 0);
  // A value that is not a number counts as missing.
  assert.equal(gate({ ...ALL_OK, rebase_100: "fast" }, ["--require-all"], MEASURED).status, 1);
});

test("gate: no results file at all fails with --require-all once a budget is measured", () => {
  const r = spawnSync(process.execPath, [SCRIPT, join(tmpdir(), "gt-perf-none", "results.json"), "--require-all"], {
    cwd: ROOT,
    encoding: "utf8",
  });
  // Wave 0 starts with every budget pending, so today the real budgets pass without results.
  const anyMeasured = Object.values(budgets).some((b) => typeof b.pending !== "string" && b.gate !== "release");
  assert.equal(r.status, anyMeasured ? 1 : 0);
  const dir = mkdtempSync(join(tmpdir(), "gt-perf-none-"));
  try {
    mkdirSync(join(dir, "perf"));
    writeFileSync(join(dir, "perf", "budgets.toml"), MEASURED);
    const strict = spawnSync(process.execPath, [SCRIPT, join(dir, "missing.json"), "--require-all"], { cwd: dir, encoding: "utf8" });
    assert.equal(strict.status, 1);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("gate: pending budgets do not fail --require-all until measured, then they hold", () => {
  const pending = Object.entries(budgets).filter(([, b]) => typeof b.pending === "string").map(([n]) => n);
  const others = Object.fromEntries(Object.entries(ALL_OK).filter(([n]) => !pending.includes(n)));
  assert.equal(gate(others, ["--require-all"]).status, 0);
  // Release gates only report on CI, also when measured over budget (tested above).
  for (const name of pending.filter((n) => budgets[n].gate !== "release")) {
    const over = gate({ ...others, [name]: budgets[name].max + 1 }, ["--require-all"]);
    assert.equal(over.status, 1, name);
    assert.match(over.stderr, new RegExp(`FAILED: ${name}`));
  }
});
