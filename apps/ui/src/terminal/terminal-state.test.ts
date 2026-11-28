// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

import { describe, expect, it } from "vitest";

import { MOCK_REPOSITORIES, MockBackend } from "../commands/mock";
import { AppState } from "../state/app.svelte";
import { fromBase64, saveTerminalSettings, terminalSettings, terminalStore, toBase64 } from "./terminal-state.svelte";

async function started() {
  const [a, b] = MOCK_REPOSITORIES;
  const app = new AppState(new MockBackend({ initial: { tabs: [{ ...a! }, { ...b! }], active: b!.id } }));
  await app.init();
  return app;
}

const tick = () => new Promise((r) => setTimeout(r, 10));

describe("terminal state", () => {
  it("is off by default and does nothing while off", async () => {
    expect(terminalSettings.enabled).toBe(false);
    const app = await started();
    const store = terminalStore(app);
    await store.toggle();
    expect(store.open).toBe(false);
    expect(store.sessions).toEqual([]);
  });

  it("opens with a first shell, keeps sessions per repository and reloads after a change of .git", async () => {
    saveTerminalSettings({ enabled: true });
    const app = await started();
    const store = terminalStore(app);
    await store.toggle();
    expect(store.open).toBe(true);
    expect(store.mine).toHaveLength(1);
    await store.create();
    expect(store.mine).toHaveLength(2);
    expect(store.current?.id).toBe(store.mine[1]!.id);

    let text = "";
    const id = store.current!.id;
    store.attach(id, (bytes) => (text += new TextDecoder().decode(bytes)));
    await tick();
    store.write(id, "echo hi $GITTAILOR\r");
    await tick();
    expect(text).toContain("hi 1");

    const before = app.reloadCount;
    store.write(id, "git commit -m x\r");
    await tick();
    expect(app.reloadCount).toBe(before + 1);

    // Another repository has its own sessions; closing the tab ends them.
    const other = app.set.tabs.find((t) => t.id !== app.activeTab!.id)!;
    await app.activate(other.id);
    expect(store.mine).toHaveLength(0);
    await store.create();
    expect(store.sessions).toHaveLength(3);
    await app.close(other.id);
    await store.closeOrphans();
    expect(store.sessions).toHaveLength(2);
    saveTerminalSettings({ enabled: false });
  });

  it("keeps the font size in range and bytes intact through base64", () => {
    saveTerminalSettings({ fontSize: 400 });
    expect(terminalSettings.fontSize).toBe(28);
    saveTerminalSettings({ fontSize: 13 });
    expect(new TextDecoder().decode(fromBase64(toBase64("ä€ \x1b[A")))).toBe("ä€ \x1b[A");
  });
});
