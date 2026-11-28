// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8 (interface): the in-memory `NavHistory`. Pure, so it is tested without a view.

import { NAV_MAX_ENTRIES, NAV_REPLACE_MS, type NavEntry, type NavHistory } from "./types";

const sameView = (a: NavEntry, b: NavEntry) => a.tab === b.tab && JSON.stringify(a.view) === JSON.stringify(b.view);
const same = (a: NavEntry, b: NavEntry) => sameView(a, b) && JSON.stringify(a.selection) === JSON.stringify(b.selection);

export class MemoryNavHistory implements NavHistory {
  #entries: NavEntry[] = [];
  #index = -1;
  #lastRecord = 0;
  #listeners = new Set<() => void>();

  /** `now` is the clock, replaceable in tests. */
  constructor(private readonly now: () => number = () => Date.now()) {}

  get current(): NavEntry | null {
    return this.#entries[this.#index] ?? null;
  }
  get canBack(): boolean {
    return this.#index > 0;
  }
  get canForward(): boolean {
    return this.#index >= 0 && this.#index < this.#entries.length - 1;
  }
  get size(): number {
    return this.#entries.length;
  }

  record(entry: NavEntry): void {
    const now = this.now();
    const current = this.current;
    if (current && same(current, entry)) return;
    if (current && sameView(current, entry) && now - this.#lastRecord < NAV_REPLACE_MS) {
      this.#entries[this.#index] = entry;
    } else {
      this.#entries.length = this.#index + 1;
      this.#entries.push(entry);
      if (this.#entries.length > NAV_MAX_ENTRIES) this.#entries.shift();
      this.#index = this.#entries.length - 1;
    }
    this.#lastRecord = now;
    this.#emit();
  }

  back(): NavEntry | undefined {
    if (!this.canBack) return undefined;
    this.#index--;
    this.#emit();
    return this.current ?? undefined;
  }

  forward(): NavEntry | undefined {
    if (!this.canForward) return undefined;
    this.#index++;
    this.#emit();
    return this.current ?? undefined;
  }

  forget(tab?: string): void {
    const current = this.current;
    const keep = this.#entries.filter((e) => tab !== undefined && e.tab !== tab);
    this.#entries = keep;
    this.#index = current && keep.includes(current) ? keep.indexOf(current) : keep.length - 1;
    this.#emit();
  }

  subscribe(listener: () => void): () => void {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  }

  #emit(): void {
    for (const l of this.#listeners) l();
  }
}
