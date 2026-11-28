// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `BackApi` (wave 8): the places the mock repository has been on, like the HEAD reflog
// of the Rust side. Every switch through the mock Git (`checkout`, `apply` of a switch or of a
// branch creation that switches) is recorded; going back is the same switch again, so the mock's
// undo sees it as one action. Same rules as `rpt_app::back`: nothing to go back to is refused, a
// deleted branch is refused with its name, and going back twice returns to where it started.

import type { GitAction } from "@tailor-kit/git-ui/types";
import type { MockGit } from "@tailor-kit/git-ui/mock";

import { BackendError, type BackApi } from "../backend";
import type { PreviousBranch } from "../types";

export class MockBack implements BackApi {
  /** Branches left behind, newest last (`from` of each `moving from X to Y`). */
  private readonly left: string[] = [];

  constructor(private readonly git: MockGit) {
    const checkout = git.checkout.bind(git);
    git.checkout = async (branch: string) => {
      await this.record(() => checkout(branch));
    };
    const apply = git.apply.bind(git);
    git.apply = async (action: GitAction, ...rest: unknown[]) => {
      const switches = action.action === "switch" || (action.action === "create-branch" && action.switch);
      if (!switches) return (apply as (a: GitAction, ...r: unknown[]) => ReturnType<typeof apply>)(action, ...rest);
      let result!: Awaited<ReturnType<typeof apply>>;
      await this.record(async () => {
        result = await (apply as (a: GitAction, ...r: unknown[]) => ReturnType<typeof apply>)(action, ...rest);
      });
      return result;
    };
    const createBranch = git.createBranch.bind(git);
    git.createBranch = async (name: string, checkout: boolean) => {
      if (!checkout) return createBranch(name, checkout);
      await this.record(() => createBranch(name, checkout));
    };
  }

  private async branch(): Promise<string | null> {
    return (await this.git.status()).branch;
  }

  private async record(run: () => Promise<void>): Promise<void> {
    const before = await this.branch();
    await run();
    const after = await this.branch();
    if (before && after && before !== after) this.left.push(before);
  }

  async previous(): Promise<PreviousBranch | null> {
    const now = await this.branch();
    const name = this.left[this.left.length - 1];
    if (!name || name === now) return null;
    const exists = (await this.git.branches()).some((b) => !b.remote && b.name === name);
    return { name, detached: false, target: name, exists };
  }

  async switchBack(): Promise<void> {
    const prev = await this.previous();
    if (!prev) throw new BackendError("invalid", "There is no previous branch to go back to.");
    if (!prev.exists) {
      throw new BackendError("invalid", `The branch ${prev.name} no longer exists, so there is nothing to go back to.`);
    }
    await this.git.apply({ action: "switch", target: prev.target });
  }
}
