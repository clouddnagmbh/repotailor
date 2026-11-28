// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The state of "Repository maintenance" (wave 4, strand B): the branch candidates, the large
// files and the health report of the active repository (reads only), the cleanup preview and the
// result. Cleaning up is one operation; the shell's undo takes it back like any other.

import { BackendError } from "../commands/backend";
import type {
  BranchReport,
  DryRun,
  HealthFinding,
  HealthFix,
  HealthReport,
  LargeFiles,
  OperationResult,
} from "../commands/types";
import type { AppState } from "../state/app.svelte";
import type { GitViews } from "@tailor-kit/git-ui";

export function words(e: unknown): string {
  return e instanceof BackendError || e instanceof Error ? e.message : String(e);
}

export function size(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = bytes / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

/** Why a branch is offered, in plain words. */
export function reasonText(r: BranchReport["candidates"][number]["reasons"][number]): string {
  switch (r.reason) {
    case "merged":
      return `merged into ${r.into}`;
    case "gone":
      return `${r.upstream} is gone from the server`;
    case "stale":
      return `no commit for ${r.days} days`;
  }
}

/** The label of the button that applies a fix. */
export function fixLabel(fix: HealthFix): string {
  switch (fix.fix) {
    case "prune-snapshots":
      return "Time machine settings";
    case "download-lfs":
      return "Download LFS files";
    case "init-submodules":
      return "Initialize submodules";
    case "set-upstream":
      return `Publish ${fix.branch}`;
    case "finish-operation":
      return "Continue or abort";
    case "switch-branch":
      return "Show branches";
  }
}

export class MaintenanceStore {
  branches = $state<BranchReport | null>(null);
  large = $state<LargeFiles | null>(null);
  health = $state<HealthReport | null>(null);
  /** The short names ticked for the cleanup. */
  picked = $state<string[]>([]);
  plan = $state<DryRun | null>(null);
  busy = $state(false);
  error = $state<string | null>(null);
  notice = $state<string | null>(null);
  loaded = $state(false);
  staleDays = $state(90);
  /** The "large" threshold in MiB. */
  minMiB = $state(5);

  constructor(
    private readonly app: AppState,
    private readonly views: GitViews,
  ) {}

  /** Changes whenever the repository was reloaded (an action, an undo): the view reads again. */
  get reloaded(): number {
    return this.app.reloadCount;
  }

  async refresh(): Promise<void> {
    const b = this.app.backend.maintenance;
    try {
      const [branches, large, health] = await Promise.all([
        b.branches(this.staleDays),
        b.largeFiles({ min_bytes: Math.round(this.minMiB * 1024 * 1024) }),
        b.health(),
      ]);
      this.branches = branches;
      this.large = large;
      this.health = health;
      const names = new Set(branches.candidates.map((c) => c.name));
      this.picked = this.picked.filter((n) => names.has(n));
      this.error = null;
    } catch (e) {
      this.error = words(e);
    } finally {
      this.loaded = true;
    }
  }

  toggle(name: string, on: boolean): void {
    this.picked = on ? [...new Set([...this.picked, name])] : this.picked.filter((n) => n !== name);
    this.plan = null;
  }

  selectAll(): void {
    this.picked = (this.branches?.candidates ?? []).map((c) => c.name);
    this.plan = null;
  }

  async preview(): Promise<void> {
    this.busy = true;
    this.error = null;
    this.notice = null;
    try {
      this.plan = await this.app.backend.maintenance.cleanupPlan({ branches: this.picked });
    } catch (e) {
      this.plan = null;
      this.error = words(e);
    } finally {
      this.busy = false;
    }
  }

  cancelPlan(): void {
    this.plan = null;
  }

  async cleanup(): Promise<void> {
    await this.#do(async () => {
      const r: OperationResult = await this.app.backend.maintenance.cleanup({ branches: this.picked });
      this.notice = r.message;
      this.plan = null;
      this.picked = [];
    });
  }

  /** Applies the fix of a finding: an action the app already has. */
  async fix(finding: HealthFinding): Promise<void> {
    const fix = finding.fix;
    if (!fix) return;
    switch (fix.fix) {
      case "prune-snapshots":
        history.replaceState(null, "", "#settings/timemachine");
        this.notice = "Open the settings with ⌘/Ctrl+, and look at the time machine page: it says how long snapshots are kept.";
        return;
      case "switch-branch":
        this.views.open({ kind: "graph" });
        return;
      case "finish-operation":
        this.views.open({ kind: "merge" });
        return;
      case "download-lfs":
        return this.#do(async () => void (this.notice = (await this.app.backend.lfs.pull([])).message));
      case "init-submodules":
        return this.#do(async () => void (this.notice = (await this.app.backend.submodules.update({ init: true, recursive: true })).message));
      case "set-upstream":
        return this.#do(async () => {
          await this.app.backend.git.apply({ action: "publish", branch: fix.branch, remote: "origin" });
          this.notice = `Published ${fix.branch}.`;
        });
    }
  }

  async #do(run: () => Promise<void>): Promise<void> {
    this.busy = true;
    this.error = null;
    this.notice = null;
    try {
      await run();
      await this.app.reload();
      await this.refresh();
    } catch (e) {
      this.error = words(e);
    } finally {
      this.busy = false;
    }
  }
}
