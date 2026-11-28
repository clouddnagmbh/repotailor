// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

import { parseBudgets } from "../check-perf-budgets.mjs";
import { ROOT } from "./lib.mjs";
import { renderMarkdown } from "./md.mjs";
import { benchmarkRows, buildSite, checkSite } from "./website.mjs";

const budgets = parseBudgets(readFileSync(join(ROOT, "perf/budgets.toml"), "utf8"));

test("the benchmark page shows every metric with budget and the worse measured value", () => {
  const results = { macos: { cold_start: 400, idle_memory: 120 }, windows: { cold_start: 480, idle_memory: 160 } };
  const rows = benchmarkRows(budgets, results);
  assert.equal(rows.length, Object.keys(budgets).length);
  const cold = rows.find((r) => r.name === "cold_start");
  assert.equal(cold.worst, 480);
  assert.equal(cold.status, "within budget");
  assert.equal(rows.find((r) => r.name === "idle_memory").status, "over budget");
  assert.equal(rows.find((r) => r.name === "git_status_large").status, "not measured");
  const files = buildSite({ version: "1.0.0", budgets, results });
  for (const name of Object.keys(budgets)) assert.ok(files["benchmark.html"].includes(`id="${name}"`), name);
  assert.deepEqual(checkSite(files, budgets), []);
});

test("the site builds clean: no script, no third-party request", () => {
  const files = buildSite({ version: "1.0.0", budgets, results: { macos: null, windows: null } });
  assert.deepEqual(checkSite(files, budgets), []);
  assert.ok(Object.keys(files).includes("docs/installation.html"));
  assert.match(files["download.html"], /releases\/download\/v1\.0\.0\/RepoTailor_1\.0\.0_macos_universal\.dmg/);
  const css = readFileSync(join(ROOT, "website/assets/style.css"), "utf8");
  assert.doesNotMatch(css, /@import|url\(|https?:/i);
});

test("an external reference or a script fails the check; a link to github.com does not", () => {
  const files = buildSite({ version: "1.0.0", budgets, results: {} });
  const bad = { ...files, "index.html": files["index.html"] + '<img src="https://cdn.example.org/x.png"><a href="https://example.org/">x</a><script>1</script><link rel="stylesheet" href="//fonts.googleapis.com/css">' };
  const problems = checkSite(bad, budgets);
  assert.equal(problems.filter((p) => /external/.test(p)).length, 3);
  assert.ok(problems.some((p) => /<script>/.test(p)));
  assert.deepEqual(checkSite({ ...files, "x.html": '<a href="https://github.com/clouddnagmbh/repotailor">ok</a>' }, budgets), []);
});

test("a metric missing from the benchmark page fails the build", () => {
  const files = buildSite({ version: "1.0.0", budgets, results: {} });
  const broken = { ...files, "benchmark.html": files["benchmark.html"].replace('id="rebase_100"', 'id="x"') };
  assert.ok(checkSite(broken, budgets).some((p) => p.includes("rebase_100")));
});

test("a release build needs every metric on both platforms", () => {
  const files = buildSite({ version: "1.0.0", budgets, results: {} });
  const problems = checkSite(files, budgets, { requireMeasured: true, results: { macos: { cold_start: 1 }, windows: null } });
  assert.ok(problems.some((p) => p.includes("cold_start has no value for windows")));
  assert.ok(problems.some((p) => p.includes("idle_memory has no value for macos")));
});

test("Markdown is escaped and rewritten", () => {
  const { html, title } = renderMarkdown("# T `x`\n\nA <b>tag</b> & [link](other.md#a) and **bold**.\n\n- one\n- two\n\n| a | b |\n| --- | --- |\n| 1 | x\\|y |\n\n```\n<script>\n```\n", { rewrite: (u) => u.replace(".md", ".html") });
  assert.equal(title, "T x");
  assert.match(html, /&lt;b&gt;tag&lt;\/b&gt; &amp;/);
  assert.match(html, /<a href="other\.html#a">link<\/a>/);
  assert.match(html, /<li>two<\/li>/);
  assert.match(html, /<td>x\|y<\/td>/);
  assert.doesNotMatch(html, /<script>/);
});
