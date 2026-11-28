// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `commit_keystrokes` (perf/README.md): the Playwright test apps/dev/e2e/keystrokes.spec.ts counts
// the keys from app start to a commit on the mock backend (the last repository reopens, typing
// the message does not count) and writes the count to RPT_PERF_OUT. The count does not depend on
// the machine, so one run is the measurement.

import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/**
 * @param {{ root: string }} ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureKeystrokes({ root }) {
  const out = mkdtempSync(join(tmpdir(), "rpt-perf-keystrokes-"));
  try {
    const args = ["playwright", "test", "e2e/keystrokes.spec.ts", "--reporter=list"];
    console.log(`$ npx ${args.join(" ")}`);
    const run = spawnSync("npx", args, { cwd: join(root, "apps/dev"), stdio: "inherit", env: { ...process.env, RPT_PERF_OUT: out } });
    if (run.status !== 0) throw new Error("the keystroke measurement failed");
    const r = JSON.parse(readFileSync(join(out, "commit-keystrokes.json"), "utf8"));
    if (!Number.isInteger(r.commit_keystrokes)) throw new Error("the keystroke measurement wrote no count");
    return { results: { commit_keystrokes: r.commit_keystrokes }, details: { path: "⌘/Ctrl+Enter, type the message, ⌘/Ctrl+Enter" } };
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}
