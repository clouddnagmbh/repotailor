// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `TimeMachineApi` (wave 2, strand A): an in-memory timeline with a few operations and
// snapshots, restore previews with ref moves, files and line diffs, restoring as an operation
// of its own, the settings with the same rules as `.git/repotailor/config`, and an interrupted
// operation on request (`seedRecovery`, the dev harness's `?recovery=1`).

import type { GitDiff, GitGraphCommit, GitGraphPage } from "@tailor-kit/git-ui/types";

import { BackendError, type TimeMachineApi } from "../backend";
import type {
  DryRun,
  Operation,
  OperationResult,
  Recovery,
  RecoveryChoice,
  RestorePoint,
  Snapshot,
  SnapshotReason,
  TimeMachineSettings,
  TimelineEntry,
  TimelinePage,
  TimelineQuery,
} from "../types";

const HEAD = "1111111111111111111111111111111111111111";
const NEXT = "2222222222222222222222222222222222222222";

/** What each point holds of `README.md` (the diff of the preview). */
interface Point {
  readme: string;
  files: string[];
}

export class MockTimeMachine implements TimeMachineApi {
  #entries: TimelineEntry[] = [];
  #points = new Map<string, Point>();
  #settings: TimeMachineSettings = { enabled: true, interval_minutes: 5, keep_days: 14, max_file_bytes: 10 * 1024 * 1024 };
  #recovery: Recovery | null = null;
  #seq = 0;
  #now: number;

  constructor(now = Math.floor(Date.now() / 1000)) {
    this.#now = now - 3 * 3600;
    this.#snap("timer", { readme: "# Demo\n\nA small project.\n", files: ["/README.md"] });
    this.#tick(25 * 60);
    this.#snap("timer", { readme: "# Demo\n\nA small project, first draft.\n", files: ["/README.md", "/notes.txt"] });
    this.#tick(40 * 60);
    this.#op("commit", "Commit 2 files: Describe the project", {
      readme: "# Demo\n\nA small project, described.\n",
      files: ["/README.md", "/notes.txt"],
    });
    this.#now = now - 60;
  }

  #tick(secs: number): void {
    this.#now += secs;
  }

  #id(): string {
    return `${this.#now}-${++this.#seq}`;
  }

  #snap(reason: SnapshotReason, point: Point, operation?: string): Snapshot {
    const id = this.#id();
    const snap: Snapshot = {
      id,
      reference: `refs/repotailor/snapshots/main/${id}`,
      time: this.#now,
      reason,
      worktree: "main",
      commit: HEAD,
      head: HEAD,
      branch: "main",
      files: point.files,
      ...(operation ? { operation } : {}),
    };
    this.#points.set(`snapshot:${id}`, point);
    this.#entries.unshift({ kind: "snapshot", ...snap });
    return snap;
  }

  #op(action: string, summary: string, after: Point, extra: Partial<Operation> = {}): Operation {
    const id = `${this.#now + 1}-${++this.#seq}`;
    const before = this.#snap("before-action", this.#latestPoint(), id);
    this.#tick(1);
    const op: Operation = {
      id,
      action,
      summary,
      time: this.#now,
      source: "app",
      worktree: "main",
      refs: [{ name: "refs/heads/main", before: HEAD, after: NEXT }],
      files: after.files,
      snapshot: before.reference,
      undoable: true,
      interrupted: false,
      ...extra,
    };
    this.#points.set(`after:${id}`, after);
    this.#points.set(`before:${id}`, this.#points.get(`snapshot:${before.id}`)!);
    this.#entries.unshift({ kind: "operation", ...op });
    return op;
  }

  #latestPoint(): Point {
    for (const e of this.#entries) {
      const p = this.#points.get(e.kind === "snapshot" ? `snapshot:${e.id}` : `after:${e.id}`);
      if (p) return p;
    }
    return { readme: "# Demo\n\nA small project.\n", files: [] };
  }

  #point(point: RestorePoint): Point {
    const key =
      point.kind === "snapshot" ? `snapshot:${point.id}` : `${point.before ? "before" : "after"}:${point.id}`;
    const p = this.#points.get(key);
    if (!p) throw new BackendError("not-found", `the point ${point.id} no longer exists`);
    return p;
  }

  /** An operation the last run did not finish (the recovery hint). */
  seedRecovery(): void {
    this.#recovery = {
      id: `${this.#now}-99`,
      action: "switch",
      summary: "Switch to feature/login",
      time: this.#now,
      snapshot: this.#entries.find((e) => e.kind === "snapshot")?.reference,
      steps_done: 0,
      changed: true,
    };
  }

  async timeline(query: TimelineQuery): Promise<TimelinePage> {
    const all = this.#entries.filter((e) => query.before === undefined || e.time < query.before);
    const limit = Math.max(1, query.limit);
    return structuredClone({ entries: all.slice(0, limit), more: all.length > limit });
  }

  async snapshot(): Promise<Snapshot> {
    this.#tick(1);
    return structuredClone(this.#snap("manual", this.#latestPoint()));
  }

  async restorePlan(point: RestorePoint): Promise<DryRun> {
    const p = this.#point(point);
    const now = this.#latestPoint();
    const files = [...new Set([...p.files, ...now.files])].map((path) => ({
      path,
      change: "modified" as const,
      binary: false,
    }));
    const commit = (oid: string, subject: string, parents: string[], refs: string[]): GitGraphCommit => ({
      oid,
      summary: subject,
      author: "Ada Lovelace",
      time: this.#now,
      parents,
      email: "ada@example.org",
      refs,
      signed: false,
    });
    const graph: GitGraphPage = {
      commits: [commit(HEAD, "Initial commit", [], ["refs/heads/main"])],
      refs: [{ full: "refs/heads/main", name: "main", kind: "local", target: HEAD, current: true, ahead: 0, behind: 0 }],
      head: HEAD,
      detached: false,
      more: false,
    };
    const what = point.kind === "snapshot" ? "the snapshot" : point.before ? "the state before" : "the state after";
    return {
      id: "",
      summary: `Restore ${what}`,
      refs: [{ name: "refs/heads/main", before: NEXT, after: HEAD }],
      graph,
      files,
      warnings: [],
      exact: true,
    };
  }

  async restore(point: RestorePoint): Promise<OperationResult> {
    const p = this.#point(point);
    this.#tick(60);
    const what = point.kind === "snapshot" ? "the snapshot" : point.before ? "the state before" : "the state after";
    const operation = this.#op("restore", `Restore ${what}`, p);
    return structuredClone({ message: operation.summary, operation, reload: true });
  }

  async settings(): Promise<TimeMachineSettings> {
    return { ...this.#settings };
  }

  async setSettings(settings: TimeMachineSettings): Promise<TimeMachineSettings> {
    if (!Number.isInteger(settings.interval_minutes) || settings.interval_minutes < 1)
      throw new BackendError("invalid", "the interval is at least 1 minute");
    if (!Number.isInteger(settings.keep_days) || settings.keep_days < 1)
      throw new BackendError("invalid", "points are kept at least 1 day");
    if (!Number.isInteger(settings.max_file_bytes) || settings.max_file_bytes < 1)
      throw new BackendError("invalid", "the size limit is at least 1 byte");
    this.#settings = { ...settings };
    return { ...this.#settings };
  }

  async recovery(): Promise<Recovery | null> {
    return this.#recovery ? { ...this.#recovery } : null;
  }

  async resolveRecovery(choice: RecoveryChoice): Promise<OperationResult | null> {
    const rec = this.#recovery;
    if (!rec) return null;
    this.#recovery = null;
    this.#tick(60);
    const interrupted = this.#op(rec.action, `interrupted: ${rec.summary}`, this.#latestPoint(), { interrupted: true });
    if (choice === "keep") {
      return { message: `Kept the state after the interrupted operation: ${rec.summary}`, operation: interrupted, reload: true };
    }
    this.#tick(1);
    const back = this.#op("restore", `Back to the state before: ${rec.summary}`, this.#point({ kind: "operation", id: interrupted.id, before: true }));
    return structuredClone({ message: back.summary, operation: back, reload: true });
  }

  async fileDiff(point: RestorePoint, path: string): Promise<GitDiff> {
    const p = this.#point(point);
    const now = this.#latestPoint();
    const old = path === "/README.md" ? now.readme : `${path} now\n`;
    const next = path === "/README.md" ? p.readme : `${path} then\n`;
    if (old === next) return { path, binary: false, hunks: [] };
    const a = old.trimEnd().split("\n");
    const b = next.trimEnd().split("\n");
    return {
      path,
      binary: false,
      hunks: [
        {
          old_start: 1,
          old_lines: a.length,
          new_start: 1,
          new_lines: b.length,
          lines: [...a.map((text) => ({ kind: "removed" as const, text })), ...b.map((text) => ({ kind: "added" as const, text }))],
        },
      ],
    };
  }
}
