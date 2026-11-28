// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `rebase_100` (perf/README.md): a rebase of 100 commits without conflicts, including the backup
// ref, release example crates/rpt-app/examples/perf_rebase.rs (the shipped path,
// `rpt_app::rebase`), median of 5. The fixture is made with the Git command line: `main` with
// 500 files in 10 folders and one more commit, `feat` from the commit before with 100 commits,
// each changing one of its own files (so no step conflicts and no commit keeps its id).

import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { devNull, tmpdir } from "node:os";
import { join } from "node:path";

const RUNS = 5;
const FILES = 500;
const COMMITS = 100;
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

/** The fixture: `main` one commit ahead of the fork point, `feat` `COMMITS` commits ahead of it, checked out. */
export function makeRebaseRepository(dir) {
  git(dir, "init", "-q", "-b", "main");
  git(dir, "config", "user.name", "Perf");
  git(dir, "config", "user.email", "perf@example.com");
  for (let i = 0; i < FILES; i++) {
    const folder = join(dir, `d${i % 10}`);
    mkdirSync(folder, { recursive: true });
    writeFileSync(join(folder, `f${i}.txt`), `line ${i}\n`.repeat(40));
  }
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "fixture");
  git(dir, "checkout", "-q", "-b", "feat");
  for (let i = 0; i < COMMITS; i++) {
    writeFileSync(join(dir, `d${i % 10}`, `f${i}.txt`), `changed on feat ${i}\n`.repeat(40));
    git(dir, "commit", "-q", "-a", "-m", `feat ${i}`);
  }
  git(dir, "checkout", "-q", "main");
  writeFileSync(join(dir, "d9", `f${FILES - 1}.txt`), "changed on main\n");
  git(dir, "commit", "-q", "-a", "-m", "main moves on");
  git(dir, "checkout", "-q", "feat");
}

/**
 * @param {{ root: string }} ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureRebase({ root }) {
  const dir = mkdtempSync(join(tmpdir(), "rpt-perf-rebase-"));
  try {
    makeRebaseRepository(dir);
    const cargo = ["run", "--release", "--locked", "-q", "-p", "rpt-app", "--example", "perf_rebase", "--", dir, String(RUNS)];
    console.log(`$ cargo ${cargo.join(" ")}`);
    const run = spawnSync("cargo", cargo, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 1 << 20 });
    if (run.status !== 0) throw new Error(`perf_rebase failed (${run.status})`);
    const r = JSON.parse(run.stdout.trim().split("\n").at(-1));
    return {
      results: { rebase_100: round(r.median_ms) },
      details: { files: FILES, commits: r.commits, runs_ms: r.runs_ms.map(round) },
    };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
