// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `snapshot_write` (perf/README.md): a time machine snapshot of a working copy with 100 changed
// files, release example crates/rpt-app/examples/perf_snapshot.rs, median of 9. The fixture is
// made with the Git command line (2 000 tracked files in 20 folders; 90 changed in `c/`, 10 new
// in `n/`); the example gives the changed files new contents before every run, so each
// snapshot writes 100 new blobs, a tree and a commit and sets its ref.

import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { devNull, tmpdir } from "node:os";
import { join } from "node:path";

const RUNS = 9;
const TRACKED = 2000;
const MODIFIED = 90;
const NEW = 10;
const GIT_ENV = {
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_CONFIG_GLOBAL: devNull,
  GIT_AUTHOR_NAME: "Perf",
  GIT_AUTHOR_EMAIL: "perf@example.com",
  GIT_COMMITTER_NAME: "Perf",
  GIT_COMMITTER_EMAIL: "perf@example.com",
};

const round = (v) => Math.round(v * 10) / 10;

function git(cwd, ...args) {
  execFileSync("git", args, { cwd, env: { ...process.env, ...GIT_ENV }, stdio: ["ignore", "ignore", "inherit"] });
}

/** The fixture: `TRACKED` committed files, of which `MODIFIED` (in `c/`) are then changed, and `NEW` untracked ones (in `n/`). */
export function makeSnapshotRepository(dir) {
  git(dir, "init", "-q", "-b", "main");
  mkdirSync(join(dir, "c"));
  mkdirSync(join(dir, "n"));
  for (let i = 0; i < TRACKED; i++) {
    if (i < MODIFIED) {
      writeFileSync(join(dir, "c", `f${i}.txt`), `line ${i}\n`.repeat(40));
    } else {
      const folder = join(dir, `d${i % 20}`);
      mkdirSync(folder, { recursive: true });
      writeFileSync(join(folder, `f${i}.txt`), `line ${i}\n`.repeat(40));
    }
  }
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "fixture");
  for (let i = 0; i < NEW; i++) writeFileSync(join(dir, "n", `new${i}.txt`), `new ${i}\n`);
}

/**
 * @param {{ root: string }} ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureSnapshot({ root }) {
  const dir = mkdtempSync(join(tmpdir(), "rpt-perf-snapshot-"));
  try {
    makeSnapshotRepository(dir);
    const expected = String(MODIFIED + NEW);
    const cargo = ["run", "--release", "--locked", "-q", "-p", "rpt-app", "--example", "perf_snapshot", "--", dir, String(RUNS), expected];
    console.log(`$ cargo ${cargo.join(" ")}`);
    const run = spawnSync("cargo", cargo, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 1 << 20 });
    if (run.status !== 0) throw new Error(`perf_snapshot failed (${run.status})`);
    const r = JSON.parse(run.stdout.trim().split("\n").at(-1));
    return {
      results: { snapshot_write: round(r.median_ms) },
      details: { tracked: TRACKED, changed: r.files, runs_ms: r.runs_ms.map(round) },
    };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
