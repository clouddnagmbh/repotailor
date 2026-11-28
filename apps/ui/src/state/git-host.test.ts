// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { GitViews } from "@tailor-kit/git-ui";
import { describe, expect, it } from "vitest";

import { MOCK_REPOSITORIES, MockBackend } from "../commands/mock";
import { AppState } from "./app.svelte";
import { createGitHost, RPT_BRAND } from "./git-host";

const [A, B] = MOCK_REPOSITORIES.map((r) => r.id) as [string, string];

function setup() {
  const app = new AppState(new MockBackend());
  const views = new GitViews();
  return { app, views, host: createGitHost(app, views) };
}

describe("RepoTailor's GitHost", () => {
  it("names the product and its namespace", () => {
    const { host } = setup();
    expect(host.brand).toBe(RPT_BRAND);
    expect(RPT_BRAND).toEqual({
      productName: "RepoTailor",
      commitMime: "application/x-repotailor-commit",
      refNamespace: "repotailor",
      scopeNoun: "repository",
      webRepositoryHint: null,
    });
  });

  it("has no content part and nothing unsaved", () => {
    const { host } = setup();
    expect(host.content).toBeUndefined();
    expect(host.unsaved()).toEqual([]);
  });

  it("follows the tabs: the active repository is the active tab", async () => {
    const { app, host } = setup();
    expect(host.activeRepository).toBeNull();
    expect(host.repositories).toEqual([]);
    await app.open(A);
    await app.open(B);
    expect(host.activeRepository).toBe(B);
    expect(host.repositories.map((r) => r.id)).toEqual([A, B]);
    await app.activate(A);
    expect(host.activeRepository).toBe(A);
    await app.close(A);
    expect(host.activeRepository).toBe(B);
    await app.close(B);
    expect(host.activeRepository).toBeNull();
  });

  it("talks to the app's backend and shows views through the shell's views", async () => {
    const { app, views, host } = setup();
    expect(host.backend).toBe(app.backend);
    host.show({ kind: "graph" });
    expect(views.current).toEqual({ kind: "graph" });
  });

  it("reloads by counting, and resolves a dialog with what it is closed with", async () => {
    const { app, host } = setup();
    await host.reload();
    expect(host.reloadCount).toBe(1);
    const dialog = { title: "t", component: (() => {}) as never };
    const result = host.showDialog(dialog);
    expect(host.dialogOpen).toBe(true);
    app.closeDialog("ok");
    expect(await result).toBe("ok");
    expect(host.dialogOpen).toBe(false);
  });

  it("opens the blame of a file from its own extension action", () => {
    const { views, host } = setup();
    const [action] = host.extensions!.extensions.flatMap((x) => x.gitActions?.(null, { kind: "file", repository: A, path: "/src/app.txt" }) ?? []);
    expect(action?.label).toBe("Blame");
    action!.run();
    expect(views.current).toEqual({ kind: "blame", path: "/src/app.txt", rev: undefined });
  });

  it("offers no blame action on folders", () => {
    const { host } = setup();
    const actions = host.extensions!.extensions.flatMap((x) => x.gitActions?.(null, { kind: "file", repository: A, path: "/src", directory: true }) ?? []);
    expect(actions.map((a) => a.id)).not.toContain("blame");
  });

  it("keeps nothing: the storage of the views lives in memory", () => {
    const { host } = setup();
    host.storage.store("k", 3);
    expect(host.storage.load("k", 0, (v): v is number => typeof v === "number")).toBe(3);
    expect(globalThis.localStorage?.getItem("k")).toBeFalsy();
  });
});
