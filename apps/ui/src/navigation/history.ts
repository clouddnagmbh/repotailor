// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 8: the history of one repository tab, as a browser keeps it: entries oldest first, one
// of them is where you are; opening something new drops what was "forward"; going back or forward
// only moves the position. Pure, so it is tested without a view.

/** How many entries a tab keeps. */
export const MAX_ENTRIES = 50;

export class NavHistory<T> {
  #entries: T[] = [];
  #index = -1;

  constructor(private readonly same: (a: T, b: T) => boolean) {}

  get size(): number {
    return this.#entries.length;
  }
  get current(): T | undefined {
    return this.#entries[this.#index];
  }
  get canBack(): boolean {
    return this.#index > 0;
  }
  get canForward(): boolean {
    return this.#index >= 0 && this.#index < this.#entries.length - 1;
  }

  /** Something new was opened: it becomes the current entry and the forward entries go. The
   *  same thing again changes nothing. */
  record(entry: T): void {
    const now = this.current;
    if (now !== undefined && this.same(now, entry)) return;
    this.#entries.length = this.#index + 1;
    this.#entries.push(entry);
    if (this.#entries.length > MAX_ENTRIES) this.#entries.shift();
    this.#index = this.#entries.length - 1;
  }

  /** The entry one step back, now current; `undefined` at the start. */
  back(): T | undefined {
    if (!this.canBack) return undefined;
    return this.#entries[--this.#index];
  }

  forward(): T | undefined {
    if (!this.canForward) return undefined;
    return this.#entries[++this.#index];
  }
}
