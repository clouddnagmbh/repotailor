// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand A: the reference tree of the sidebar. Names fold at `/` (`feature/login/ui`
// becomes `feature` › `login` › `ui`), folders first, then by name; a filter keeps the matching
// leaves with their folders. Pure, so it is tested without a view.

import type { GitRef } from "@tailor-kit/git-ui/types";

export interface TreeNode {
  /** Unique within the tree: the path from the root. */
  key: string;
  /** Last segment. */
  name: string;
  /** Set on leaves (and on a branch that is also a folder, like `release` and `release/1`). */
  ref?: GitRef;
  children: TreeNode[];
}

const byName = (a: TreeNode, b: TreeNode) => a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true });

/** Builds the tree of `refs`, naming each by `label(ref)` (default `ref.name`). */
export function buildTree(refs: readonly GitRef[], label: (r: GitRef) => string = (r) => r.name): TreeNode[] {
  const root: TreeNode = { key: "", name: "", children: [] };
  for (const ref of refs) {
    let at = root;
    const parts = label(ref).split("/").filter((p) => p !== "");
    parts.forEach((part, i) => {
      const key = at.key === "" ? part : `${at.key}/${part}`;
      let node = at.children.find((c) => c.name === part);
      if (!node) {
        node = { key, name: part, children: [] };
        at.children.push(node);
      }
      if (i === parts.length - 1) node.ref = ref;
      at = node;
    });
  }
  const sort = (nodes: TreeNode[]) => {
    nodes.sort((a, b) => Number(a.children.length === 0) - Number(b.children.length === 0) || byName(a, b));
    for (const n of nodes) sort(n.children);
  };
  sort(root.children);
  return root.children;
}

/** The nodes whose name (or whose descendants' names) contains `query`, case-insensitive. */
export function filterTree(nodes: readonly TreeNode[], query: string): TreeNode[] {
  const q = query.trim().toLowerCase();
  if (q === "") return [...nodes];
  const keep = (n: TreeNode): TreeNode | null => {
    const children = n.children.map(keep).filter((c): c is TreeNode => c !== null);
    const own = n.key.toLowerCase().includes(q);
    // A folder that matches by its own name keeps everything below it.
    if (own && n.children.length > 0 && children.length === 0) return { ...n };
    return own || children.length > 0 ? { ...n, children } : null;
  };
  return nodes.map(keep).filter((n): n is TreeNode => n !== null);
}

/** Number of leaves (refs) below and including `nodes`. */
export function countRefs(nodes: readonly TreeNode[]): number {
  return nodes.reduce((n, node) => n + (node.ref ? 1 : 0) + countRefs(node.children), 0);
}
