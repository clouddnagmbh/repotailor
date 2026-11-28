// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `conflict_forecast` (perf/README.md): the in-memory merge forecast of a branch with 1000 changed
// files against its upstream, release example crates/rpt-app/examples/perf_forecast.rs (the
// radar's shipped path, `rpt_app::radar::compute`), median of 9.
//
// The fixture is made with `git fast-import` in a temporary folder (the only place the real
// `git` runs besides tests) and deleted afterwards: 5000 files of 12 lines in nested folders on
// `main`; the branch `feature` changes files 0-999, its upstream `origin/feature` changes files
// 900-1899. Of the 100 files both change, 50 change the same line (conflicts) and 50 another one
// (clean three-way merges). `origin/main` is `main` (the default branch, up to date). The remote's
// URL points nowhere: the radar never contacts it.

import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { devNull, tmpdir } from "node:os";
import { join } from "node:path";

export const FILES = 5000;
export const OURS = [0, 1000];
export const THEIRS = [900, 1900];
export const CONFLICTS = 50;
export const BOTH = 100;

const GIT_ENV = {
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_CONFIG_GLOBAL: devNull,
  GIT_AUTHOR_NAME: "Perf",
  GIT_AUTHOR_EMAIL: "perf@example.com",
  GIT_COMMITTER_NAME: "Perf",
  GIT_COMMITTER_EMAIL: "perf@example.com",
};

const round = (v) => Math.round(v * 10) / 10;

export function pathOf(i) {
  const leaf = Math.floor(i / 25);
  return `d${Math.floor(leaf / 10)}/e${leaf % 10}/file-${i}.txt`;
}

/** The text of file `i`, with line `line` (1-based) replaced by `text`. */
export function content(i, line = 0, text = "") {
  let out = "";
  for (let n = 1; n <= 12; n++) out += n === line ? `${text}\n` : `file ${i} line ${n}\n`;
  return out;
}

function blob(path, data) {
  return `M 100644 inline ${path}\ndata ${Buffer.byteLength(data)}\n${data}\n`;
}

function commit(ref, mark, from, message, files) {
  let out = `commit ${ref}\nmark :${mark}\ncommitter Perf <perf@example.com> ${1_700_000_000 + mark} +0000\n`;
  out += `data ${Buffer.byteLength(message)}\n${message}\n`;
  if (from !== null) out += `from :${from}\n`;
  return out + files.join("");
}

/** The `git fast-import` stream of the fixture. */
export function stream() {
  const base = [];
  for (let i = 0; i < FILES; i++) base.push(blob(pathOf(i), content(i)));
  const ours = [];
  for (let i = OURS[0]; i < OURS[1]; i++) ours.push(blob(pathOf(i), content(i, 2, `ours ${i}`)));
  const theirs = [];
  const conflictEnd = THEIRS[0] + CONFLICTS;
  for (let i = THEIRS[0]; i < THEIRS[1]; i++) {
    const line = i < conflictEnd ? 2 : 11;
    theirs.push(blob(pathOf(i), content(i, line, `theirs ${i}`)));
  }
  return [
    commit("refs/heads/main", 1, null, "base", base),
    commit("refs/heads/feature", 2, 1, "our 1000 files", ours),
    commit("refs/remotes/origin/feature", 3, 1, "their 1000 files", theirs),
    "reset refs/remotes/origin/main\nfrom :1\n\n",
    "done\n",
  ].join("");
}

function git(dir, ...args) {
  const r = spawnSync("git", ["-C", dir, ...args], { env: { ...process.env, ...GIT_ENV }, stdio: ["ignore", "pipe", "inherit"] });
  if (r.status !== 0) throw new Error(`git ${args.join(" ")} failed`);
  return r.stdout.toString();
}

/** Makes the fixture in `dir`. */
export async function makeForecastRepository(dir) {
  const init = spawnSync("git", ["init", "--quiet", "--initial-branch=main", dir], { stdio: "inherit" });
  if (init.status !== 0) throw new Error("git init failed");
  await new Promise((resolve, reject) => {
    const proc = spawn("git", ["-C", dir, "fast-import", "--quiet", "--done"], {
      env: { ...process.env, ...GIT_ENV },
      stdio: ["pipe", "inherit", "inherit"],
    });
    proc.on("error", reject);
    proc.on("exit", (code) => (code === 0 ? resolve() : reject(new Error(`git fast-import exited with ${code}`))));
    proc.stdin.end(stream());
  });
  git(dir, "remote", "add", "origin", "https://example.invalid/never-contacted.git");
  git(dir, "symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main");
  git(dir, "checkout", "-q", "feature");
  git(dir, "branch", "-q", "--set-upstream-to=origin/feature", "feature");
  // Let the index age past the second its files were written in (Git's "racy" rule), then
  // refresh it the way any `git status` does.
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 2000);
  git(dir, "status", "--porcelain");
}

/** Runs the release example; returns its last stdout line, parsed. */
function runExample(root, args) {
  const cargo = ["run", "--release", "--locked", "-q", "-p", "rpt-app", "--example", "perf_forecast", "--", ...args];
  console.log(`$ cargo ${cargo.join(" ")}`);
  const run = spawnSync("cargo", cargo, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 1 << 20 });
  if (run.status !== 0) throw new Error("perf_forecast failed");
  return JSON.parse(run.stdout.trim().split("\n").pop());
}

/**
 * @param {{ root: string }} ctx
 * @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>}
 */
export async function measureForecast({ root }) {
  console.log(`forecast: ${FILES} files, a branch with ${OURS[1] - OURS[0]} changed files against its upstream`);
  const dir = mkdtempSync(join(tmpdir(), "rpt-perf-forecast-"));
  try {
    const repo = join(dir, "repo");
    const made = Date.now();
    await makeForecastRepository(repo);
    const fixtureMs = Date.now() - made;
    const r = runExample(root, [repo, "9", String(CONFLICTS), String(BOTH)]);
    return {
      results: { conflict_forecast: round(r.median_ms) },
      details: {
        files: FILES,
        changed: OURS[1] - OURS[0],
        conflicts: r.conflicts,
        both: r.files,
        targets: r.targets,
        runs_ms: r.runs_ms.map(round),
        fixture_ms: fixtureMs,
      },
    };
  } finally {
    rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  }
}
