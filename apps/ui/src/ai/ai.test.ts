// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock of `AiApi` keeps the rules of `rpt_app::ai` (tests/ai.rs repeats them in Rust): off until
// set up, the first use of a profile needs the preview, off per repository stops everything, a
// call can be cancelled, a key never comes back.

import { describe, expect, it } from "vitest";

import { BackendError } from "../commands/backend";
import { MockAi } from "../commands/mock/ai";
import type { AiSettings, AiTask } from "../commands/types";

const explain: AiTask = { task: "explain", target: { what: "commit", rev: "HEAD" } };
const message: AiTask = { task: "commit-message", staged: false };

const settings = (over: Partial<AiSettings> = {}): AiSettings => ({
  profiles: [{ id: "local", label: "Local", provider: "openai-compatible", model: "llama3.1", base_url: "http://localhost:11434/v1" }],
  roles: {},
  preview: "first-use",
  ...over,
});

const reason = async (p: Promise<unknown>) => BackendError.from(await p.then(() => null, (e) => e)).message;

describe("MockAi", () => {
  it("is off until the user sets a provider up", async () => {
    const ai = new MockAi();
    expect(await ai.settings()).toBeNull();
    expect(await reason(ai.run("a", explain))).toContain("not set up");
    expect(await reason(ai.preview(explain))).toContain("not set up");
  });

  it("needs the preview confirmed on the first use of a profile, then not again", async () => {
    const ai = new MockAi();
    await ai.setSettings(settings());
    const preview = await ai.preview(explain);
    expect(preview.required).toBe(true);
    expect(preview.call.system).toContain("***");
    expect(await reason(ai.run("a", explain))).toContain("confirm");
    await ai.confirmPreview("local");
    expect((await ai.preview(explain)).required).toBe(false);
    const result = await ai.run("b", explain);
    expect(result.text).toContain("README");
    expect(result.commit_message).toBeUndefined();
  });

  it("shows a changed target as a first use again, whatever the caller sent as confirmed", async () => {
    const ai = new MockAi();
    await ai.setSettings(settings());
    await ai.confirmPreview("local");
    await ai.setSettings(settings({ previewed: ["local"] }));
    expect((await ai.settings())?.previewed).toEqual(["local"]);
    const moved = settings();
    moved.profiles[0]!.model = "other";
    await ai.setSettings({ ...moved, previewed: ["local"] });
    expect((await ai.settings())?.previewed).toEqual([]);
  });

  it("asks for a preview each time when the settings say so", async () => {
    const ai = new MockAi();
    await ai.setSettings(settings({ preview: "always" }));
    expect(await reason(ai.run("a", explain))).toContain("confirm");
    await ai.preview(explain);
    await ai.run("b", explain);
    expect(await reason(ai.run("c", explain))).toContain("confirm");
  });

  it("splits a suggested message and streams it word by word", async () => {
    const ai = new MockAi();
    ai.seed("configured");
    await ai.confirmPreview("claude");
    const events: string[] = [];
    const result = await ai.run("m", message, (e) => events.push(e.event.kind));
    expect(result.commit_message?.subject).toBe("docs: describe the project in the README");
    expect(result.commit_message?.body).toContain("README");
    expect(events.filter((k) => k === "delta").length).toBeGreaterThan(3);
    expect(events.at(-1)).toBe("done");
  });

  it("stops everything when the repository is off, and starts again when it is turned on", async () => {
    const ai = new MockAi();
    ai.seed("off");
    expect(await ai.policy()).toEqual({ file_off: false, device_off: true });
    expect(await reason(ai.preview(explain))).toContain("turned off");
    await ai.setDeviceOptOut(false);
    expect((await ai.preview(explain)).profile).toBe("claude");
  });

  it("cancels a running call", async () => {
    const ai = new MockAi();
    ai.seed("configured");
    await ai.confirmPreview("claude");
    const running = ai.run("slow", explain);
    await ai.cancel("slow");
    expect(await reason(running)).toBe("cancelled");
  });

  it("never gives a key back", async () => {
    const ai = new MockAi();
    await ai.setSettings(settings());
    await ai.setProfileKey("local", "sk-secret");
    expect(await ai.hasProfileKey("local")).toBe(true);
    expect(JSON.stringify(await ai.settings())).not.toContain("sk-secret");
    await ai.deleteProfileKey("local");
    expect(await ai.hasProfileKey("local")).toBe(false);
    expect(await reason(ai.setProfileKey("local", " "))).toContain("empty");
  });
});
