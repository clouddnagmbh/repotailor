// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

import type { GitView, GitViews } from "@tailor-kit/git-ui";
import { describe, expect, it } from "vitest";

import { MockBackend, MOCK_REPOSITORIES } from "../commands/mock";
import { AppState } from "../state/app.svelte";
import { Navigator } from "./navigator.svelte";

/** The kit's `GitViews` without Svelte. */
function fakeViews(): GitViews {
  const v = {
    current: null as GitView | null,
    open(view: GitView) {
      v.current = view;
    },
    close() {
      v.current = null;
    },
  };
  return v as unknown as GitViews;
}

async function started() {
  const app = new AppState(new MockBackend({ scenario: "clean" }));
  await app.init();
  const [a, b] = MOCK_REPOSITORIES.map((r) => r.id) as [string, string];
  await app.open(a);
  const views = fakeViews();
  const nav = new Navigator(app);
  nav.attach(views);
  /** What the toolbar item's effect does on every change. */
  const see = () => nav.observe(views.current, app.set.active);
  see();
  return { app, nav, views, see, a, b };
}

describe("Navigator", () => {
  it("goes back and forward through the views of the window", async () => {
    const { app, nav, views, see } = await started();
    views.open({ kind: "graph" });
    see();
    views.open({ kind: "changes" });
    see();
    expect(nav.canBack).toBe(true);
    expect(nav.canForward).toBe(false);

    await nav.back();
    expect(views.current).toEqual({ kind: "graph" });
    see(); // the effect sees what was reopened: no new stop
    expect(nav.canForward).toBe(true);
    await nav.forward();
    expect(views.current).toEqual({ kind: "changes" });
    see();
    // Closing the view is a stop: back reopens it.
    views.close();
    see();
    await nav.back();
    expect(views.current).toEqual({ kind: "changes" });
    expect(app.nav.size).toBe(4);
  });

  it("keeps the stops of each tab and goes back across tabs", async () => {
    const { app, nav, views, see, a, b } = await started();
    views.open({ kind: "graph" });
    see();
    await app.open(b);
    views.close(); // what the shell does on a tab switch
    see();
    views.open({ kind: "changes" });
    see();

    await nav.back(); // the new tab's default view
    expect(app.set.active).toBe(b);
    await nav.back(); // the graph of the first tab
    expect(app.set.active).toBe(a);
    expect(views.current).toEqual({ kind: "graph" });
  });

  it("forgets the stops of a closed tab", async () => {
    const { app, nav, views, see, a, b } = await started();
    views.open({ kind: "graph" });
    see();
    await app.open(b);
    nav.tabs([a, b]);
    await app.close(b);
    nav.tabs([a]);
    expect(app.nav.current?.tab).toBe(a);
  });
});
