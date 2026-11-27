// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `ForcePushApi` (wave 3, strand B; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type ForcePushApi } from "../backend";
import type { ForcePushPlan, OperationResult, ProtectedBranches } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "force push with lease is not available yet (wave 3, strand B)"));

export class MockForcePush implements ForcePushApi {
  async protected(): Promise<ProtectedBranches> {
    return { patterns: ["main", "master", "release/*"], source: "default" };
  }
  setProtected(): Promise<ProtectedBranches> {
    return notYet();
  }
  plan(): Promise<ForcePushPlan> {
    return notYet();
  }
  push(): Promise<OperationResult> {
    return notYet();
  }
}
