// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { MOCK_REPOSITORIES, MockBackend } from "../commands/mock";
import { AppState } from "./app.svelte";

const [A, B, C] = MOCK_REPOSITORIES.map((r) => r.id) as [string, string, string];

describe("AppState", () => {
  it("starts from the stored set", async () => {
    const app = new AppState(new MockBackend({ initial: { tabs: [{ ...MOCK_REPOSITORIES[0]! }], active: A } }));
    expect(app.ready).toBe(false);
    await app.init();
    expect(app.ready).toBe(true);
    expect(app.activeTab?.name).toBe("repotailor");
  });

  it("shows a failed action and clears it with the next successful one", async () => {
    const app = new AppState(new MockBackend());
    await app.open("/tmp/plain");
    expect(app.error).toMatch(/not inside a Git working tree/);
    await app.open(B);
    expect(app.error).toBeNull();
    expect(app.activeTab?.name).toBe("requesttailor");
  });

  it("cycles through the tabs in both directions, wrapping around", async () => {
    const app = new AppState(new MockBackend());
    for (const id of [A, B, C]) await app.open(id);
    await app.cycle(1);
    expect(app.activeTab?.id).toBe(A);
    await app.cycle(-1);
    expect(app.activeTab?.id).toBe(C);
  });

  it("cycles in the on-screen order of the bar: groups after ungrouped, collapsed groups skipped", async () => {
    const app = new AppState(new MockBackend());
    for (const id of [A, B, C]) await app.open(id);
    let set = await app.backend.groups.create("Work", [A]);
    app.set = set;
    // On screen: B, C, [Work] A.
    await app.activate(C);
    await app.cycle(1);
    expect(app.activeTab?.id).toBe(A);
    await app.cycle(1);
    expect(app.activeTab?.id).toBe(B);
    await app.cycle(-1);
    expect(app.activeTab?.id).toBe(A);
    set = await app.backend.groups.collapse(set.groups![0]!.id, true);
    app.set = set;
    await app.activate(B);
    await app.cycle(1);
    expect(app.activeTab?.id).toBe(C);
    await app.cycle(1);
    expect(app.activeTab?.id).toBe(B);
  });

  it("keeps a commit draft for the commit form: the first stays unless replaced, the tab ends it", async () => {
    const app = new AppState(new MockBackend());
    await app.open(A);
    expect(app.setCommitDraft("feat: first")).toBe(true);
    expect(app.setCommitDraft("feat: second")).toBe(false);
    expect(app.commitDraft?.text).toBe("feat: first");
    expect(app.setCommitDraft("feat: third", { replace: true })).toBe(true);
    expect(app.takeCommitDraft()).toBe("feat: third");
    expect(app.takeCommitDraft()).toBeNull();
    expect(app.setCommitDraft("  ")).toBe(false);
    app.setCommitDraft("fix: x");
    expect(app.setCommitDraft("")).toBe(false);
    expect(app.commitDraft).toBeNull();
    app.setCommitDraft("fix: for the first repository");
    await app.open(B);
    expect(app.commitDraft).toBeNull();
  });

  it("opens the settings on a page, also on an unknown one, and closes them", () => {
    const app = new AppState(new MockBackend());
    expect(app.settingsOpen).toBe(false);
    app.openSettings("sync");
    expect(app.settingsOpen).toBe(true);
    expect(app.settingsPage).toBe("sync");
    app.openSettings();
    expect(app.settingsPage).toBeNull();
    expect(app.settingsOpen).toBe(true);
    app.closeSettings();
    expect(app.settingsOpen).toBe(false);
  });
});
