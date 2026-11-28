// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RequestTailor Authors
// Copyright 2026 The RepoTailor Authors

// `git_status_large` and `git_graph_native` (perf/README.md): synthetic repositories made in a
// temporary folder with the Git command line (the only place the real `git` is allowed besides
// tests), measured by the release builds of `crates/rpt-app/examples/perf_{status,graph}.rs`,
// which go through RepoTailor's own read path (`rpt_app::git::read`). Folders are deleted afterwards.
//
// - Status: 50 000 tracked files in nested folders (25 per folder), then 100 changes: 40
//   modified, 30 new, 30 deleted. The example checks that exactly those 100 files are listed.
// - Graph: 100 000 commits (a main line, feature branches that fork and merge back, octopus
//   merges, a second root), built with `git fast-import`; the example reads the first page of
//   2000 rows. The view part of `git_graph_large` is not measured here (perf/README.md).

import { execFileSync, spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { devNull, tmpdir } from "node:os";
import { join } from "node:path";

export const FILES = 50_000;
export const MODIFIED = 40;
export const NEW = 30;
export const DELETED = 30;
export const COMMITS = 100_000;

const GIT_ENV = {
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_CONFIG_GLOBAL: devNull,
  GIT_AUTHOR_NAME: "Perf",
  GIT_AUTHOR_EMAIL: "perf@example.com",
  GIT_COMMITTER_NAME: "Perf",
  GIT_COMMITTER_EMAIL: "perf@example.com",
};

/** The folder of the `i`-th tracked file: 10 x 10 x 20 folders of 25 files. */
export function folderOf(i) {
  const leaf = Math.floor(i / 25);
  return join(`a${Math.floor(leaf / 200)}`, `b${Math.floor(leaf / 20) % 10}`, `c${leaf % 20}`);
}

export function fileOf(i) {
  return join(folderOf(i), `file-${i}.yml`);
}

function git(cwd, ...args) {
  return execFileSync("git", args, { cwd, env: { ...process.env, ...GIT_ENV }, stdio: ["ignore", "pipe", "inherit"] }).toString();
}

/** Makes the status repository in `dir`; returns how many files differ from `HEAD` afterwards. */
export function makeStatusRepository(dir) {
  git(dir, "init", "-q", "-b", "main");
  for (let i = 0; i < FILES; i++) {
    mkdirSync(join(dir, folderOf(i)), { recursive: true });
    writeFileSync(join(dir, fileOf(i)), `request: ${i}\nurl: https://example.com/${i}\n`);
  }
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "synthetic");
  // Let the index age past the second its files were written in (Git's "racy" rule), then
  // refresh it the way any `git status` does.
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 2000);
  git(dir, "status", "--porcelain");
  for (let i = 0; i < MODIFIED; i++) writeFileSync(join(dir, fileOf(i * 7)), `request: changed ${i}\n`);
  for (let i = 0; i < DELETED; i++) rmSync(join(dir, fileOf(FILES - 1 - i * 3)));
  mkdirSync(join(dir, "fresh", "deep"), { recursive: true });
  for (let i = 0; i < NEW; i++) writeFileSync(join(dir, "fresh", "deep", `new-${i}.yml`), `request: new ${i}\n`);
  return MODIFIED + DELETED + NEW;
}

/** A small seeded PRNG (mulberry32). */
function random(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const PEOPLE = ["Ada Lovelace", "Grace Hopper", "Linus Torvalds", "Margaret Hamilton", "Ken Thompson"];

/**
 * The `git fast-import` stream of a history of `count` commits: a main line, up to six feature
 * branches that fork from it and merge back (some as octopus merges), a second root, a few
 * hundred files of changing content. Yields strings.
 */
export function* fastImport(count, seed = 7) {
  const rnd = random(seed);
  const pick = (list) => list[Math.floor(rnd() * list.length)];
  const start = 1_600_000_000;
  let n = 0;
  const commit = (ref, parents, message) => {
    n++;
    const who = pick(PEOPLE);
    const time = start + n * 60;
    const body = `change ${n} ${(rnd() * 1e9) | 0}\n`;
    const dir = `dir${n % 40}`;
    let out = `commit ${ref}\nmark :${n}\nauthor ${who} <${who.split(" ")[0].toLowerCase()}@example.com> ${time} +0000\n`;
    out += `committer ${who} <${who.split(" ")[0].toLowerCase()}@example.com> ${time} +0000\ndata ${Buffer.byteLength(message)}\n${message}\n`;
    if (parents[0] !== undefined) out += `from :${parents[0]}\n`;
    for (const p of parents.slice(1)) out += `merge :${p}\n`;
    out += `M 100644 inline ${dir}/file${n % 25}.yml\ndata ${Buffer.byteLength(body)}\n${body}\n`;
    return { mark: n, text: out };
  };
  let main = null;
  let docs = null;
  const features = [];
  const chunk = [];
  const emit = (c) => {
    chunk.push(c.text);
    return c.mark;
  };
  main = emit(commit("refs/heads/main", [], "Start"));
  const docsAt = Math.floor(count * 0.3);
  while (n < count) {
    if (docs === null && n >= docsAt) {
      docs = emit(commit("refs/heads/docs", [], "Start the docs"));
    } else if (docs !== null && rnd() < 0.01) {
      docs = emit(commit("refs/heads/docs", [docs], `Docs ${n}`));
    } else {
      const r = rnd();
      if (r < 0.06 && features.length < 6) {
        const f = { name: `refs/heads/feature/${n}`, tip: main };
        f.tip = emit(commit(f.name, [f.tip], `Start feature ${n}`));
        features.push(f);
      } else if (r < 0.32 && features.length > 0) {
        const f = pick(features);
        f.tip = emit(commit(f.name, [f.tip], `Work on ${f.name} ${n}`));
      } else if (r < 0.42 && features.length > 0) {
        const three = features.length >= 3 && rnd() < 0.05;
        const taken = features.splice(0, three ? 3 : 1);
        main = emit(commit("refs/heads/main", [main, ...taken.map((f) => f.tip)], `Merge ${taken.map((f) => f.name).join(", ")}`));
        // A few merged branches stay around as refs (the others are deleted after the merge).
        for (const f of taken) {
          if (n % 25 === 0) chunk.push(`reset ${f.name}\nfrom :${f.tip}\n\n`);
          else chunk.push(`reset ${f.name}\n\n`);
        }
      } else {
        main = emit(commit("refs/heads/main", [main], `Change ${n}`));
      }
    }
    if (chunk.length >= 500) yield chunk.splice(0).join("");
  }
  for (const f of features) chunk.push(`reset ${f.name}\nfrom :${f.tip}\n\n`);
  chunk.push("done\n");
  yield chunk.splice(0).join("");
}

/** Makes the repository in `dir` with `git fast-import`; resolves when it is done. */
export function makeGraphRepository(dir, count = COMMITS) {
  const init = spawnSync("git", ["init", "--quiet", "--initial-branch=main", dir], { stdio: "inherit" });
  if (init.status !== 0) throw new Error("git init failed");
  return new Promise((resolve, reject) => {
    const proc = spawn("git", ["-C", dir, "fast-import", "--quiet", "--done"], { stdio: ["pipe", "inherit", "inherit"] });
    proc.on("error", reject);
    proc.on("exit", (code) => (code === 0 ? resolve() : reject(new Error(`git fast-import exited with ${code}`))));
    const gen = fastImport(count);
    const pump = () => {
      for (;;) {
        const { value, done } = gen.next();
        if (done) return proc.stdin.end();
        if (!proc.stdin.write(value)) return proc.stdin.once("drain", pump);
      }
    };
    pump();
  });
}


/** Runs the release example `name` of rpt-app; returns its last stdout line, parsed. */
function runExample(root, name, args) {
  const cargo = ["run", "--release", "--locked", "-q", "-p", "rpt-app", "--example", name, "--", ...args];
  console.log(`$ cargo ${cargo.join(" ")}`);
  const run = spawnSync("cargo", cargo, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 1 << 20 });
  if (run.status !== 0) throw new Error(`${name} failed`);
  return JSON.parse(run.stdout.trim().split("\n").pop());
}

const round = (v) => Math.round(v * 10) / 10;

/** @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>} */
export async function measureStatus({ root }) {
  const dir = mkdtempSync(join(tmpdir(), "rpt-perf-status-"));
  try {
    const changed = makeStatusRepository(dir);
    const r = runExample(root, "perf_status", [dir, "9", String(changed)]);
    return {
      results: { git_status_large: round(r.median_ms) },
      details: { files: FILES, changed: r.files, runs_ms: r.runs_ms.map(round) },
    };
  } finally {
    rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  }
}

/** The native part of `git_graph_large`: reported as `git_graph_native`. */
export async function measureGraph({ root }) {
  const dir = mkdtempSync(join(tmpdir(), "rpt-perf-graph-"));
  try {
    const repo = join(dir, "repo");
    const made = Date.now();
    await makeGraphRepository(repo);
    const fixtureMs = Date.now() - made;
    const r = runExample(root, "perf_graph", [repo, "5"]);
    if (r.rows < 2000 || !r.more) throw new Error(`the first page has ${r.rows} rows, more: ${r.more}`);
    return {
      results: { git_graph_native: round(r.median_ms) },
      details: { commits: COMMITS, rows: r.rows, runs_ms: r.runs_ms.map(round), fixture_ms: fixtureMs },
    };
  } finally {
    rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  }
}
