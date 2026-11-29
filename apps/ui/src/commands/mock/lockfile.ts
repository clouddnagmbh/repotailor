// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `LockfileApi` (wave 7, strand E): the conflicted lockfiles are the conflicted files of
// the mock Git that are lockfiles; regenerating takes our side as the "regenerated" file (the
// mock has no package manager), marks it resolved and answers like the desktop app. `fail`
// makes the command fail (nothing changes), as the harness' `?lockfile=fail` does.

import type { GitApi } from "@tailor-kit/git-ui/api";

import { BackendError, type LockfileApi } from "../backend";
import type { LockfileKind, LockfileOutput, Operation, OperationResult, RegeneratePlan } from "../types";

const FILES: Record<string, LockfileKind> = {
  "package-lock.json": "npm",
  "Cargo.lock": "cargo",
  "yarn.lock": "yarn",
  "pnpm-lock.yaml": "pnpm",
  "poetry.lock": "poetry",
  "composer.lock": "composer",
  "Gemfile.lock": "bundler",
};

const COMMANDS: Record<LockfileKind, string[]> = {
  npm: ["npm", "install", "--package-lock-only", "--ignore-scripts"],
  cargo: ["cargo", "update", "--workspace"],
  yarn: ["yarn", "install", "--mode", "update-lockfile"],
  pnpm: ["pnpm", "install", "--lockfile-only", "--ignore-scripts"],
  poetry: ["poetry", "lock"],
  composer: ["composer", "update", "--minimal-changes", "--no-install", "--no-scripts", "--no-plugins"],
  bundler: ["bundle", "lock"],
};

let seq = 0;

export class MockLockfile implements LockfileApi {
  /** Set to make the next regeneration fail with this output (the file stays conflicted). */
  fail: string | null = null;
  /** The commands that ran, for the tests. */
  readonly ran: string[][] = [];

  /** Pause between the output chunks of a regeneration, in ms (the tests set it to 0). */
  chunkDelay = 150;
  readonly #handlers = new Set<(output: LockfileOutput) => void>();

  constructor(private readonly git: () => GitApi) {}

  async conflicted(): Promise<RegeneratePlan[]> {
    const status = await this.git().status();
    return status.files
      .filter((f) => f.state === "conflicted")
      .map((f) => this.#plan(`/${f.path.replace(/^\//, "")}`))
      .filter((p): p is RegeneratePlan => p !== null);
  }

  async plan(path: string): Promise<RegeneratePlan> {
    const plan = (await this.conflicted()).find((p) => p.path === `/${path.replace(/^\//, "")}`);
    if (!plan) throw new BackendError("invalid", `${path} is not a lockfile with a conflict, so there is nothing to regenerate`);
    return plan;
  }

  onOutput(handler: (output: LockfileOutput) => void): () => void {
    this.#handlers.add(handler);
    return () => this.#handlers.delete(handler);
  }

  async #print(path: string, lines: string[]): Promise<void> {
    for (const line of lines) {
      if (this.chunkDelay > 0) await new Promise((r) => setTimeout(r, this.chunkDelay));
      for (const h of this.#handlers) h({ path, data: `${line}\n` });
    }
  }

  async regenerate(plan: RegeneratePlan): Promise<OperationResult> {
    const fresh = await this.plan(plan.path);
    if (fresh.command.join(" ") !== plan.command.join(" ")) {
      throw new BackendError("invalid", "The command is not the one that was planned any more. Plan it again and confirm it.");
    }
    const rel = plan.path.slice(1);
    const command = plan.command.join(" ");
    await this.#print(plan.path, this.fail !== null ? this.fail.split("\n") : ["npm info using npm", "npm info resolving dependencies", "added 2 packages in 1s"]);
    if (this.fail !== null) {
      throw new BackendError("git", `\`${command}\` did not regenerate ${rel}: it ended with exit code 1. The file is as it was.\n\n${this.fail}`);
    }
    this.ran.push(plan.command);
    await this.git().resolve(rel, "ours");
    const summary = `Regenerated ${rel} with \`${command}\``;
    const operation: Operation = {
      id: `mock-lockfile-${++seq}`,
      action: "lockfile-regenerate",
      summary,
      time: Math.floor(Date.now() / 1000),
      source: "app",
      worktree: "main",
      refs: [],
      undoable: true,
      interrupted: false,
    };
    return { message: `${summary}. It is staged as the resolution.\n\nadded 2 packages in 1s`, operation, reload: true };
  }

  #plan(path: string): RegeneratePlan | null {
    const name = path.slice(path.lastIndexOf("/") + 1);
    const kind = FILES[name];
    if (!kind) return null;
    const dir = path.slice(0, path.lastIndexOf("/"));
    return { path, kind, command: [...COMMANDS[kind]], cwd: dir === "" ? "/" : dir };
  }
}
