// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `SecretProtectionApi` (wave 2, strand F; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type SecretProtectionApi } from "../backend";
import type { CommitFinding, DryRun, OperationResult, OutgoingScan } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "secret protection is not available yet (wave 2, strand F)"));

export class MockSecrets implements SecretProtectionApi {
  async scanOutgoing(): Promise<OutgoingScan> {
    return { commits: [], findings: [] };
  }
  async scanHistory(): Promise<CommitFinding[]> {
    return [];
  }
  rescuePlan(): Promise<DryRun> {
    return notYet();
  }
  rescue(): Promise<OperationResult> {
    return notYet();
  }
}
