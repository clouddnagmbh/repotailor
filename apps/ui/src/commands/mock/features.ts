// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of the feature switch: `MockOptions.features` (harness `?features=a,b`) lists the ids that are on.

import type { FeaturesApi } from "../backend";

export class MockFeatures implements FeaturesApi {
  readonly #on: Set<string>;

  constructor(on: readonly string[] = []) {
    this.#on = new Set(on);
  }

  async enabled(feature: string): Promise<boolean> {
    return /^[a-z0-9-]{1,64}$/.test(feature) && this.#on.has(feature);
  }
}
