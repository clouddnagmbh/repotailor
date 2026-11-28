// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { commandLine, fileName, planFor } from "./model";

describe("lockfile model", () => {
  it("writes a command the way it would be typed", () => {
    expect(commandLine(["npm", "install", "--package-lock-only"])).toBe("npm install --package-lock-only");
    expect(commandLine(["sh", "-c", "echo a b"])).toBe('sh -c "echo a b"');
    expect(commandLine(["x", ""])).toBe('x ""');
  });
  it("finds the plan of a conflicted path with or without the leading slash", () => {
    const plans = [{ path: "/web/yarn.lock", kind: "yarn" as const, command: ["yarn"], cwd: "/web" }];
    expect(planFor(plans, "web/yarn.lock")?.kind).toBe("yarn");
    expect(planFor(plans, "/web/yarn.lock")?.kind).toBe("yarn");
    expect(planFor(plans, "/README.md")).toBeUndefined();
    expect(fileName("/web/yarn.lock")).toBe("yarn.lock");
  });
});
