// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `SecretProtectionApi` (wave 2, strand F). Empty until `seed` puts one secret into the
// unpublished history (`?secrets=1` in the dev harness) or into a commit the server has already
// (`?secrets=published`). It follows the Rust rules: the rescue replaces the value in the local
// history, refuses what is published with the advice to revoke, and never says the value (the
// mock has none: findings only carry the masked snippet).

import { BackendError, type SecretProtectionApi } from "../backend";
import type { CommitFinding, DryRun, Operation, OperationResult, OutgoingScan, RescueRequest } from "../types";

// Plain repeated digits: made-up ids that no secret scanner mistakes for a key.
const OLD_TIP = "a".repeat(40);
const SECRET_COMMIT = "b".repeat(40);
const REMOVED_TIP = "c".repeat(40);

const FINDING: CommitFinding = {
  commit: SECRET_COMMIT,
  path: "config/app.yml",
  line: 2,
  kind: "password",
  snippet: "password: ***",
  hint: "Keep it in the environment or the keychain, not in the file.",
};

const COMMITS = [
  { oid: OLD_TIP, summary: "Docs", author: "Ada Lovelace", time: 1_790_000_300 },
  { oid: SECRET_COMMIT, summary: "Add the config", author: "Ada Lovelace", time: 1_790_000_100 },
];

export class MockSecrets implements SecretProtectionApi {
  #mode: "none" | "outgoing" | "published" = "none";
  #rescued = false;

  /** Puts a secret into the repository: in unpublished commits (`outgoing`) or in published
   *  ones (`published`: the rescue is refused). */
  seed(mode: "outgoing" | "published" = "outgoing"): void {
    this.#mode = mode;
    this.#rescued = false;
  }

  #live(): boolean {
    return this.#mode !== "none" && !this.#rescued;
  }

  async scanOutgoing(): Promise<OutgoingScan> {
    const live = this.#mode === "outgoing" && !this.#rescued;
    return {
      branch: "main",
      upstream: "refs/remotes/origin/main",
      commits: live ? COMMITS.map((c) => ({ ...c })) : [],
      findings: live ? [{ ...FINDING }] : [],
    };
  }

  async scanHistory(): Promise<CommitFinding[]> {
    return this.#live() ? [{ ...FINDING }] : [];
  }

  async rescuePlan(request: RescueRequest): Promise<DryRun> {
    this.#check(request);
    const published = this.#mode === "published";
    return {
      id: "",
      summary: published
        ? "The secret is in 1 commit(s) that are already on origin/main."
        : "Replace the secret in 2 commit(s) on main. Commits before the first one that holds it keep their ids.",
      refs: [{ name: "refs/heads/main", before: OLD_TIP, after: "" }],
      graph: { commits: [], refs: [], detached: false, more: false },
      left_behind: [OLD_TIP, SECRET_COMMIT],
      files: [{ path: `/${FINDING.path}`, change: "modified", binary: false }],
      warnings: [
        "The old commits are kept under refs/repotailor/backup/… so you can undo this; they still hold the secret until that backup is removed.",
      ],
      ...(published
        ? {
            blocked: {
              reason: "published" as const,
              message:
                "The secret is in 1 commit(s) that are already on origin/main. Rewriting them would change history other people may have. Revoke the secret where it was issued (a new password, key or token) instead. Pushing rewritten history with force-with-lease comes in a later version of RepoTailor.",
            },
          }
        : {}),
      exact: false,
    };
  }

  async rescue(request: RescueRequest): Promise<OperationResult> {
    const plan = await this.rescuePlan(request);
    if (plan.blocked) throw new BackendError("git", plan.blocked.message);
    this.#rescued = true;
    const operation: Operation = {
      id: "1790000400-1",
      action: "rescue-secret",
      summary: "Removed a secret from 2 commit(s) on main",
      time: 1_790_000_400,
      source: "app",
      worktree: "main",
      refs: [{ name: "refs/heads/main", before: OLD_TIP, after: REMOVED_TIP }],
      undoable: true,
      interrupted: false,
    };
    return {
      message: `${operation.summary}\nThe old commits are kept under refs/repotailor/backup/1790000400/… so you can undo this; they still hold the secret until that backup is removed.`,
      operation,
      reload: true,
    };
  }

  #check(request: RescueRequest): void {
    if (request.findings.length === 0) throw new BackendError("invalid", "Choose at least one finding to remove.");
    if (!request.replacement.trim() || /[\r\n]/.test(request.replacement)) {
      throw new BackendError("invalid", "The replacement must be one line of text, for example {{removed}}.");
    }
  }
}
