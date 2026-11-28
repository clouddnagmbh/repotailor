// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// V15: the summary sparkline of a tab (commits per day, last 4 weeks). It is asked lazily (the
// tooltip of a tab, the open quick switcher), at most once per tab until the app reloads, and
// shows raw numbers only (no ranking).

import type { Backend } from "../commands/backend";
import type { TabActivity } from "../commands/types";

/** "12 commits in the last 4 weeks", the text form of the sparkline. */
export function activitySentence(a: Pick<TabActivity, "total">): string {
  return `${a.total} ${a.total === 1 ? "commit" : "commits"} in the last 4 weeks`;
}

/** Remembers the answer per tab; `invalidate` (a reload) forgets them. */
export class TabActivityCache {
  #done = new Map<string, TabActivity | null>();
  #pending = new Map<string, Promise<unknown>>();

  constructor(
    private readonly stats: Backend["stats"],
    private readonly changed: () => void,
  ) {}

  get(tab: string): TabActivity | null | undefined {
    return this.#done.get(tab);
  }

  /** Asks for `tab` unless it is known or on its way. A failure is remembered as `null`. */
  ask(tab: string): void {
    if (this.#done.has(tab) || this.#pending.has(tab)) return;
    const p = this.stats
      .tabActivity(tab)
      .then((a) => this.#done.set(tab, a))
      .catch(() => this.#done.set(tab, null))
      .finally(() => {
        this.#pending.delete(tab);
        this.changed();
      });
    this.#pending.set(tab, p);
  }

  invalidate(): void {
    this.#done.clear();
  }
}
