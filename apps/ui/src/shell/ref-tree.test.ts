// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import type { GitRef } from "@tailor-kit/git-ui/types";
import { describe, expect, it } from "vitest";

import { buildTree, countRefs, filterTree } from "./ref-tree";

const ref = (name: string, extra: Partial<GitRef> = {}): GitRef => ({
  full: `refs/heads/${name}`,
  name,
  kind: "local",
  target: "a".repeat(40),
  current: false,
  ahead: 0,
  behind: 0,
  ...extra,
});

describe("buildTree", () => {
  it("folds names at the slash, folders first, then by name", () => {
    const tree = buildTree([ref("main"), ref("feature/login/ui"), ref("feature/login"), ref("fix"), ref("feature/b")]);
    expect(tree.map((n) => n.name)).toEqual(["feature", "fix", "main"]);
    const feature = tree[0]!;
    expect(feature.ref).toBeUndefined();
    expect(feature.children.map((n) => n.name)).toEqual(["login", "b"]);
    // `feature/login` is a branch and a folder at once.
    expect(feature.children[0]!.ref?.name).toBe("feature/login");
    expect(feature.children[0]!.children[0]!.ref?.name).toBe("feature/login/ui");
  });

  it("groups remote branches by their remote through the label", () => {
    const refs = [ref("origin/main", { kind: "remote" }), ref("origin/feature/x", { kind: "remote" }), ref("upstream/main", { kind: "remote" })];
    expect(buildTree(refs).map((n) => n.name)).toEqual(["origin", "upstream"]);
  });

  it("orders numbers naturally", () => {
    expect(buildTree([ref("v10"), ref("v2")]).map((n) => n.name)).toEqual(["v2", "v10"]);
  });
});

describe("filterTree", () => {
  const tree = buildTree([ref("main"), ref("feature/login"), ref("feature/logout"), ref("release/1.0")]);

  it("keeps matching leaves with their folders", () => {
    const out = filterTree(tree, "login");
    expect(out.map((n) => n.name)).toEqual(["feature"]);
    expect(out[0]!.children.map((n) => n.name)).toEqual(["login"]);
  });

  it("keeps everything below a folder that matches by name", () => {
    expect(countRefs(filterTree(tree, "feature"))).toBe(2);
  });

  it("is case-insensitive and empty means all", () => {
    expect(countRefs(filterTree(tree, "MAIN"))).toBe(1);
    expect(countRefs(filterTree(tree, "  "))).toBe(4);
    expect(filterTree(tree, "nothing")).toEqual([]);
  });
});
