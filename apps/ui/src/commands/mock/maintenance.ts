// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `MaintenanceApi` (wave 4, strand B; interface stub): reads answer empty, the dry run
// and the cleanup reject with `unsupported` until the strand fills it in.

import { BackendError, type MaintenanceApi } from "../backend";
import type { BranchReport, DryRun, HealthReport, LargeFiles, OperationResult } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "Repository maintenance is not available yet (wave 4, strand B)"));

export class MockMaintenance implements MaintenanceApi {
  async branches(): Promise<BranchReport> {
    return { candidates: [] };
  }
  async largeFiles(): Promise<LargeFiles> {
    return { blobs: [], scanned_commits: 0, truncated: false };
  }
  async health(): Promise<HealthReport> {
    return { findings: [], objects: { loose: 0, packs: 0, bytes: 0 }, own: { snapshots: 0, operations: 0, bytes: 0 } };
  }
  cleanupPlan(): Promise<DryRun> {
    return notYet();
  }
  cleanup(): Promise<OperationResult> {
    return notYet();
  }
}
