// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `HooksApi` (wave 3, strand F): three hooks in `.git/hooks`, the tools the Git
// configuration of the demo names, runs that can be seeded (`seed("demo")`: two finished runs,
// `seed("hang")`: a `pre-commit` that prints a line every 200 ms until it is cancelled), the
// live output as the desktop app's event. Merging with a tool is not part of the mock.

import { BackendError, type HooksApi } from "../backend";
import type { ExternalTool, HookEnvironment, HookInfo, HookName, HookOutput, HookRun, OperationResult } from "../types";

const HOOKS: HookName[] = ["pre-commit", "commit-msg", "pre-push"];

const TOOLS: ExternalTool[] = [
  { kind: "diff", name: "opendiff", command: 'opendiff "$LOCAL" "$REMOTE" | cat', configured: true },
  { kind: "diff", name: "vscode", command: 'code --wait --diff "$LOCAL" "$REMOTE"', configured: false },
  { kind: "merge", name: "opendiff", command: 'opendiff "$LOCAL" "$REMOTE" -ancestor "$BASE" -merge "$MERGED" | cat', configured: true },
];

export class MockHooks implements HooksApi {
  #runs: HookRun[] = [];
  #handlers = new Set<(line: HookOutput) => void>();
  #timers = new Map<string, ReturnType<typeof setInterval>>();
  #skip = false;
  #counter = 0;
  /** What `diff` and `open` were last asked (for the tests). */
  readonly calls: { diff: unknown[][]; open: unknown[][] } = { diff: [], open: [] };
  /** The Windows hint: set to see how the app words it. */
  problem: string | undefined;

  async environment(): Promise<HookEnvironment> {
    return { hooks_path: "/demo/.git/hooks", ...(this.problem ? { problem: this.problem } : {}) };
  }
  async list(): Promise<HookInfo[]> {
    return HOOKS.map((name) => ({ name, path: `/demo/.git/hooks/${name}`, runnable: !this.problem }));
  }
  async runs(): Promise<HookRun[]> {
    return this.#runs.map((r) => ({ ...r }));
  }
  async cancel(run: string): Promise<void> {
    const r = this.#runs.find((x) => x.id === run);
    const timer = this.#timers.get(run);
    if (!r || !timer) throw new BackendError("not-found", `no hook is running as ${run}`);
    clearInterval(timer);
    this.#timers.delete(run);
    r.cancelled = true;
    r.duration_ms = Date.now() - r.started;
  }
  async skipNext(skip: boolean): Promise<boolean> {
    this.#skip = skip;
    return this.#skip;
  }
  async tools(): Promise<ExternalTool[]> {
    return TOOLS.map((t) => ({ ...t }));
  }
  async diff(...args: unknown[]): Promise<void> {
    this.calls.diff.push(args);
  }
  merge(): Promise<OperationResult> {
    return Promise.reject(new BackendError("unsupported", "merge tools run in the desktop app, not in the browser demo"));
  }
  async open(...args: unknown[]): Promise<void> {
    this.calls.open.push(args);
  }
  onOutput(handler: (line: HookOutput) => void): () => void {
    this.#handlers.add(handler);
    return () => this.#handlers.delete(handler);
  }

  /** Whether the next write skips the hooks (for the tests). */
  get skipping(): boolean {
    return this.#skip;
  }

  #emit(line: HookOutput): void {
    for (const h of this.#handlers) h(line);
  }

  #start(name: HookName, action: string): HookRun {
    const run: HookRun = {
      id: `mock-${++this.#counter}`,
      name,
      started: Date.now(),
      duration_ms: 0,
      output: "",
      action,
      cancelled: false,
    };
    this.#runs.unshift(run);
    return run;
  }

  /** Puts runs in the list: finished ones (`demo`) or one that never ends (`hang`). */
  seed(what: "demo" | "hang"): void {
    if (what === "demo") {
      const ok = this.#start("pre-commit", "commit");
      ok.exit_code = 0;
      ok.duration_ms = 420;
      ok.output = "lint: 12 files checked\nlint: ok\n";
      const bad = this.#start("pre-push", "push");
      bad.exit_code = 1;
      bad.duration_ms = 1310;
      bad.output = "tests: 3 failed\n  login.spec: timeout\n";
      return;
    }
    const run = this.#start("pre-commit", "commit");
    let n = 0;
    this.#timers.set(
      run.id,
      setInterval(() => {
        n += 1;
        const line = `checking file ${n}`;
        run.output += `${line}\n`;
        this.#emit({ run: run.id, line, stderr: false });
      }, 200),
    );
  }
}
