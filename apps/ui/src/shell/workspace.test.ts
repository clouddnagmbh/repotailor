// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { MOCK_REPOSITORIES, MockBackend } from "../commands/mock";
import { AppState } from "../state/app.svelte";
import { summarySentence, summaryText, WorkspaceState } from "./workspace.svelte";

const summary = { id: "x", branch: "main", upstream: "origin/main", ahead: 0, behind: 0, changes: 0 };

describe("tab summary text", () => {
  it("shows only what is not zero", () => {
    expect(summaryText(summary)).toBe("main");
    expect(summaryText({ ...summary, ahead: 1, behind: 2, changes: 5 })).toBe("main ↑1 ↓2 ●5");
    expect(summaryText({ ...summary, branch: null })).toBe("detached");
    expect(summaryText(undefined)).toBe("");
  });

  it("says the same in words", () => {
    expect(summarySentence({ ...summary, ahead: 1, behind: 2, changes: 1 })).toBe("Branch main, 1 to push, 2 to pull, 1 change");
    expect(summarySentence({ ...summary, operation: "merge" })).toBe("Branch main, merge in progress, no changes");
    expect(summarySentence({ ...summary, branch: null })).toBe("No branch, no changes");
  });
});

async function started(options = {}) {
  const [a, b] = MOCK_REPOSITORIES;
  const app = new AppState(new MockBackend({ initial: { tabs: [{ ...a! }, { ...b! }], active: b!.id }, ...options }));
  await app.init();
  return { app, ws: new WorkspaceState(app) };
}

describe("WorkspaceState", () => {
  it("reads a summary per open tab and the fetch issues, and drops what is no longer open", async () => {
    const [a] = MOCK_REPOSITORIES;
    const { app, ws } = await started({ fetchIssues: [a!.id] });
    await ws.refreshSummaries();
    expect(Object.keys(ws.summaries).sort()).toEqual(MOCK_REPOSITORIES.slice(0, 2).map((r) => r.id).sort());
    expect(Object.keys(ws.issues)).toEqual([a!.id]);
    await app.close(a!.id);
    await ws.refreshSummaries();
    expect(Object.keys(ws.summaries)).toEqual([MOCK_REPOSITORIES[1]!.id]);
    expect(ws.issues).toEqual({});
  });

  it("lists branches, remotes, tags, stashes and worktrees of the active repository", async () => {
    const { ws } = await started();
    await ws.refreshSidebar();
    expect(ws.refs.some((r) => r.kind === "local" && r.current)).toBe(true);
    expect(ws.refs.some((r) => r.kind === "tag" && r.name === "v1.0")).toBe(true);
    expect(ws.remotes.map((r) => r.name)).toEqual(["origin"]);
    expect(ws.worktrees.map((w) => w.main)).toEqual([true, false, false]);
  });

  it("clears the lists without a repository", async () => {
    const { app, ws } = await started();
    await ws.refreshSidebar();
    for (const t of [...app.set.tabs]) await app.close(t.id);
    await ws.refreshSidebar();
    expect([ws.refs, ws.remotes, ws.stashes, ws.worktrees]).toEqual([[], [], [], []]);
  });

  it("opens the switcher with the recent repositories and closes it again", async () => {
    const { ws } = await started();
    await ws.openSwitcher();
    expect(ws.switcherOpen).toBe(true);
    expect(ws.recent.length).toBeGreaterThan(1);
    ws.closeSwitcher();
    expect(ws.switcherOpen).toBe(false);
  });

  it("a clone becomes the active tab; a failed init shows in the status line, not as an exception", async () => {
    const { app, ws } = await started();
    await ws.clone({ url: "https://github.com/acme/orders.git" });
    expect(app.activeTab?.name).toBe("orders");
    await expect(ws.clone({ url: "" })).rejects.toMatchObject({ kind: "invalid" });
    app.backend.workspace.init = () => Promise.reject(new Error("no way"));
    await ws.init();
    expect(app.error).toBe("no way");
  });
});
