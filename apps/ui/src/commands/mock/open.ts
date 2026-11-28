// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `OpenApi` (wave 7, strand D; interface stub): no pending calls, no events; parsing a link
// rejects with `unsupported` until the strand fills it in. The harness gets `?link=<url>` from it.

import { BackendError, type OpenApi } from "../backend";
import type { DeepLink } from "../types";

export class MockOpen implements OpenApi {
  parseLink(): Promise<DeepLink> {
    return Promise.reject(new BackendError("unsupported", "`gittailor://` links are not available yet (wave 7, strand D)"));
  }
  async takePending(): Promise<DeepLink[]> {
    return [];
  }
  onLink(_handler: (link: DeepLink) => void): () => void {
    return () => {};
  }
}
