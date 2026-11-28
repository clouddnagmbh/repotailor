// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { conventionalProblem, formatConventional, parseConventional, templateMessage } from "./sync-text";

describe("commit form texts (strand F)", () => {
  it("starts the message from the template without Git's comment lines", () => {
    expect(templateMessage("Subject\n\n# Explain why\nWhy:\n\n# end\n\n")).toBe("Subject\n\nWhy:");
    expect(templateMessage("a\r\nb\r\n")).toBe("a\nb");
  });

  it("writes a Conventional Commit with scope, breaking change and body", () => {
    const c = { type: "feat", scope: "api", breaking: true, breakingNote: "the v1 routes are gone", description: "add v2 routes ", body: "Longer text." };
    expect(formatConventional(c)).toBe("feat(api)!: add v2 routes\n\nLonger text.\n\nBREAKING CHANGE: the v1 routes are gone");
    expect(formatConventional({ ...c, scope: "", breaking: false, body: "" })).toBe("feat: add v2 routes");
  });

  it("reads a message back, and a plain one becomes the description", () => {
    expect(parseConventional("fix(ui)!: no crash\n\nBody\n\nBREAKING CHANGE: x")).toEqual({
      type: "fix",
      scope: "ui",
      breaking: true,
      breakingNote: "x",
      description: "no crash",
      body: "Body",
    });
    expect(parseConventional("Make it work\n\nbecause")).toMatchObject({ type: "feat", scope: "", breaking: false, description: "Make it work", body: "because" });
    const round = "docs(readme): explain\n\nMore";
    expect(formatConventional(parseConventional(round))).toBe(round);
  });

  it("says what is missing", () => {
    const ok = parseConventional("fix: x");
    expect(conventionalProblem(ok)).toBeNull();
    expect(conventionalProblem({ ...ok, description: " " })).toMatch(/Describe/);
    expect(conventionalProblem({ ...ok, scope: "a b" })).toMatch(/scope/);
    expect(conventionalProblem({ ...ok, type: "nope" })).toMatch(/type/);
  });
});
