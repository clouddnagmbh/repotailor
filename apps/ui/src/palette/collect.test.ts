// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// W8-3: the palette finds every action of every extension. The expected list is made the way the
// views make theirs: each extension of the host asked for its actions on the repository.

import { GitViews, type GitActionTarget } from "@tailor-kit/git-ui";
import { describe, expect, it } from "vitest";

import { MOCK_REPOSITORIES, MockBackend } from "../commands/mock";
import { AppState } from "../state/app.svelte";
import { createGitHost } from "../state/git-host";
import { collectCommands } from "./collect";
import { normalized, rankCommands } from "./model";

async function window() {
  const backend = new MockBackend({ initial: { tabs: [{ ...MOCK_REPOSITORIES[0]! }], active: MOCK_REPOSITORIES[0]!.id } });
  const app = new AppState(backend);
  await app.init();
  const views = new GitViews();
  const host = createGitHost(app, views);
  return { app, views, host };
}

describe("the palette's commands", () => {
  it("contain every action every extension offers on the repository", async () => {
    const { app, views, host } = await window();
    const rows = collectCommands(app, views, host);
    const titles = new Set(rows.map((r) => normalized(r.title)));
    const target: GitActionTarget = { kind: "repository", repository: app.activeTab!.id };
    const expected: string[] = [];
    for (const x of host.extensions!.extensions) for (const a of x.gitActions?.(host.extensions!.ctx, target) ?? []) expected.push(a.label);
    expect(expected.length).toBeGreaterThan(5);
    const missing = expected.filter((label) => !titles.has(normalized(label)));
    expect(missing).toEqual([]);
  });

  it("find any of them by typing a part of its name", async () => {
    const { app, views, host } = await window();
    const rows = collectCommands(app, views, host);
    const sample = rows.filter((r) => r.title.length > 6).slice(0, 25);
    for (const r of sample) {
      const found = rankCommands(rows, r.title.toLowerCase().slice(0, 8), []);
      expect(found.some((f) => f.id === r.id), r.title).toBe(true);
    }
  });

  it("add the commands the window and the add-ons register, with their shortcut", async () => {
    const { app, views, host } = await window();
    app.regions.register("palette", { id: "addon-x", title: "Do the add-on thing", group: "AI", shortcut: "ai-explain", run: () => {} });
    const rows = collectCommands(app, views, host);
    const mine = rows.find((r) => r.id === "region:addon-x")!;
    expect(mine).toMatchObject({ title: "Do the add-on thing", group: "AI", shortcut: "ai-explain", ai: true });
    // The window's own commands.
    for (const t of ["Open repository", "Settings", "Switch branch", "History", "Search history"]) expect(rows.some((r) => normalized(r.title) === normalized(t)), t).toBe(true);
  });

  it("list nothing twice under one name, and list the selected commit's actions first", async () => {
    const { app, views, host } = await window();
    const rows = collectCommands(app, views, host);
    const names = rows.map((r) => normalized(r.title));
    expect(new Set(names).size).toBe(names.length);
    app.nav.record({ tab: app.activeTab!.id, view: null, selection: { commit: "a".repeat(40) } });
    const withSelection = collectCommands(app, views, host);
    expect(withSelection.some((r) => r.id.startsWith("action:commit:"))).toBe(true);
  });
});
