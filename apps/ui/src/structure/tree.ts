// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Pure helpers of the structure view: hiding layout-only changes and summarising.

import type { StructureChange, StructureNode } from "../commands/types";

/** The nodes without the ones that only changed layout ("ignore formatting"); a branch that
 *  is left with no change at all disappears. Parents of kept nodes stay. */
export function withoutFormatting(nodes: StructureNode[]): StructureNode[] {
  const out: StructureNode[] = [];
  for (const node of nodes) {
    if (node.change === "reformatted") continue;
    const children = node.children ? withoutFormatting(node.children) : undefined;
    if (node.change === "unchanged" && node.children && (children?.length ?? 0) === 0) continue;
    out.push(children ? { ...node, children } : node);
  }
  return out;
}

export function count(nodes: StructureNode[], change: StructureChange): number {
  let n = 0;
  for (const node of nodes) {
    if (node.change === change) n++;
    if (node.children) n += count(node.children, change);
  }
  return n;
}

export const CHANGE_LABEL: Record<StructureChange, string> = {
  unchanged: "unchanged",
  added: "added",
  removed: "removed",
  changed: "changed",
  moved: "moved",
  reformatted: "reformatted",
};
