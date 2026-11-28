// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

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

/** The nodes without the ones a plugin marked `hidden` (a notebook's outputs); a changed node
 *  that is left with nothing to show disappears, as one that only changed layout does. */
export function withoutHidden(nodes: StructureNode[]): StructureNode[] {
  const out: StructureNode[] = [];
  for (const node of nodes) {
    if (node.hidden) continue;
    const children = node.children ? withoutHidden(node.children) : undefined;
    const hadChildren = (node.children?.length ?? 0) > 0;
    if (node.change === "changed" && hadChildren && (children?.length ?? 0) === 0 && node.before === undefined && node.after === undefined) continue;
    out.push(children ? { ...node, children } : node);
  }
  return out;
}

/** How many hidden nodes there are (for "Show outputs (3)"). */
export function countHidden(nodes: StructureNode[]): number {
  let n = 0;
  for (const node of nodes) {
    if (node.hidden) n++;
    if (node.children) n += countHidden(node.children);
  }
  return n;
}
