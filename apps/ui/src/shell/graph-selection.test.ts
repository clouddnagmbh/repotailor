// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import type { GitGraphCommit } from "@tailor-kit/git-ui/types";
import { describe, expect, it } from "vitest";

import { graphSelection } from "./graph-selection";
import { LayoutState } from "./layout.svelte";

const commit = (oid: string) => ({ oid }) as GitGraphCommit;

describe("graphSelection", () => {
  it("makes the graph's commit the selection without opening the inspector", () => {
    const l = new LayoutState(false);
    const told = graphSelection(l);
    told(commit("a1"));
    expect(l.selection).toEqual({ commit: "a1" });
    expect(l.inspectorOpen).toBe(false);
    told(commit("b2"));
    expect(l.selection).toEqual({ commit: "b2" });
  });

  it("withdraws its selection when the graph closes", () => {
    const l = new LayoutState(false);
    const told = graphSelection(l);
    told(commit("a1"));
    told(null);
    expect(l.selection).toEqual({});
  });

  it("leaves a selection made elsewhere in the meantime", () => {
    const l = new LayoutState(false);
    const told = graphSelection(l);
    told(commit("a1"));
    l.select({ path: "/README.md" });
    told(null);
    expect(l.selection).toEqual({ path: "/README.md" });
    told(null);
    expect(l.selection).toEqual({ path: "/README.md" });
  });
});
