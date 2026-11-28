// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// W5-2: what an add-on can hook in, and that nothing changes without one.

import { GitViews } from "@tailor-kit/git-ui";
import { describe, expect, it } from "vitest";

import { conflictBannersFor, type AppAddons, type ConflictBanner } from "./addons";
import { MockBackend } from "./commands/mock";
import { AppState } from "./state/app.svelte";
import { createGitHost } from "./state/git-host";

const ids = (addons?: AppAddons) => createGitHost(new AppState(new MockBackend(), addons), new GitViews()).extensions!.extensions.map((e) => e.id);

describe("add-ons", () => {
  it("without add-ons the extensions are the app's own", () => {
    const own = ids();
    expect(own).toContain("repotailor");
    expect(ids({})).toEqual(own);
    expect(ids({ extensions: () => [] })).toEqual(own);
    expect(new AppState(new MockBackend()).addons).toEqual({});
  });

  it("an add-on's extensions come after the app's own and get the deps", () => {
    const own = ids();
    let got: unknown = null;
    const out = ids({
      extensions: (deps) => {
        got = deps;
        return [{ id: "x-one" }, { id: "x-two" }];
      },
    });
    expect(out).toEqual([...own, "x-one", "x-two"]);
    expect(Object.keys(got as object).sort()).toEqual(["app", "views"]);
  });

  it("an id used twice is an error at start, never a silent override", () => {
    expect(() => ids({ extensions: () => [{ id: "repotailor" }] })).toThrow(/“repotailor” is used twice/);
    expect(() => ids({ extensions: () => [{ id: "x" }, { id: "x" }] })).toThrow(/“x” is used twice/);
  });

  it("status items are kept for the status bar, and an id used twice is an error at start", () => {
    const item = { id: "s", component: (() => {}) as never };
    const addons: AppAddons = { statusItems: [item] };
    expect(new AppState(new MockBackend(), addons).addons.statusItems).toEqual([item]);
    expect(new AppState(new MockBackend()).addons.statusItems).toBeUndefined();
    expect(() => new AppState(new MockBackend(), { statusItems: [item, item] })).toThrow(/status item id “s” is used twice/);
  });

  it("the app state keeps the add-ons for the views", () => {
    const addons: AppAddons = { settingsPages: [], panels: [] };
    expect(new AppState(new MockBackend(), addons).addons).toBe(addons);
  });
});

describe("conflict banners", () => {
  const app = () => new AppState(new MockBackend());
  const src = (id: string, banner: ConflictBanner["banner"]): ConflictBanner => ({ id, banner });

  it("asks every source for the file, in order, and leaves out silence and failures", async () => {
    const out = await conflictBannersFor(
      [
        src("a", (_app, path) => ({ text: `a: ${path}` })),
        src("none", () => null),
        src("late", async () => ({ text: "late", tone: "warning" })),
        src("broken", () => {
          throw new Error("boom");
        }),
        src("rejected", async () => Promise.reject(new Error("no"))),
      ],
      app(),
      "/x.txt",
    );
    expect(out.map((b) => b.id)).toEqual(["a", "late"]);
    expect(out[0]!.content.text).toBe("a: /x.txt");
  });

  it("without sources there is nothing, and a banner id used twice is an error at start", async () => {
    expect(await conflictBannersFor([], app(), "/x")).toEqual([]);
    expect(() => new AppState(new MockBackend(), { conflictBanners: [src("x", () => null), src("x", () => null)] })).toThrow(
      /conflict banner id “x” is used twice/,
    );
  });
});
