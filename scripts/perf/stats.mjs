// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `stats_activity` (perf/README.md): the activity statistics of a repository with 100 000
// commits through the shipped service, release example crates/rpt-app/examples/perf_stats.rs,
// median of 5. The fixture is the 100 000-commit repository of `git_graph_large`
// (`makeGraphRepository`, real `git fast-import`, only here and deleted afterwards).

import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { COMMITS, makeGraphRepository } from "./git.mjs";

const round = (v) => Math.round(v * 10) / 10;

/**
 * @param {{ root: string, commits?: number, profile?: string[] }} ctx `commits` and `profile`
 *   (default `--release`) let a developer try the part on a smaller repository in a debug build.
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureStats({ root, commits = COMMITS, profile = ["--release"] }) {
  console.log(`stats: activity of a repository with ${commits} commits`);
  const dir = mkdtempSync(join(tmpdir(), "rpt-perf-stats-"));
  try {
    const repo = join(dir, "repo");
    const made = Date.now();
    await makeGraphRepository(repo, commits);
    const fixtureMs = Date.now() - made;
    const cargo = ["run", ...profile, "--locked", "-q", "-p", "rpt-app", "--example", "perf_stats", "--", repo, "5"];
    console.log(`$ cargo ${cargo.join(" ")}`);
    const run = spawnSync("cargo", cargo, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 1 << 20 });
    if (run.status !== 0) throw new Error("perf_stats failed");
    const r = JSON.parse(run.stdout.trim().split("\n").pop());
    // The history of HEAD: the fixture's side branches are not in it, the rest is.
    if (r.total < commits * 0.9 || r.total > commits) throw new Error(`the statistics count ${r.total} commits of ${commits}`);
    return {
      results: { stats_activity: round(r.median_ms) },
      details: { commits, days: r.days, runs_ms: r.runs_ms.map(round), fixture_ms: fixtureMs },
    };
  } finally {
    rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  }
}
