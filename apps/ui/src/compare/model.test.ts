// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import type { GitDiff, GitRef } from "@tailor-kit/git-ui/types";
import { describe, expect, it } from "vitest";

import { barWidths, countLines, defaults, refChoices } from "./model";

const diff = (kinds: ("added" | "removed" | "context")[]): GitDiff => ({
  path: "/a",
  binary: false,
  hunks: [{ old_start: 1, old_lines: 1, new_start: 1, new_lines: 1, lines: kinds.map((kind) => ({ kind, text: "x" })) }],
});
const ref = (name: string, kind: GitRef["kind"], current = false): GitRef => ({ full: name, name, kind, target: "t", current, ahead: 0, behind: 0 });

describe("compare numbers", () => {
  it("counts added and removed lines", () => {
    expect(countLines(diff(["added", "added", "removed", "context"]))).toEqual({ added: 2, removed: 1 });
  });
  it("bars: the largest is full, a small change stays visible, nothing is nothing", () => {
    expect(barWidths({ added: 10, removed: 10 }, 20)).toEqual({ add: 50, del: 50 });
    const small = barWidths({ added: 1, removed: 0 }, 100);
    expect(small.add).toBeGreaterThanOrEqual(4);
    expect(barWidths({ added: 0, removed: 0 }, 10)).toEqual({ add: 0, del: 0 });
  });
  it("pickers: locals, remotes, tags, no HEAD", () => {
    const choices = refChoices([ref("origin/main", "remote"), ref("HEAD", "head"), ref("v1", "tag"), ref("main", "local", true)]);
    expect(choices.map((c) => c.value)).toEqual(["main", "origin/main", "v1"]);
  });
  it("defaults: the branch against its upstream, else the default branch", () => {
    const refs = [ref("main", "local", true), ref("origin/main", "remote"), ref("topic", "local")];
    expect(defaults(refs, "main", "origin/main")).toEqual({ left: "main", right: "origin/main" });
    expect(defaults(refs, "topic", null)).toEqual({ left: "topic", right: "origin/main" });
  });
});
