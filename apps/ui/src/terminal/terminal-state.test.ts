// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { MOCK_REPOSITORIES, MockBackend } from "../commands/mock";
import { AppState } from "../state/app.svelte";
import {
  fromBase64,
  loadTerminalSettings,
  resetTerminalSettings,
  saveTerminalSettings,
  terminalSettings,
  terminalStore,
  toBase64,
} from "./terminal-state.svelte";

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
    store.write(id, "echo hi $REPOTAILOR\r");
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

describe("terminal settings in the config folder", () => {
  it("reads what the backend stored and stores every change there", async () => {
    resetTerminalSettings();
    const backend = new MockBackend();
    await backend.terminal.setSettings({ enabled: true, shell: "/bin/fish", font_size: 16 });
    await loadTerminalSettings(backend, () => null);
    expect(terminalSettings).toEqual({ enabled: true, shell: "/bin/fish", fontSize: 16 });
    saveTerminalSettings({ shell: "/bin/zsh", fontSize: 99 });
    await tick();
    expect(terminalSettings.fontSize).toBe(28);
    expect(await backend.terminal.settings()).toEqual({ enabled: true, shell: "/bin/zsh", font_size: 28 });
    resetTerminalSettings();
  });

  it("brings over the choices an older version kept in the window, once", async () => {
    resetTerminalSettings();
    const backend = new MockBackend();
    expect(await backend.terminal.settings()).toBeNull();
    await loadTerminalSettings(backend, () => ({ enabled: true, shell: "/bin/zsh", fontSize: 18 }));
    expect(terminalSettings).toEqual({ enabled: true, shell: "/bin/zsh", fontSize: 18 });
    expect(await backend.terminal.settings()).toEqual({ enabled: true, shell: "/bin/zsh", font_size: 18 });

    // What is stored wins over a stale window key.
    resetTerminalSettings();
    const second = new MockBackend();
    await second.terminal.setSettings({ enabled: true, shell: "/bin/zsh", font_size: 18 });
    await loadTerminalSettings(second, () => ({ enabled: false, shell: "", fontSize: 9 }));
    expect(terminalSettings).toEqual({ enabled: true, shell: "/bin/zsh", fontSize: 18 });
    resetTerminalSettings();
  });
});
