// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What the sync cluster registers, and what its keys do when there is nothing to do.

import type { GitViews } from "@tailor-kit/git-ui";
import { describe, expect, it } from "vitest";

import { MOCK_REPOSITORIES, MockBackend } from "../commands/mock";
import { AppState } from "../state/app.svelte";
import { registerSync } from "./register";
import { syncStoreFor } from "./store.svelte";

async function window(scenario: "clean" | "behind" | "diverged") {
  const tabs = MOCK_REPOSITORIES.slice(0, 1).map((t) => ({ ...t }));
  const backend = new MockBackend({ scenario, initial: { tabs, active: tabs[0]!.id } });
  const app = new AppState(backend);
  await backend.git.setIdentity({ name: "Ada Lovelace", email: "ada@example.org" });
  await app.init();
  const opened: unknown[] = [];
  const views = { open: (v: unknown) => opened.push(v) } as unknown as GitViews;
  registerSync(app, views);
  const store = syncStoreFor(app);
  await store.refresh();
  return { app, store, opened };
}

describe("registerSync", () => {
  it("fills the toolbar (left), the three keys and the palette, once", async () => {
    const { app } = await window("clean");
    const toolbar = app.regions.entries("toolbar", app);
    expect(toolbar.map((e) => [e.id, e.placement])).toEqual([["sync", "left"]]);
    expect(app.regions.entries("shortcut", app).map((e) => e.id).sort()).toEqual(["fetch", "pull", "push"]);
    expect(app.regions.entries("palette", app).map((e) => e.id)).toEqual(["compare-branches"]);
    expect(() => registerSync(app, {} as GitViews)).not.toThrow();
  });

  it("with nothing to pull or push the keys let the key through, Fetch always runs", async () => {
    const { app } = await window("clean");
    const key = (id: string) => app.regions.entries("shortcut", app).find((e) => e.id === id)!;
    expect(key("pull").run(app)).toBe(false);
    expect(key("push").run(app)).toBe(false);
    expect(key("fetch").run(app)).not.toBe(false);
  });

  it("Pull and Push work on what the state asks for; on a diverged branch Pull merges like git pull, Push opens the popover", async () => {
    const behind = await window("behind");
    const run = (w: Awaited<ReturnType<typeof window>>, id: string) => w.app.regions.entries("shortcut", w.app).find((e) => e.id === id)!.run(w.app);
    expect(run(behind, "push")).toBe(false);
    run(behind, "pull");
    await new Promise((r) => setTimeout(r, 50));
    await behind.store.refresh();
    expect(behind.store.problem).toBeNull();
    expect(behind.store.overview?.behind).toBe(0);

    const pushing = await window("diverged");
    run(pushing, "push");
    expect(pushing.store.popover).toBe("both");

    const diverged = await window("diverged");
    run(diverged, "pull");
    await new Promise((r) => setTimeout(r, 50));
    await diverged.store.refresh();
    expect(diverged.store.problem).toBeNull();
    expect(diverged.store.popover).toBeNull();
    expect(diverged.store.overview?.behind).toBe(0);
  });

  it("the compare door opens the view with both sides", async () => {
    const { store, opened } = await window("diverged");
    store.openCompare("main", "origin/main");
    expect(opened).toEqual([{ kind: "extension", id: "sync-actions/compare", props: { left: "main", right: "origin/main" } }]);
  });
});
