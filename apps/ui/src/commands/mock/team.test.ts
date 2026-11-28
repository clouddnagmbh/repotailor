// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { describe as words } from "../../team/describe";
import type { TeamRules } from "../types";
import { MockTeam, violationsOf } from "./team";

const rules: TeamRules = {
  version: 1,
  protected: { branches: ["main"], direct_commits: "block" },
  commits: { convention: "conventional", level: "block", types: ["feat", "fix"], scopes: ["ui"], subject_max: 20, issue: "[A-Z]+-[0-9]+", signoff: true, signed: false },
  branches: { level: "warn" },
  templates: {},
  ai: { enabled: true },
};

describe("team rules mock", () => {
  it("repeats the commit rules of the core", () => {
    const ok = "feat(ui): button\n\nPROJ-1\n\nSigned-off-by: A <a@b.c>";
    expect(violationsOf(rules, ok)).toEqual([]);
    const rule = (m: string) => violationsOf(rules, m).map((v) => v.rule);
    expect(rule("button\n\nPROJ-1\n\nSigned-off-by: A <a@b.c>")).toEqual(["commits.convention"]);
    expect(rule("wip(ui): b\n\nPROJ-1\n\nSigned-off-by: A <a@b.c>")).toEqual(["commits.types"]);
    expect(rule("feat(db): b\n\nPROJ-1\n\nSigned-off-by: A <a@b.c>")).toEqual(["commits.scopes"]);
    expect(rule("feat(ui): b\n\nSigned-off-by: A <a@b.c>")).toEqual(["commits.issue"]);
    expect(rule("feat(ui): b\n\nPROJ-1")).toEqual(["commits.signoff"]);
    expect(rule(`feat(ui): ${"x".repeat(30)}\n\nPROJ-1\n\nSigned-off-by: A <a@b.c>`)).toEqual(["commits.subject_max"]);
  });

  it("creates the file once and refuses a second one", async () => {
    const team = new MockTeam();
    expect((await team.rules()).found).toBe(false);
    const done = await team.init(rules);
    expect(done.operation.action).toBe("team-init");
    expect((await team.rules()).found).toBe(true);
    await expect(team.init(rules)).rejects.toThrow("exists");
  });

  it("says each rule in words", () => {
    const lines = words(rules);
    expect(lines.map((l) => l.key)).toEqual(["protected", "commits"]);
    expect(lines[0]?.text).toContain("a direct commit blocks");
  });
});
