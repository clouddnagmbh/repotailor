// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `MaintenanceApi` (wave 4, strand B) on the kit's in-memory Git: the branch candidates
// are worked out from its graph the way the core does (merged into `main`, tip older than the
// threshold; `main` and the current branch are kept), cleaning up deletes the branches through the
// kit's `delete-branch` (so the mock's undo takes them back), large files and the health report
// are a fixed demo. The real service is `rpt_app::maintenance`.

import type { GitApi } from "@tailor-kit/git-ui/api";
import type { GitGraphPage } from "@tailor-kit/git-ui/types";

import { BackendError, type MaintenanceApi } from "../backend";
import type {
  BranchCandidate,
  BranchReport,
  CleanupRequest,
  DryRun,
  HealthReport,
  KeptBranch,
  LargeFileQuery,
  LargeFiles,
  OperationResult,
} from "../types";

/** As `rpt_app::maintenance::DEFAULT_STALE_DAYS`. */
const DEFAULT_STALE_DAYS = 90;
const DEFAULT_LARGE_BYTES = 5 * 1024 * 1024;
const DAY = 86_400;
const PREFIX = "refs/heads/";

/** The commits `tips` reach, through the parents of `page`. */
function reach(page: GitGraphPage, tips: string[]): Set<string> {
  const parents = new Map(page.commits.map((c) => [c.oid, c.parents]));
  const seen = new Set<string>();
  const todo = [...tips];
  for (let id = todo.pop(); id !== undefined; id = todo.pop()) {
    if (seen.has(id)) continue;
    seen.add(id);
    todo.push(...(parents.get(id) ?? []));
  }
  return seen;
}

const DEMO_BLOBS: LargeFiles = {
  blobs: [
    { oid: "a".repeat(40), path: "/assets/intro.mp4", size: 48_300_000, commit: "1".repeat(40), time: 1_700_000_000, in_head: true, lfs: false },
    { oid: "b".repeat(40), path: "/dist/app-1.0.zip", size: 17_200_000, commit: "2".repeat(40), time: 1_700_100_000, in_head: false, lfs: false },
    { oid: "c".repeat(40), path: "/design/hero.psd", size: 9_400_000, commit: "3".repeat(40), time: 1_700_200_000, in_head: true, lfs: true },
  ],
  scanned_commits: 214,
  truncated: false,
};

const DEMO_HEALTH: HealthReport = {
  findings: [
    {
      id: "detached-head",
      severity: "warning",
      title: "HEAD is not on a branch",
      detail: "New commits made here belong to no branch and are easy to lose. Switch to a branch, or create one here first.",
      fix: { fix: "switch-branch" },
    },
    {
      id: "snapshots-size",
      severity: "info",
      title: "RepoTailor's own history takes 312.0 MiB",
      detail:
        "Snapshots and the operation log make Undo and the time machine possible. Applying the retention now removes what is older than the time machine keeps.",
      fix: { fix: "prune-snapshots" },
    },
  ],
  objects: { loose: 1204, packs: 2, bytes: 96_000_000 },
  own: { snapshots: 41, operations: 18, bytes: 327_000_000 },
};

export class MockMaintenance implements MaintenanceApi {
  #seq = 0;

  constructor(private readonly git: () => GitApi) {}

  async branches(staleDays?: number): Promise<BranchReport> {
    const git = this.git();
    const days = staleDays ?? DEFAULT_STALE_DAYS;
    const page = await git.graph({ skip: 0, limit: 5000 });
    const time = new Map(page.commits.map((c) => [c.oid, c.time]));
    const locals = page.refs.filter((r) => r.full.startsWith(PREFIX));
    const main = locals.find((r) => r.name === "main") ?? locals.find((r) => r.name === "master");
    const merged = main ? reach(page, [main.target]) : new Set<string>();
    const now = Math.floor(Date.now() / 1000);
    const candidates: BranchCandidate[] = [];
    const kept: KeptBranch[] = [];
    for (const r of locals) {
      const reasons: BranchCandidate["reasons"] = [];
      if (main && merged.has(r.target)) reasons.push({ reason: "merged", into: main.name });
      const age = Math.floor((now - (time.get(r.target) ?? now)) / DAY);
      if (days > 0 && age >= days) reasons.push({ reason: "stale", days: age });
      if (reasons.length === 0) continue;
      if (r.name === main?.name) kept.push({ name: r.name, why: "protected" });
      else if (r.current) kept.push({ name: r.name, why: "current" });
      else {
        const others = locals.filter((o) => o.name !== r.name).map((o) => o.target);
        const unique = [...reach(page, [r.target])].filter((c) => !reach(page, others).has(c)).length;
        candidates.push({ name: r.name, tip: r.target, time: time.get(r.target) ?? now, reasons, unique_commits: unique });
      }
    }
    return { default_branch: main?.name, candidates, kept };
  }

  async largeFiles(query: LargeFileQuery): Promise<LargeFiles> {
    const min = query.min_bytes ?? DEFAULT_LARGE_BYTES;
    const all = DEMO_BLOBS.blobs.filter((b) => b.size >= min);
    const limit = query.limit ?? 50;
    return { blobs: all.slice(0, limit), scanned_commits: DEMO_BLOBS.scanned_commits, truncated: all.length > limit };
  }

  async health(): Promise<HealthReport> {
    return structuredClone(DEMO_HEALTH);
  }

  async #chosen(request: CleanupRequest): Promise<BranchCandidate[]> {
    if (request.branches.length === 0) throw new BackendError("invalid", "Choose at least one branch to delete.");
    const report = await this.branches();
    return [...new Set(request.branches)].map((name) => {
      const c = report.candidates.find((x) => x.name === name);
      if (c) return c;
      const k = report.kept?.find((x) => x.name === name);
      if (k?.why === "protected") throw new BackendError("invalid", `${name} is protected and is never deleted here.`);
      if (k) throw new BackendError("invalid", `${name} is checked out; switch away first.`);
      throw new BackendError("invalid", `${name} is not a branch that needs cleaning up.`);
    });
  }

  async cleanupPlan(request: CleanupRequest): Promise<DryRun> {
    const picked = await this.#chosen(request);
    const page = await this.git().graph({ skip: 0, limit: 200 });
    const gone = new Set(picked.map((c) => PREFIX + c.name));
    const left = new Set(picked.map((c) => c.tip));
    const remaining = page.refs.filter((r) => !gone.has(r.full));
    const alive = reach(page, remaining.map((r) => r.target));
    return {
      id: "",
      summary: `Deletes ${picked.length === 1 ? "1 branch" : `${picked.length} branches`} (${picked.map((c) => c.name).join(", ")}). Nothing else changes; Undo brings every one back at its tip.`,
      refs: picked.map((c) => ({ name: PREFIX + c.name, before: c.tip, after: null })),
      graph: { ...page, refs: remaining, commits: page.commits.map((c) => ({ ...c, refs: (c.refs ?? []).filter((f) => !gone.has(f)) })) },
      left_behind: [...reach(page, [...left])].filter((c) => !alive.has(c)),
      files: [],
      warnings: picked
        .filter((c) => c.unique_commits > 0)
        .map((c) => `${c.name} has ${c.unique_commits === 1 ? "1 commit" : `${c.unique_commits} commits`} on no other branch; the backup keeps ${c.unique_commits === 1 ? "it" : "them"} for Undo.`),
      exact: true,
    };
  }

  async cleanup(request: CleanupRequest): Promise<OperationResult> {
    const picked = await this.#chosen(request);
    const git = this.git();
    for (const c of picked) await git.apply({ action: "delete-branch", name: c.name, force: true });
    const n = picked.length === 1 ? "1 branch" : `${picked.length} branches`;
    return {
      message: `Deleted ${n}.`,
      operation: {
        id: `mock-cleanup-${++this.#seq}`,
        action: "cleanup-branches",
        summary: `Delete ${n}`,
        time: Math.floor(Date.now() / 1000),
        source: "app",
        worktree: "main",
        refs: [],
        undoable: true,
        interrupted: false,
      },
      reload: true,
    };
  }
}
