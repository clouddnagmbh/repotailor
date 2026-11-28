// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `DryRunApi` (wave 2, strand C) on the kit's in-memory Git: a dry run applies the action,
// reads the result (graph, ref moves, files and their diffs) and takes it back with the mock's
// own undo, so the repository is as before. Accepting applies the action for real; it is refused
// when the branches or the working copy changed since. The real dry run (Rust, `rpt_app::dryrun`)
// computes everything in memory and accepts exactly the previewed ids; the mock's ids differ.

import type { GitApi } from "@tailor-kit/git-ui/api";
import type { GitAction, GitChangedFile, GitDiff } from "@tailor-kit/git-ui/types";

import { BackendError, type DryRunApi } from "../backend";
import type { DryRun, OperationResult } from "../types";

/** As `rpt_app::dryrun::MAX_DRY_RUNS`. */
export const MAX_DRY_RUNS = 8;

/** The actions with a dry run (`tk_git::dry_run_supported`). */
export const DRY_RUN_ACTIONS: readonly GitAction["action"][] = [
  "merge",
  "pull",
  "cherry-pick",
  "revert",
  "reset",
  "amend",
  "rewrite",
  "delete-branch",
  "commit",
];

interface Kept {
  dry: DryRun;
  action: GitAction;
  seen: string;
  diffs: Map<string, GitDiff>;
}

export class MockDryRun implements DryRunApi {
  readonly #kept: Kept[] = [];
  #seq = 0;

  constructor(private readonly git: () => GitApi) {}

  /** Ids kept, oldest first (tests). */
  get ids(): string[] {
    return this.#kept.map((k) => k.dry.id);
  }

  async #seen(): Promise<string> {
    const git = this.git();
    const [refs, copy] = await Promise.all([git.refs(), git.workingCopy()]);
    return JSON.stringify([refs.map((r) => [r.full, r.target]), copy.files]);
  }

  async run(action: GitAction): Promise<DryRun> {
    if (!DRY_RUN_ACTIONS.includes(action.action)) {
      throw new BackendError("unsupported", `There is no dry run for ${action.action}: its plan says what it does.`);
    }
    const git = this.git();
    const plan = await git.plan(action);
    const base = { summary: plan.steps[0] ?? action.action, plan, files: [] as GitChangedFile[] };
    if (plan.blocked) {
      const graph = await git.graph({ skip: 0, limit: 50 });
      return { id: "", ...base, refs: [], graph, blocked: plan.blocked, exact: false };
    }
    const seen = await this.#seen();
    const before = new Map((await git.refs()).map((r) => [r.full, r.target]));
    const head = (await git.graph({ skip: 0, limit: 1 })).head ?? null;
    const done = await git.apply(action);
    const diffs = new Map<string, GitDiff>();
    let dry: DryRun;
    try {
      const graph = await git.graph({ skip: 0, limit: 50 });
      const after = new Map((await git.refs()).map((r) => [r.full, r.target]));
      const refs = [...new Set([...before.keys(), ...after.keys()])]
        .map((name) => ({ name, before: before.get(name) ?? null, after: after.get(name) ?? null }))
        .filter((m) => m.before !== m.after);
      const now = graph.head ?? null;
      const files = now && now !== head ? await git.changes(head, now) : [];
      for (const f of files) diffs.set(f.path, await git.fileDiff(head, now, f.path));
      const conflicts = done.outcome?.outcome === "conflicts" ? done.outcome.paths : [];
      // What no ref shows afterwards (the graph holds every tip's newest commits).
      const shown = new Set(graph.commits.map((c) => c.oid));
      const left_behind = [...new Set(refs.flatMap((m) => (m.before && m.name !== "HEAD" && !shown.has(m.before) ? [m.before] : [])))];
      dry = {
        id: `dry-${++this.#seq}`,
        ...base,
        summary: done.message,
        refs,
        graph,
        files,
        ...(conflicts.length ? { conflicts } : {}),
        ...(plan.warnings?.length ? { warnings: plan.warnings } : {}),
        ...(left_behind.length ? { left_behind } : {}),
        exact: conflicts.length === 0,
      };
    } finally {
      if (done.undo) await git.undo(done.undo.id);
    }
    this.#kept.push({ dry, action, seen, diffs });
    while (this.#kept.length > MAX_DRY_RUNS) this.#kept.shift();
    return dry;
  }

  #get(id: string): Kept {
    const k = this.#kept.find((x) => x.dry.id === id);
    if (!k) throw new BackendError("not-found", `The dry run ${id} is no longer there (dry runs are kept for 10 minutes). Try it again.`);
    return k;
  }

  async fileDiff(id: string, path: string): Promise<GitDiff> {
    const d = this.#get(id).diffs.get(path);
    if (!d) throw new BackendError("not-found", `${path} is not part of this dry run.`);
    return d;
  }

  async accept(id: string): Promise<OperationResult> {
    const k = this.#get(id);
    this.#kept.splice(this.#kept.indexOf(k), 1);
    if ((await this.#seen()) !== k.seen) {
      throw new BackendError("git", "The repository changed since the dry run, so it no longer shows what would happen. Try it again.");
    }
    const done = await this.git().apply(k.action);
    return {
      message: done.message,
      reload: done.reload,
      ...(done.outcome ? { outcome: done.outcome } : {}),
      operation: {
        id: done.undo?.id ?? id,
        action: "accept-dry-run",
        summary: `Dry run accepted: ${done.message}`,
        time: Math.floor(Date.now() / 1000),
        source: "app",
        worktree: "main",
        refs: done.undo?.refs ?? k.dry.refs,
        kit_undo: done.undo ? [done.undo.id] : [],
        undoable: done.undo !== undefined,
        interrupted: false,
      },
    };
  }

  async discard(id: string): Promise<void> {
    const at = this.#kept.findIndex((x) => x.dry.id === id);
    if (at >= 0) this.#kept.splice(at, 1);
  }
}
