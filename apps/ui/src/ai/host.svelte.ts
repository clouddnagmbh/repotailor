// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// What the kit's AI dialogs need from GitTailor (`AiHost`): the AI part of the backend, the product's
// wording and the settings as last read. Keys go through `backend.ai` straight into the keychain;
// the interface never stores one.

import type { AiBrand, AiHost } from "@tailor-kit/ai-ui";

import type { Backend } from "../commands/backend";
import type { AiSettings } from "../commands/types";

export const GT_AI_BRAND: AiBrand = {
  productName: "GitTailor",
  companionCommand: null,
  scopeNoun: "repository",
  fileOffNote: "The team turned AI off for this repository in .gittailor.yml. It cannot be turned on here.",
  sentText:
    "GitTailor sends only what the task needs: the changes you ask about (the lines of the diff, or the commit's message) and the subjects of the latest commits. Secrets are replaced by *** first. You see exactly what is sent before the first call of a provider, and nothing goes anywhere but to the provider you set up.",
};

export class AiHostState implements AiHost {
  settings = $state<AiSettings | null>(null);
  readonly brand = GT_AI_BRAND;
  readonly #close: () => void;

  constructor(
    readonly backend: Pick<Backend, "kind" | "ai">,
    close: () => void,
  ) {
    this.#close = close;
  }

  reload = async (): Promise<void> => {
    this.settings = await this.backend.ai.settings();
  };

  close = (): void => this.#close();
}
