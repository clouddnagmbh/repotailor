// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `LfsApi` (wave 3, strand E; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type LfsApi } from "../backend";
import type { LfsProgress, LfsStatus, OperationResult } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "Git LFS is not available yet (wave 3, strand E)"));

export class MockLfs implements LfsApi {
  async status(): Promise<LfsStatus> {
    return { enabled: false, patterns: [], files: [] };
  }
  pull(): Promise<OperationResult> {
    return notYet();
  }
  track(): Promise<OperationResult> {
    return notYet();
  }
  untrack(): Promise<OperationResult> {
    return notYet();
  }
  async progress(): Promise<LfsProgress | null> {
    return null;
  }
}
