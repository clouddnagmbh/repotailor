// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 0, gate point G-11: the Git views on the REAL core, in the real Tauri shell (the release
// build of apps/desktop), on a real fixture repository: graph, changes with a diff, file tree,
// blame, read-only. The steps are those of `e2e/git-views.spec.ts` (the mock), against the
// fixture below instead of the kit's mock repository.
//
// How the shell is driven: on Windows the webview is WebView2 (Chromium), which accepts a remote
// debugging port, and Playwright attaches to it with `connectOverCDP`. macOS (WKWebView) and Linux
// (WebKitGTK) have no such port, and `tauri-driver` speaks WebDriver, which Playwright does not.
// So this spec runs on Windows only (CI job `desktop (windows)`); elsewhere it is skipped, and the
// macOS evidence for G-11 is `cargo test -p rpt-desktop --test git` (every command through Tauri's
// IPC and capability check, against a real repository) plus the demo by hand.
//
// Run (Windows, after `npm run build -w apps/desktop`): `npm run e2e:tauri -w apps/dev`.

import { execFileSync, spawn, type ChildProcess } from "node:child_process";
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";

import { chromium, expect, test, type Browser, type Page } from "@playwright/test";

const PORT = 9223;
const ROOT = resolve(import.meta.dirname, "../../..");
const BINARY = process.env.RPT_DESKTOP_BIN ?? join(ROOT, "target", "release", "rpt-desktop.exe");

test.skip(process.platform !== "win32", "WebView2 is the only Tauri webview Playwright can attach to (remote debugging port)");

const view = (page: Page, kind: string) => page.locator(`[data-testid="git-view"][data-kind="${kind}"]`);
const entry = (page: Page, path: string) => page.locator(`[data-testid="tree-entry"][data-path="${path}"]`);

function git(dir: string, ...args: string[]): string {
  return execFileSync("git", args, {
    cwd: dir,
    encoding: "utf8",
    env: { ...process.env, GIT_AUTHOR_NAME: "Ada", GIT_AUTHOR_EMAIL: "ada@example.org", GIT_COMMITTER_NAME: "Ada", GIT_COMMITTER_EMAIL: "ada@example.org" },
  });
}

/** `README.md` from two commits, a merged branch, and a working tree with a modified, a deleted
 *  and an untracked file. */
function fixture(dir: string): void {
  mkdirSync(join(dir, "src"), { recursive: true });
  mkdirSync(join(dir, "docs"), { recursive: true });
  git(dir, "init", "-q", "-b", "main");
  git(dir, "config", "core.autocrlf", "false");
  writeFileSync(join(dir, "README.md"), "# App\nfirst\n");
  writeFileSync(join(dir, "docs", "old.txt"), "to be removed\n");
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "Initial commit");
  writeFileSync(join(dir, "README.md"), "# App\nfirst\nsecond\n");
  git(dir, "commit", "-q", "-a", "-m", "Describe the app");
  git(dir, "checkout", "-q", "-b", "feature");
  writeFileSync(join(dir, "src", "feature.rs"), "pub fn f() {}\n");
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "Add the feature");
  git(dir, "checkout", "-q", "main");
  git(dir, "merge", "-q", "--no-ff", "-m", "Merge feature", "feature");
  writeFileSync(join(dir, "README.md"), "# App\nfirst\nsecond\nthird (edited)\n");
  rmSync(join(dir, "docs", "old.txt"));
  mkdirSync(join(dir, "notes"), { recursive: true });
  writeFileSync(join(dir, "notes", "todo.md"), "- write tests\n");
}

let work: string;
let repo: string;
let app: ChildProcess;
let browser: Browser;
let page: Page;
let before: { status: string; refs: string };

test.beforeAll(async () => {
  work = mkdtempSync(join(tmpdir(), "rpt-tauri-e2e-"));
  repo = join(realpathSync.native(work), "app");
  mkdirSync(repo);
  fixture(repo);
  before = { status: git(repo, "status", "--porcelain"), refs: git(repo, "for-each-ref") };
  // The app reopens this repository: its tabs file, in the config folder the app is told to use.
  const config = join(work, "config");
  mkdirSync(config);
  writeFileSync(
    join(config, "repositories.json"),
    JSON.stringify({ version: 1, tabs: [{ id: repo, name: basename(repo), location: repo, linked: false }], active: repo }),
  );
  app = spawn(BINARY, [], {
    env: { ...process.env, RPT_CONFIG_DIR: config, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` },
    stdio: "ignore",
  });
  const until = Date.now() + 30_000;
  for (;;) {
    try {
      browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
      break;
    } catch (e) {
      if (Date.now() > until || app.exitCode !== null) throw e;
      await new Promise((r) => setTimeout(r, 250));
    }
  }
  const context = browser.contexts()[0]!;
  page = context.pages()[0] ?? (await context.waitForEvent("page"));
});

test.afterAll(async () => {
  // The Git views only read: the repository is as the test left it.
  if (repo) {
    expect(git(repo, "status", "--porcelain")).toBe(before.status);
    expect(git(repo, "for-each-ref")).toBe(before.refs);
  }
  await browser?.close().catch(() => {});
  if (app && app.exitCode === null) execFileSync("taskkill", ["/pid", String(app.pid), "/T", "/F"], { stdio: "ignore" });
  if (work) rmSync(work, { recursive: true, force: true });
});

test("the app opens with the repository and shows its Git panel", async () => {
  const sidebar = page.getByRole("navigation", { name: "Repository" });
  await expect(sidebar).toContainText("app");
  await expect(sidebar.getByTestId("git-all-changes")).toBeVisible();
  await expect(sidebar.getByTestId("git-tool-graph")).toBeVisible();
});

test("the graph shows the real commits, the merge and the branches", async () => {
  await page.getByTestId("git-tool-graph").click();
  await expect(view(page, "graph")).toBeVisible();
  const summaries = page.getByTestId("graph-summary");
  for (const summary of ["Initial commit", "Describe the app", "Add the feature", "Merge feature"]) {
    await expect(summaries.filter({ hasText: summary })).toHaveCount(1);
  }
  expect(await page.getByTestId("graph-row").count()).toBe(4);
});

test("the changes view lists the working tree changes and shows the diff of one", async () => {
  await page.getByTestId("git-all-changes").click();
  await expect(view(page, "changes")).toBeVisible();
  const rows = page.getByTestId("changes-row");
  await expect(rows).toHaveCount(3);
  await expect(rows.and(page.locator('[data-path="/README.md"]'))).toHaveAttribute("data-state", "modified");
  await expect(rows.and(page.locator('[data-path="/notes/todo.md"]'))).toHaveAttribute("data-state", "untracked");
  await expect(rows.and(page.locator('[data-path="/docs/old.txt"]'))).toHaveAttribute("data-state", "deleted");
  await rows.and(page.locator('[data-path="/README.md"]')).click();
  await expect(page.getByTestId("changes-detail")).toContainText("third (edited)");
});

test("the file tree lists the files and opens one", async () => {
  await page.getByTestId("git-tool-rpt-files").click();
  await expect(view(page, "file")).toBeVisible();
  await expect(entry(page, "/docs")).toHaveAttribute("data-kind", "dir");
  await expect(entry(page, "/src")).toHaveAttribute("data-kind", "dir");
  await entry(page, "/notes").click();
  await expect(entry(page, "/notes/todo.md")).toHaveAttribute("data-state", "untracked");
  await entry(page, "/README.md").click();
  await expect(page.getByTestId("file-main")).toContainText("third (edited)");
});

test("blame of a file shows its lines with the commits that changed them", async () => {
  await page.getByTestId("git-tool-rpt-files").click();
  await entry(page, "/README.md").click();
  await page.getByRole("button", { name: "Blame" }).click();
  await expect(page.getByTestId("blame-view")).toHaveAttribute("data-path", "/README.md");
  await expect(page.getByTestId("blame-line")).toHaveCount(3);
  await expect(page.getByTestId("blame-commit")).toHaveText(["Initial commit", "Describe the app"]);
});
