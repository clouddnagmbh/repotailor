// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { COMMANDS, TauriBackend, type Command } from "./backend";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

describe("TauriBackend", () => {
  it("calls each command with the argument names of the Rust handlers", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return { tabs: [], active: null };
    });
    await backend.tabs.list();
    await backend.tabs.pick();
    await backend.tabs.open("/src/app");
    await backend.tabs.activate("/src/app");
    await backend.tabs.close("/src/app");
    await backend.tabs.reorder("/src/app", 2);
    expect(calls).toEqual([
      ["tabs_list", undefined],
      ["tabs_pick", undefined],
      ["tabs_open", { path: "/src/app" }],
      ["tabs_activate", { id: "/src/app" }],
      ["tabs_close", { id: "/src/app" }],
      ["tabs_reorder", { id: "/src/app", to: 2 }],
    ]);
    expect(new Set(calls.map(([c]) => c))).toEqual(new Set(COMMANDS));
  });

  it("turns a rejected command into a BackendError with the command layer's kind", async () => {
    const backend = new TauriBackend(async () => {
      throw { kind: "not-found", message: "repository tab /x" };
    });
    await expect(backend.tabs.activate("/x")).rejects.toMatchObject({ name: "BackendError", kind: "not-found" });
  });
});

describe("TauriBackend Git part (until G-11)", () => {
  const backend = new TauriBackend(async () => ({ tabs: [], active: null }));

  it("rejects every Git call with a clear shell error, never with data", async () => {
    await expect(backend.git.status()).rejects.toMatchObject({ name: "BackendError", kind: "shell", message: expect.stringContaining("G-11") });
    await expect(backend.repositories.summary("/x")).rejects.toMatchObject({ kind: "shell" });
    await expect(backend.review.list()).rejects.toMatchObject({ kind: "shell" });
  });

  it("offers no optional method and is not a thenable", () => {
    expect(backend.git.pickRepository).toBeUndefined();
    expect(backend.repositories.openPath).toBeUndefined();
    expect((backend.git as unknown as { then?: unknown }).then).toBeUndefined();
  });
});

describe("every command is registered three times, and nothing else is allowed", () => {
  it("capability, build.rs and generate_handler! list exactly COMMANDS", () => {
    const capability = JSON.parse(read("../src-tauri/capabilities/default.json")) as { permissions: string[] };
    const allowed = capability.permissions.map((p) => p.replace(/^allow-/, "").replaceAll("-", "_"));
    expect(allowed.sort()).toEqual([...COMMANDS].sort());

    /** The names in the list that opens with `start` (a pattern ending at its `[`). */
    const listed = (text: string, start: RegExp) => {
      const open = start.exec(text);
      expect(open, String(start)).not.toBeNull();
      const body = text.slice(open!.index + open![0].length);
      const block = body.slice(0, body.indexOf("]")).replace(/\/\/.*$/gm, "");
      return [...block.matchAll(/"?\b([a-z_]+)"?\s*,/g)].map((m) => m[1]!).sort();
    };
    expect(listed(read("../src-tauri/build.rs"), /const COMMANDS: &\[&str\] = &\[/)).toEqual([...COMMANDS].sort());
    expect(listed(read("../src-tauri/src/lib.rs"), /generate_handler!\[/)).toEqual([...COMMANDS].sort());
  });
});
