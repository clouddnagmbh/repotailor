// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `StacksApi` (wave 3, strand C): a demo stack on `main` (`feature/api`, `feature/ui` on
// it, `feature/docs` on that) where `feature/api` was amended, so the two above need a restack;
// restacking, pushing, the PR chain and git-flow change the demo the way the core changes a
// repository. Nothing is shared with the mock Git: the stack view is what this file shows.

import { BackendError, type StacksApi } from "../backend";
import type {
  DryRun,
  FlowConfig,
  FlowRequest,
  Operation,
  OperationResult,
  Stack,
  StackBranch,
  StackList,
  StackPullRequest,
} from "../types";

let seq = 0;

function operation(action: string, summary: string): Operation {
  return {
    id: `mock-stack-${++seq}`,
    action,
    summary,
    time: Math.floor(Date.now() / 1000),
    source: "app",
    worktree: "main",
    refs: [],
    undoable: true,
    interrupted: false,
  };
}

const result = (action: string, message: string): OperationResult => ({ message, operation: operation(action, message), reload: true });

const id = (n: number) => n.toString(16).padStart(40, "0");

function demo(): Stack {
  const mk = (name: string, parent: string | undefined, n: number, extra: Partial<StackBranch>): StackBranch => ({
    name,
    parent,
    base: id(n),
    tip: id(n + 100),
    commits: 2,
    needs_restack: false,
    published: true,
    behind_remote: 0,
    ...extra,
  });
  return {
    trunk: "main",
    branches: [
      mk("feature/api", undefined, 1, { behind_remote: 1 }),
      mk("feature/ui", "feature/api", 2, { needs_restack: true, commits: 3 }),
      mk("feature/docs", "feature/ui", 3, { needs_restack: true, commits: 1 }),
    ],
  };
}

export class MockStacks implements StacksApi {
  #stacks: Stack[] = [demo()];
  #flow: FlowConfig = { initialized: false, master: "main", develop: "develop", feature: "feature/", release: "release/", hotfix: "hotfix/", version_tag: "" };

  #snapshot(): StackList {
    return { stacks: structuredClone(this.#stacks) };
  }

  #find(branch: string): { stack: Stack; index: number } {
    for (const stack of this.#stacks) {
      const index = stack.branches.findIndex((b) => b.name === branch);
      if (index >= 0) return { stack, index };
    }
    throw new BackendError("not-found", `${branch} is no part of a stack`);
  }

  async list(): Promise<StackList> {
    return this.#snapshot();
  }

  async track(branch: string, parent: string): Promise<StackList> {
    if (branch === parent) throw new BackendError("invalid", "a branch cannot be stacked on itself");
    const onTop = this.#stacks.find((s) => s.branches[s.branches.length - 1]?.name === parent);
    const entry: StackBranch = { name: branch, parent: onTop ? parent : undefined, base: id(50), tip: id(150), commits: 1, needs_restack: false, published: false, behind_remote: 0 };
    if (onTop) onTop.branches.push(entry);
    else this.#stacks.push({ trunk: parent, branches: [entry] });
    return this.#snapshot();
  }

  async untrack(branch: string): Promise<StackList> {
    const { stack, index } = this.#find(branch);
    stack.branches.splice(index, 1);
    const above = stack.branches[index];
    if (above) above.parent = stack.branches[index - 1]?.name;
    this.#stacks = this.#stacks.filter((s) => s.branches.length > 0);
    return this.#snapshot();
  }

  async create(name: string, parent: string): Promise<OperationResult> {
    await this.track(name, parent);
    return result("stack-create", `Create ${name} on top of ${parent}`);
  }

  #moving(from: string): StackBranch[] {
    const { stack, index } = this.#find(from);
    return stack.branches.slice(index).filter((b) => b.needs_restack);
  }

  async restackPlan(from: string): Promise<DryRun> {
    const moving = this.#moving(from);
    return {
      id: "",
      summary: moving.length === 0 ? "Every branch already sits on its parent." : `Restacks ${moving.length} branches onto their parents; each moves once, the backups keep the old commits for Undo.`,
      refs: moving.map((b) => ({ name: `refs/heads/${b.name}`, before: b.tip, after: id(Number.parseInt(b.tip.slice(-3), 16) + 1000) })),
      graph: { commits: [], refs: [], detached: false, more: false },
      left_behind: moving.map((b) => b.tip),
      files: [],
      conflicts: [],
      warnings: [],
      blocked: moving.length === 0 ? { reason: "nothing-to-do", message: "Nothing to restack: every branch already sits on its parent." } : undefined,
      exact: false,
    };
  }

  async restack(from: string): Promise<OperationResult> {
    const moving = this.#moving(from);
    if (moving.length === 0) throw new BackendError("git", "Nothing to restack: every branch already sits on its parent.");
    for (const b of moving) {
      b.needs_restack = false;
      b.tip = id(Number.parseInt(b.tip.slice(-3), 16) + 1000);
      b.behind_remote = b.published ? 1 : 0;
    }
    return result("stack-restack", `Restacked ${moving.length} branches.`);
  }

  async push(branch: string): Promise<OperationResult> {
    const { stack } = this.#find(branch);
    const todo = stack.branches.filter((b) => !b.published || b.behind_remote > 0);
    if (todo.length === 0) throw new BackendError("git", "Everything is on the server already.");
    for (const b of todo) {
      b.published = true;
      b.behind_remote = 0;
    }
    return result("stack-push", `Pushed ${todo.length} branches: ${todo.map((b) => b.name).join(", ")}.`);
  }

  async pullRequests(branch: string): Promise<StackPullRequest[]> {
    const { stack } = this.#find(branch);
    const unpublished = stack.branches.find((b) => !b.published);
    if (unpublished) throw new BackendError("git", `${unpublished.name} is not on the server yet: push the stack first, then open the pull requests.`);
    let number = 40;
    return stack.branches.map((b) => {
      b.pull_request ??= { number: ++number, url: `https://example.test/pull/${number}`, state: "open", base: b.parent ?? stack.trunk };
      return { ...b.pull_request };
    });
  }

  async flowConfig(): Promise<FlowConfig> {
    return { ...this.#flow };
  }

  async flowInit(config: FlowConfig): Promise<OperationResult> {
    this.#flow = { ...config, initialized: true };
    return result("flow-init", "Set up Git-Flow.");
  }

  #check(): void {
    if (!this.#flow.initialized) throw new BackendError("invalid", "Git-Flow is not set up in this repository yet; initialize it first.");
  }

  async flowStart(request: FlowRequest): Promise<OperationResult> {
    this.#check();
    return result("flow-start", `Start ${request.kind} ${request.name}.`);
  }

  async flowFinish(request: FlowRequest): Promise<OperationResult> {
    this.#check();
    return result("flow-finish", `Finish ${request.kind} ${request.name}.`);
  }
}
