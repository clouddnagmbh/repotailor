// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// TypeScript side of the command layer (crates/gt-app). Every type here has a fixture in
// contract.generated.ts, written from the real Rust serde JSON by the contract test.

/** One open repository or worktree (`gt_app::RepoTab`). */
export interface RepoTab {
  /** Canonical path of the working tree; stable on this device. */
  id: string;
  /** Folder name, shown on the tab. */
  name: string;
  /** For display only. */
  location: string;
  /** Linked worktree or submodule checkout. */
  linked: boolean;
}

/** Open tabs in order and the active one (`gt_app::RepoSet`); `active` is null only when empty. */
export interface RepoSet {
  tabs: RepoTab[];
  active: string | null;
}

/** Error of the command layer (`gt_app::AppError`). */
export type AppError =
  | { kind: "not-found"; message: string }
  | { kind: "invalid"; message: string }
  | { kind: "io"; message: string }
  /** A Git operation failed or was refused (`GitError`, seam N7). */
  | { kind: "git"; message: string }
  /** A remote needs credentials; `message` is the host. */
  | { kind: "git-auth"; message: string }
  | { kind: "unsupported"; message: string };
