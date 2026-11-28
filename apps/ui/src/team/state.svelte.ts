// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The violations of the commit message in the form, for the extension's action and hint: asked
// once per message and per `AppState.reloadCount`, cached, never inside a derivation (reads are
// synchronous, the request happens in a microtask).

import type { RuleViolation, TeamRulesState } from "../commands/types";
import type { AppState } from "../state/app.svelte";

export class TeamStore {
  #known = $state<Record<string, RuleViolation[]>>({});
  #asked = new Set<string>();

  /** The message the commit form showed last, for hints that sit outside the form. */
  #message = $state("");

  constructor(readonly app: AppState) {}

  /** The form shows `message` (called while it renders: the write waits a microtask). */
  note(message: string): void {
    if (message !== this.#message) queueMicrotask(() => (this.#message = message));
  }

  /** The violations of the message the form shows now. */
  current(): RuleViolation[] | null {
    return this.violations(this.#message);
  }

  #key(message: string): string {
    return `${this.app.reloadCount}\n${this.app.activeTab?.id ?? ""}\n${message}`;
  }

  /** The violations of `message`; `null` while they are asked (or for an empty message). */
  violations(message: string): RuleViolation[] | null {
    if (message.trim() === "") return null;
    const key = this.#key(message);
    const known = this.#known[key];
    if (known) return known;
    if (!this.#asked.has(key)) {
      this.#asked.add(key);
      queueMicrotask(() => void this.#load(key, message));
    }
    return null;
  }

  #rules = $state<Record<string, TeamRulesState>>({});

  /** The state of the file for the active repository; `null` while it is read. */
  rules(): TeamRulesState | null {
    const key = `rules\n${this.app.reloadCount}\n${this.app.activeTab?.id ?? ""}`;
    const known = this.#rules[key];
    if (known) return known;
    if (!this.#asked.has(key)) {
      this.#asked.add(key);
      queueMicrotask(() => {
        void this.app.backend.team.rules().then(
          (r) => (this.#rules = { ...this.#rules, [key]: r }),
          () => (this.#rules = { ...this.#rules, [key]: { found: false, hooks_trusted: false } }),
        );
      });
    }
    return null;
  }

  async #load(key: string, message: string): Promise<void> {
    try {
      this.#known = { ...this.#known, [key]: await this.app.backend.team.checkCommit(message) };
    } catch {
      this.#known = { ...this.#known, [key]: [] };
    }
  }
}
