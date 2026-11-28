// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `repo_switch` (perf/README.md): the time from clicking another repository tab until the new
// repository's sidebar and changes view are on screen and accept input. Two parts, added up:
//
// - native: what the core reads for a switch (summary, worktrees, branches, remotes, stashes,
//   working copy) on two real repositories (this one and a small synthetic one made with the
//   Git command line), release example `crates/rpt-app/examples/perf_switch.rs`, median of 9;
// - view: the shell on the mock backend in the installed Chrome, 9 switches between two tabs,
//   from the click to the frame in which the sidebar shows the new repository (name, worktrees,
//   changes). The mock answers at once, so this is the cost of drawing and of the shell's own
//   work; the real answers' latency is the native part.

import { execFileSync, spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { devNull, tmpdir } from "node:os";
import { join, resolve } from "node:path";

import { median } from "./desktop.mjs";

const RUNS = 9;
const WARMUP = 2;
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
  return execFileSync("git", args, { cwd, env: { ...process.env, ...GIT_ENV }, stdio: ["ignore", "pipe", "inherit"] }).toString();
}

/** A small repository with a remote, a tag, a stash and a few changes. */
export function makeSmallRepository(dir) {
  git(dir, "init", "-q", "-b", "main");
  for (let i = 0; i < 300; i++) {
    mkdirSync(join(dir, `d${i % 10}`), { recursive: true });
    writeFileSync(join(dir, `d${i % 10}`, `f${i}.txt`), `line ${i}\n`);
  }
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "first");
  git(dir, "tag", "v1");
  git(dir, "remote", "add", "origin", dir);
  for (let i = 0; i < 10; i++) writeFileSync(join(dir, `d${i}`, `f${i}.txt`), `changed ${i}\n`);
  git(dir, "stash", "-q");
  for (let i = 0; i < 12; i++) writeFileSync(join(dir, `d${i % 10}`, `f${i}.txt`), `changed again ${i}\n`);
}

export function measureNative({ root }) {
  const dir = mkdtempSync(join(tmpdir(), "rpt-perf-switch-"));
  try {
    makeSmallRepository(dir);
    const cargo = ["run", "--release", "--locked", "-q", "-p", "rpt-app", "--example", "perf_switch", "--", root, dir, String(RUNS)];
    console.log(`$ cargo ${cargo.join(" ")}`);
    const run = spawnSync("cargo", cargo, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 1 << 20 });
    if (run.status !== 0) throw new Error("perf_switch failed");
    return JSON.parse(run.stdout.trim().split("\n").pop());
  } finally {
    rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  }
}

async function waitFor(url, ms = 30_000) {
  const end = Date.now() + ms;
  for (;;) {
    try {
      if ((await fetch(url)).ok) return;
    } catch {
      // not up yet
    }
    if (Date.now() > end) throw new Error(`${url} did not come up`);
    await new Promise((r) => setTimeout(r, 200));
  }
}

/** The click-to-ready times of `RUNS` switches (after `WARMUP`), in the shell on the mock. */
export async function measureView({ root, port = Number(process.env.RPT_DEV_PORT ?? 5180) + 1 }) {
  const { chromium } = await import("@playwright/test");
  const server = spawn("npx", ["vite", "--host", "127.0.0.1", "--port", String(port), "--strictPort"], {
    cwd: resolve(root, "apps/dev"),
    stdio: "ignore",
  });
  try {
    const url = `http://127.0.0.1:${port}`;
    await waitFor(url);
    const browser = await chromium.launch({ channel: "chrome" });
    try {
      const page = await browser.newPage();
      await page.goto(`${url}/?open=2`);
      await page.waitForSelector('[data-testid="worktrees"] [data-testid="sidebar-item"]');
      const times = [];
      for (let i = 0; i < WARMUP + RUNS; i++) {
        const target = i % 2 === 0 ? "repotailor" : "requesttailor";
        const ms = await page.evaluate(
          (name) =>
            new Promise((done, fail) => {
              const tab = [...document.querySelectorAll('[role="tab"]')].find((t) => t.textContent.trim().startsWith(name) && !t.textContent.includes(`${name}-`));
              if (!tab) return fail(new Error(`no tab ${name}`));
              const ready = () => {
                const side = document.querySelector('nav[aria-label="Repository"]');
                return (
                  side?.querySelector("header strong")?.textContent === name &&
                  side.querySelector('[data-testid="worktrees"] [data-testid="sidebar-item"]')?.textContent.includes(name) &&
                  side.querySelector('[data-testid="git-changes"]') !== null
                );
              };
              const t0 = performance.now();
              tab.click();
              const poll = () => (ready() ? requestAnimationFrame(() => done(performance.now() - t0)) : requestAnimationFrame(poll));
              poll();
            }),
          target,
        );
        if (i >= WARMUP) times.push(ms);
      }
      return { median_ms: median(times), runs_ms: times };
    } finally {
      await browser.close();
    }
  } finally {
    server.kill();
  }
}

/** @returns {Promise<{ results: Record<string, number>, details: Record<string, unknown> }>} */
export async function measureSwitch({ root }) {
  const native = measureNative({ root });
  const view = await measureView({ root });
  return {
    results: { repo_switch: round(native.median_ms + view.median_ms) },
    details: {
      native_ms: round(native.median_ms),
      view_ms: round(view.median_ms),
      native_runs_ms: native.runs_ms.map(round),
      view_runs_ms: view.runs_ms.map(round),
    },
  };
}
