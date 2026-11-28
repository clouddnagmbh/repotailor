// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Signature states for the badges (wave 1, strand D): asked from `GitApi.verify` in batches,
// cached per repository until the views reload (`AppState.reloadCount`). Reads are cheap and
// synchronous, so the kit's extension points (called inside `$derived`) can use them; the
// requests and the writes happen in a microtask afterwards, never inside a derivation.

import type { GitGraphCommit, GitSignatureCheck, GitSignatureState } from "@tailor-kit/git-ui/types";

import type { AppState } from "../state/app.svelte";

/** How a state reads on a badge, in plain words. */
export interface SignatureBadge {
  state: GitSignatureState | "checking";
  label: string;
  /** One sentence for the tooltip and the details. */
  explanation: string;
  tone: "ok" | "warn" | "danger" | "neutral";
  icon: string;
}

export function signatureBadge(check: GitSignatureCheck | undefined): SignatureBadge {
  switch (check?.state) {
    case undefined:
      return { state: "checking", label: "Checking signature…", explanation: "The signature is being checked.", tone: "neutral", icon: "lock" };
    case "good":
      return {
        state: "good",
        label: "Valid signature",
        explanation: `Signed by ${check.signer ?? "a trusted key"}; the signature matches the commit and the key is trusted.`,
        tone: "ok",
        icon: "success",
      };
    case "untrusted":
      return {
        state: "untrusted",
        label: "Signed, not trusted",
        explanation:
          check.kind === "ssh"
            ? "The signature matches the commit, but the key is not in your allowed signers. Add it in Settings › Signing if you trust it."
            : "The signature matches the commit, but you have not said that you trust the key (gpg's trust).",
        tone: "warn",
        icon: "warning",
      };
    case "bad":
      return {
        state: "bad",
        label: "Invalid signature",
        explanation: "The signature does not match this commit: it was changed after signing, or the signature is broken.",
        tone: "danger",
        icon: "error",
      };
    case "unknown-key":
      return {
        state: "unknown-key",
        label: "Unknown key",
        explanation: "The commit is signed with a key this computer does not know, so the signature cannot be checked.",
        tone: "warn",
        icon: "help",
      };
    case "expired":
      return {
        state: "expired",
        label: "Expired key",
        explanation: "The key or the signature has expired, or the key was revoked.",
        tone: "warn",
        icon: "warning",
      };
    case "unverified":
      return {
        state: "unverified",
        label: "Signed, not checked",
        explanation: "The commit is signed, but nothing on this computer can check this kind of signature (for GPG: install GnuPG).",
        tone: "neutral",
        icon: "lock",
      };
    case "unsigned":
      return { state: "unsigned", label: "Not signed", explanation: "This commit carries no signature.", tone: "neutral", icon: "minus" };
  }
}

/** How many of the newest commits the graph hint and the signatures view check. */
export const RECENT = 100;

export class SignatureStore {
  #checks = $state<Record<string, GitSignatureCheck>>({});
  #recent = $state<Record<string, GitGraphCommit[]>>({});
  /** Failures of the last request per repository, plain words. */
  errors = $state<Record<string, string>>({});
  #asked = new Set<string>();
  #queue = new Map<string, Set<string>>();
  #scheduled = false;

  constructor(readonly app: AppState) {}

  #key(repo: string, oid: string): string {
    return `${this.app.reloadCount}\n${repo}\n${oid}`;
  }

  /** The check of `oid` in `repo` (the active repository only), `undefined` while it is asked. */
  get(repo: string, oid: string): GitSignatureCheck | undefined {
    const key = this.#key(repo, oid);
    const known = this.#checks[key];
    if (known || repo !== this.app.activeTab?.id) return known;
    if (!this.#asked.has(key)) {
      this.#asked.add(key);
      const q = this.#queue.get(repo) ?? new Set<string>();
      q.add(oid);
      this.#queue.set(repo, q);
      this.#schedule();
    }
    return undefined;
  }

  /** The newest commits of `repo` with their checks once known; `null` while they are read. */
  recent(repo: string): GitGraphCommit[] | null {
    const key = `${this.app.reloadCount}\n${repo}`;
    const page = this.#recent[key];
    if (page || repo !== this.app.activeTab?.id) return page ?? null;
    if (!this.#asked.has(key)) {
      this.#asked.add(key);
      queueMicrotask(() => void this.#loadRecent(repo, key));
    }
    return null;
  }

  async #loadRecent(repo: string, key: string): Promise<void> {
    try {
      const page = await this.app.backend.git.graph({ skip: 0, limit: RECENT });
      this.#recent = { ...this.#recent, [key]: page.commits };
    } catch (e) {
      this.errors = { ...this.errors, [repo]: e instanceof Error ? e.message : String(e) };
      this.#recent = { ...this.#recent, [key]: [] };
    }
  }

  #schedule(): void {
    if (this.#scheduled) return;
    this.#scheduled = true;
    queueMicrotask(() => {
      this.#scheduled = false;
      const batches = [...this.#queue.entries()];
      this.#queue.clear();
      for (const [repo, oids] of batches) void this.#verify(repo, [...oids]);
    });
  }

  async #verify(repo: string, oids: string[]): Promise<void> {
    const epoch = this.app.reloadCount;
    const key = (oid: string) => `${epoch}\n${repo}\n${oid}`;
    let checks: GitSignatureCheck[];
    try {
      checks = await this.app.backend.git.verify(oids);
    } catch (e) {
      // Shown as "not checked", with the reason in the details; nothing is guessed.
      this.errors = { ...this.errors, [repo]: e instanceof Error ? e.message : String(e) };
      checks = oids.map((oid) => ({ oid, state: "unverified" }));
    }
    const next = { ...this.#checks };
    // Older epochs are of no use any more.
    for (const k of Object.keys(next)) if (!k.startsWith(`${this.app.reloadCount}\n`)) delete next[k];
    checks.forEach((c, i) => {
      next[key(oids[i] ?? c.oid)] = c;
      if (c.oid !== oids[i]) next[key(c.oid)] = c;
    });
    this.#checks = next;
  }
}
