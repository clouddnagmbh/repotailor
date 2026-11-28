// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import type { StructureNode } from "../commands/types";
import { count, countHidden, withoutFormatting, withoutHidden } from "./tree";

const node = (change: StructureNode["change"], label: string, children?: StructureNode[]): StructureNode => ({
  change,
  label,
  address: `/${label}`,
  ...(children ? { children } : {}),
});

describe("withoutFormatting", () => {
  it("drops layout-only nodes and the branches left empty", () => {
    const nodes = [
      node("unchanged", "a", [node("reformatted", "x")]),
      node("unchanged", "b", [node("changed", "y"), node("reformatted", "z")]),
      node("moved", "c"),
    ];
    const kept = withoutFormatting(nodes);
    expect(kept.map((n) => n.label)).toEqual(["b", "c"]);
    expect(kept[0]?.children?.map((n) => n.label)).toEqual(["y"]);
  });

  it("counts a kind through the whole tree", () => {
    expect(count([node("unchanged", "a", [node("added", "x"), node("added", "y")]), node("added", "z")], "added")).toBe(3);
  });
});

describe("withoutHidden", () => {
  const hidden = (label: string): StructureNode => ({ ...node("changed", label), hidden: true });
  it("drops hidden nodes and a changed cell that only had hidden ones", () => {
    const nodes = [
      node("changed", "cell 1", [hidden("outputs changed")]),
      node("changed", "cell 2", [node("changed", "line 3"), hidden("outputs changed")]),
      node("added", "cell 3"),
    ];
    const kept = withoutHidden(nodes);
    expect(kept.map((n) => n.label)).toEqual(["cell 2", "cell 3"]);
    expect(kept[0]?.children?.map((n) => n.label)).toEqual(["line 3"]);
    expect(countHidden(nodes)).toBe(2);
  });
});
