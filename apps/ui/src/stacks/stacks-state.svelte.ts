// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The state of the stack view (wave 3, strand C): the stacks of the active repository as the
// core lists them (local reads only), the pull requests the host knows joined in by branch name
// (the kit's review API; absent without a token), the restack preview and the last result.
// Every write answers with an operation; the shell's undo takes it back like any other.

import { BackendError } from "../commands/backend";
import type { DryRun, FlowConfig, FlowKind, OperationResult, Stack, StackBranch, StackPullRequest } from "../commands/types";
import type { AppState } from "../state/app.svelte";

export function words(e: unknown): string {
  return e instanceof BackendError || e instanceof Error ? e.message : String(e);
}

/** The branches of a stack that need a restack, bottom first. */
export function needing(stack: Stack): StackBranch[] {
  return stack.branches.filter((b) => b.needs_restack);
}

/** What a stack still has to send: unpublished branches and ones the server has other commits of. */
export function unsent(stack: Stack): StackBranch[] {
  return stack.branches.filter((b) => !b.published || b.behind_remote > 0);
}

export class StacksStore {
  stacks = $state<Stack[]>([]);
  problems = $state<string[]>([]);
  flow = $state<FlowConfig | null>(null);
  plan = $state<{ from: string; dry: DryRun } | null>(null);
  busy = $state(false);
  error = $state<string | null>(null);
  notice = $state<string | null>(null);
  loaded = $state(false);
  /** A branch the menu asked to stack a new one on; the form takes it as the parent. */
  parentHint = $state("");
  /** The branch of the stack the last "Open pull requests" opened for, with the answers. */
  chain = $state<StackPullRequest[] | null>(null);

  constructor(private readonly app: AppState) {}

  async refresh(): Promise<void> {
    try {
      const [list, flow] = await Promise.all([this.app.backend.stacks.list(), this.app.backend.stacks.flowConfig()]);
      const prs = await this.#hostPulls();
      this.stacks = list.stacks.map((s) => ({
        ...s,
        branches: s.branches.map((b) => ({ ...b, pull_request: b.pull_request ?? prs.get(b.name) })),
      }));
      this.problems = list.problems ?? [];
      this.flow = flow;
      this.error = null;
    } catch (e) {
      this.error = words(e);
    } finally {
      this.loaded = true;
    }
  }

  /** Open pull requests by source branch; the host being unreachable or without token is not an error here. */
  async #hostPulls(): Promise<Map<string, StackPullRequest>> {
    const out = new Map<string, StackPullRequest>();
    try {
      for (const p of await this.app.backend.review.list()) {
        out.set(p.source, { number: p.number, url: p.url, state: p.state, base: p.target });
      }
    } catch {
      // No host, no token: the view shows no pull request state.
    }
    return out;
  }

  async #do(run: () => Promise<OperationResult | void>): Promise<boolean> {
    this.busy = true;
    this.error = null;
    this.notice = null;
    try {
      const r = await run();
      if (r) this.notice = r.message;
      await this.app.reload();
      await this.refresh();
      return true;
    } catch (e) {
      this.error = words(e);
      return false;
    } finally {
      this.busy = false;
    }
  }

  track = (branch: string, parent: string) => this.#do(async () => void (await this.app.backend.stacks.track(branch, parent)));
  untrack = (branch: string) => this.#do(async () => void (await this.app.backend.stacks.untrack(branch)));
  create = (name: string, parent: string) => this.#do(() => this.app.backend.stacks.create(name, parent));
  push = (branch: string) => this.#do(() => this.app.backend.stacks.push(branch));

  async preview(from: string): Promise<void> {
    this.busy = true;
    this.error = null;
    try {
      this.plan = { from, dry: await this.app.backend.stacks.restackPlan(from) };
    } catch (e) {
      this.error = words(e);
    } finally {
      this.busy = false;
    }
  }

  cancelPlan(): void {
    this.plan = null;
  }

  async restack(): Promise<void> {
    const plan = this.plan;
    if (!plan) return;
    if (await this.#do(() => this.app.backend.stacks.restack(plan.from))) this.plan = null;
  }

  async pullRequests(branch: string): Promise<void> {
    await this.#do(async () => {
      this.chain = await this.app.backend.stacks.pullRequests(branch);
    });
  }

  flowInit = (config: FlowConfig) => this.#do(() => this.app.backend.stacks.flowInit(config));
  flowStart = (kind: FlowKind, name: string) => this.#do(() => this.app.backend.stacks.flowStart({ kind, name }));
  flowFinish = (kind: FlowKind, name: string) => this.#do(() => this.app.backend.stacks.flowFinish({ kind, name }));
}

/** The flow branch `branch` is, with its name without the prefix. */
export function flowBranch(config: FlowConfig, branch: string): { kind: FlowKind; name: string } | null {
  for (const kind of ["feature", "release", "hotfix"] as const) {
    const prefix = config[kind];
    if (branch.startsWith(prefix) && branch.length > prefix.length) return { kind, name: branch.slice(prefix.length) };
  }
  return null;
}
