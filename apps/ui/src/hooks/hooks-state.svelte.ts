// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What the views know about hooks (wave 3, strand F): the last runs of the active repository, the
// live output of the one that is running, "skip hooks once", and the hint about a missing shell.
// The core sends every output line as an event; this store listens once, keeps the lines of runs
// that are still going and asks `runs()` again when something changed. Reads are cheap and
// synchronous so the kit's extension points can use them; requests happen in a microtask.

import type { HookEnvironment, HookRun } from "../commands/types";
import type { AppState } from "../state/app.svelte";

/** A run that has not ended (no exit code and not cancelled). */
export function isRunning(r: HookRun): boolean {
  return r.exit_code === undefined && !r.cancelled;
}

/** "pre-commit" → "the pre-commit hook". */
export function hookWords(r: HookRun): string {
  return `the ${r.name} hook`;
}

export function outcome(r: HookRun): string {
  if (isRunning(r)) return "running";
  if (r.cancelled) return "cancelled";
  return r.exit_code === 0 ? "passed" : `failed (exit code ${r.exit_code ?? "?"})`;
}

export class HooksStore {
  #runs = $state<HookRun[]>([]);
  /** Output lines by run id, for runs that are going. */
  #live = $state<Record<string, string[]>>({});
  #skip = $state(false);
  #environment = $state<HookEnvironment | null>(null);
  error = $state<string | undefined>();
  #asked = new Set<string>();
  #off: (() => void) | null = null;
  #refreshing = false;
  #again = false;

  constructor(readonly app: AppState) {}

  /** Starts listening (once) and loads for the active repository after every reload. */
  #ensure(repo: string): void {
    if (!this.#off) {
      this.#off = this.app.backend.hooks.onOutput((line) => {
        this.#live = { ...this.#live, [line.run]: [...(this.#live[line.run] ?? []), line.line] };
        void this.refresh();
      });
    }
    const key = `${this.app.reloadCount}\n${repo}`;
    if (!this.#asked.has(key)) {
      this.#asked.add(key);
      queueMicrotask(() => void this.refresh());
      queueMicrotask(() => void this.#loadEnvironment());
    }
  }

  get(repo: string): HookRun[] {
    if (repo !== this.app.activeTab?.id) return [];
    this.#ensure(repo);
    return this.#runs;
  }

  running(repo: string): HookRun | null {
    return this.get(repo).find(isRunning) ?? null;
  }

  /** The lines a running hook printed so far (what the events brought, else what `runs()` has). */
  lines(run: HookRun): string[] {
    const live = this.#live[run.id];
    if (live && isRunning(run)) return live;
    return run.output === "" ? [] : run.output.replace(/\n$/, "").split("\n");
  }

  environment(repo: string): HookEnvironment | null {
    if (repo !== this.app.activeTab?.id) return null;
    this.#ensure(repo);
    return this.#environment;
  }

  get skipping(): boolean {
    return this.#skip;
  }

  async refresh(): Promise<void> {
    if (this.#refreshing) {
      this.#again = true;
      return;
    }
    this.#refreshing = true;
    try {
      do {
        this.#again = false;
        if (!this.app.activeTab) {
          this.#runs = [];
          break;
        }
        this.#runs = await this.app.backend.hooks.runs();
        this.error = undefined;
      } while (this.#again);
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      this.#refreshing = false;
    }
  }

  async #loadEnvironment(): Promise<void> {
    try {
      this.#environment = this.app.activeTab ? await this.app.backend.hooks.environment() : null;
    } catch {
      this.#environment = null;
    }
  }

  async cancel(run: HookRun): Promise<void> {
    try {
      await this.app.backend.hooks.cancel(run.id);
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    }
    await this.refresh();
  }

  async toggleSkip(): Promise<void> {
    this.#skip = await this.app.backend.hooks.skipNext(!this.#skip);
  }

  dispose(): void {
    this.#off?.();
    this.#off = null;
  }
}
