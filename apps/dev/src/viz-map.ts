// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The harness of the budget `viz_branch_map`: `window.drawBranchMap(n)` mounts the kit's branch map
// on a synthetic input of `n` branches and resolves with the milliseconds until it is on screen
// (layout, building the SVG, one painted frame). Never shipped.

import { BranchMap, syntheticBranchMap } from "@tailor-kit/git-ui";
import "@tailor-kit/ui/styles/tokens.css";
import "@tailor-kit/ui/styles/base.css";
import { mount, unmount } from "svelte";

declare global {
  interface Window {
    drawBranchMap: (branches: number) => Promise<{ ms: number; lines: number }>;
  }
}

const target = document.getElementById("app")!;
let current: ReturnType<typeof mount> | null = null;

window.drawBranchMap = async (branches) => {
  if (current) unmount(current);
  target.replaceChildren();
  const input = syntheticBranchMap(branches);
  const start = performance.now();
  current = mount(BranchMap, { target, props: { input } });
  await new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));
  const ms = performance.now() - start;
  return { ms, lines: target.querySelectorAll('[data-testid="branchmap-line"]').length };
};
