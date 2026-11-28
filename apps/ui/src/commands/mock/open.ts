// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `OpenApi` (wave 7, strand D): the same queue as the core's. A call that arrives before
// the window asked for the queue waits in it; after that it goes to the listeners. The harness
// gets `?link=<url>` and `window.rptOpenLink(<url>)` from `receive`.

import type { OpenApi } from "../backend";
import type { DeepLink } from "../types";
import { parseLink } from "../../open/parse";

export class MockOpen implements OpenApi {
  #queue: DeepLink[] = [];
  #listening = false;
  #handlers = new Set<(link: DeepLink) => void>();

  async parseLink(link: string): Promise<DeepLink> {
    return parseLink(link);
  }

  async takePending(): Promise<DeepLink[]> {
    this.#listening = true;
    return this.#queue.splice(0);
  }

  onLink(handler: (link: DeepLink) => void): () => void {
    this.#handlers.add(handler);
    return () => this.#handlers.delete(handler);
  }

  /** What the desktop does when the system hands over a link: queue it, or send it on. */
  receive(link: string): void {
    const parsed = parseLink(link);
    if (!this.#listening) this.#queue.push(parsed);
    else for (const h of this.#handlers) h(parsed);
  }
}
