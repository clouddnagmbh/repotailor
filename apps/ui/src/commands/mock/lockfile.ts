// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `LockfileApi` (wave 7, strand E; interface stub): no conflicted lockfile; planning and
// regenerating reject with `unsupported` until the strand fills it in.

import { BackendError, type LockfileApi } from "../backend";
import type { OperationResult, RegeneratePlan } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "Regenerating a lockfile is not available yet (wave 7, strand E)"));

export class MockLockfile implements LockfileApi {
  async conflicted(): Promise<RegeneratePlan[]> {
    return [];
  }
  plan(): Promise<RegeneratePlan> {
    return notYet();
  }
  regenerate(): Promise<OperationResult> {
    return notYet();
  }
}
