// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it, vi } from "vitest";

import { activitySentence, TabActivityCache } from "./tab-activity";

describe("tab activity", () => {
  it("has a text form", () => {
    expect(activitySentence({ total: 12 })).toBe("12 commits in the last 4 weeks");
    expect(activitySentence({ total: 1 })).toBe("1 commit in the last 4 weeks");
  });

  it("asks once per tab until invalidated, and remembers a failure", async () => {
    const tabActivity = vi.fn(async (tab: string) => {
      if (tab === "bad") throw new Error("x");
      return { total: 2, days: [1, 1] };
    });
    const changed = vi.fn();
    const cache = new TabActivityCache({ tabActivity } as never, changed);
    cache.ask("a");
    cache.ask("a");
    cache.ask("bad");
    await vi.waitFor(() => expect(changed).toHaveBeenCalledTimes(2));
    expect(tabActivity).toHaveBeenCalledTimes(2);
    expect(cache.get("a")?.total).toBe(2);
    expect(cache.get("bad")).toBeNull();
    cache.invalidate();
    cache.ask("a");
    expect(tabActivity).toHaveBeenCalledTimes(3);
  });
});
