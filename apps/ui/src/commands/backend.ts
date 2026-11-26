// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The one boundary between the UI and the core. Two implementations: Tauri (apps/desktop) and
// the mock (./mock.ts, used by apps/dev and the unit tests). There is no web
// backend (decided 2026-11-25). The Git part is the `GitHostBackend` of `@tailor-kit/git-ui`
// (seam N6): `git`, `repositories` and `review`. The AI part joins later.

import type { GitHostBackend } from "@tailor-kit/git-ui/api";

import type { AppError, RepoSet } from "./types";

/** The repository tabs (wave 0, strand G2). Every call returns the whole set afterwards. */
export interface RepositoryTabsApi {
  list(): Promise<RepoSet>;
  /** Asks for a folder with the shell's own picker (it runs outside the webview) and opens the
   *  working tree that contains it. Cancelling returns the set unchanged. */
  pick(): Promise<RepoSet>;
  /** Opens the working tree that contains `path` and activates it. */
  open(path: string): Promise<RepoSet>;
  activate(id: string): Promise<RepoSet>;
  close(id: string): Promise<RepoSet>;
  reorder(id: string, to: number): Promise<RepoSet>;
}

/** The repository tabs plus what the Git views call (`git`, `repositories`, `review`, `kind`).
 *  The real Git core arrives with the gate point G-11; until then the Tauri backend rejects
 *  every Git call and only the mock answers. */
export interface Backend extends GitHostBackend {
  /** "tauri" or "mock", for diagnostics only. */
  readonly kind: "tauri" | "mock";
  readonly tabs: RepositoryTabsApi;
}

const APP_ERROR_KINDS: readonly AppError["kind"][] = ["not-found", "invalid", "io", "git", "git-auth", "unsupported"];

/** A rejected backend call: the command layer's error, or `shell` for anything else (a Tauri
 *  error string, a broken invocation). */
export class BackendError extends Error {
  constructor(
    readonly kind: AppError["kind"] | "shell",
    message: string,
  ) {
    super(message);
    this.name = "BackendError";
  }

  /** Turns whatever a call rejected with into a `BackendError`. */
  static from(e: unknown): BackendError {
    if (e instanceof BackendError) return e;
    if (typeof e === "object" && e !== null && "kind" in e && "message" in e) {
      const { kind, message } = e as { kind: unknown; message: unknown };
      if (typeof message === "string" && typeof kind === "string" && APP_ERROR_KINDS.includes(kind as AppError["kind"])) {
        return new BackendError(kind as AppError["kind"], message);
      }
    }
    return new BackendError("shell", e instanceof Error ? e.message : String(e));
  }
}
