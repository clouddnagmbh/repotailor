// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock of the "Paste Git command" API (wave 4, strand A): splitting like `sh`, the forms it
// knows, a run as one operation of the mock's undo.

import { describe, expect, it } from "vitest";

import { MockBackend } from "../commands/mock";
import { split } from "../commands/mock/gitcmd";
import { isGitLine, line } from "./model";

describe("mock git command", () => {
  it("splits like sh and refuses shell syntax", () => {
    expect(split(`git commit -m 'it'"'"'s' && git push`).map((s) => s.words)).toEqual([
      ["git", "commit", "-m", "it's"],
      ["git", "push"],
    ]);
    expect(split("git log | head")[0]?.problem).toContain("Pipes");
    expect(split("git log > out")[0]?.problem).toContain("Redirections");
    expect(split("echo $(git rev-parse HEAD)")[0]?.problem).toContain("Command substitution");
    expect(split("# only a comment\n")).toEqual([]);
    expect(line(["git", "commit", "-m", "two words"])).toBe("git commit -m 'two words'");
    expect(isGitLine("  git status")).toBe(true);
    expect(isGitLine("$ git status")).toBe(true);
    expect(isGitLine("gitk")).toBe(false);
  });

  it("runs a form as one operation that undo takes back", async () => {
    const b = new MockBackend();
    const before = (await b.git.workingCopy()).branch;
    const p = await b.gitCommand.parse("git switch -c topic");
    const step = p.commands[0]?.step;
    expect(step).toEqual({ step: "action", action: { action: "create-branch", name: "topic", start: "HEAD", switch: true } });
    const plan = await b.gitCommand.plan(step!);
    expect(plan.plan?.command).toEqual(["git switch -c topic"]);
    const done = await b.gitCommand.run(step!);
    expect((await b.git.workingCopy()).branch).toBe("topic");
    const state = await b.undo.state();
    expect(state.undo?.id).toBe(done.operation.id);
    await b.undo.undo(done.operation.id);
    expect((await b.git.workingCopy()).branch).toBe(before);
  });

  it("refuses a force push without a lease", async () => {
    const b = new MockBackend();
    const p = await b.gitCommand.parse("git push --force");
    expect(p.commands[0]?.kind).toBe("unsupported");
    expect(p.commands[0]?.reason).toContain("--force-with-lease");
  });
});
