// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The consent and streaming rules of AI at the place of the task, on the mock AI: every call asks, no
// call without Send, the old message comes back, and the controller never touches a key.

import { describe, expect, it } from "vitest";

import { MockAi } from "../commands/mock/ai";
import { AiInline, type AiHostApp } from "./controller.svelte";

function app(seed = true): { ai: AiInline; mock: MockAi; field: { text: string } } {
  const mock = new MockAi();
  if (seed) mock.seed("configured");
  const host = { backend: { kind: "mock", ai: mock }, showDialog: async () => undefined } as unknown as AiHostApp;
  return { ai: new AiInline(host), mock, field: { text: "old" } };
}
const target = (field: { text: string }) => ({ message: { get: () => field.text, set: (t: string) => void (field.text = t) }, paths: [] as string[] });
const tick = () => new Promise((r) => setTimeout(r, 0));
async function until(f: () => boolean) {
  for (let i = 0; i < 400 && !f(); i++) await new Promise((r) => setTimeout(r, 10));
  expect(f()).toBe(true);
}

describe("AiInline", () => {
  it("asks before every call, and sends nothing until Send", async () => {
    const { ai, mock, field } = app();
    for (let round = 1; round <= 2; round++) {
      const done = ai.suggest(target(field), null);
      await until(() => ai.consent !== null);
      expect(ai.consent!.preview.endpoint).toContain("anthropic");
      expect(mock.calls).toHaveLength(round - 1);
      ai.consent!.settle("send");
      await done;
      expect(mock.calls).toHaveLength(round);
      expect(field.text).toMatch(/^docs: describe the project/);
    }
  });

  it("Cancel sends nothing and leaves the field alone", async () => {
    const { ai, mock, field } = app();
    const done = ai.suggest(target(field), null);
    await until(() => ai.consent !== null);
    ai.consent!.settle("cancel");
    await done;
    expect(mock.calls).toHaveLength(0);
    expect(field.text).toBe("old");
    expect(ai.phase).toBe("idle");
  });

  it("puts the old text back after the answer, only while the field still holds the answer", async () => {
    const { ai, field } = app();
    const done = ai.suggest(target(field), null);
    await until(() => ai.consent !== null);
    ai.consent!.settle("send");
    await done;
    expect(ai.undoSuggestion("something else")).toBe(false);
    expect(ai.undoSuggestion(field.text)).toBe(true);
    expect(field.text).toBe("old");
    expect(ai.undoSuggestion(field.text)).toBe(false);
  });

  it("stopping a running suggestion restores the old text", async () => {
    const { ai, field } = app();
    const done = ai.suggest(target(field), null);
    await until(() => ai.consent !== null);
    ai.consent!.settle("send");
    await until(() => field.text !== "old" && ai.phase === "running");
    ai.stop();
    await done;
    expect(field.text).toBe("old");
    expect(ai.notice).toBeNull();
  });

  it("explains into the Explain state, streaming", async () => {
    const { ai } = app();
    const done = ai.explainTask({ task: "explain", target: { what: "commit", rev: "HEAD" } }, "Explain", null);
    await until(() => ai.consent !== null);
    ai.consent!.settle("send");
    await until(() => ai.explain.status === "running");
    await done;
    expect(ai.explain.status).toBe("done");
    expect(ai.explain.text).toContain("makes the README describe the project");
  });

  it("says how to set up instead of asking when nothing is set up, and when it is off", async () => {
    const a = app(false);
    await a.ai.suggest(target(a.field), null);
    expect(a.ai.notice?.kind).toBe("setup");
    expect(a.ai.consent).toBeNull();
    const b = app();
    await b.mock.setDeviceOptOut(true);
    await b.ai.suggest(target(b.field), null);
    expect(b.ai.notice?.kind).toBe("device-off");
    await tick();
    expect(b.mock.calls).toHaveLength(0);
  });

  it("a second trigger while it asks is ignored", async () => {
    const { ai, field } = app();
    const first = ai.suggest(target(field), null);
    void ai.suggest(target(field), null);
    await until(() => ai.consent !== null);
    expect(ai.phase).toBe("asking");
    ai.consent!.settle("cancel");
    await first;
  });
});
