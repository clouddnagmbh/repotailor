// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `TimeMachineApi` (wave 2, strand A; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type TimeMachineApi } from "../backend";
import type { DryRun, OperationResult, Recovery, Snapshot, TimeMachineSettings, TimelinePage } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "the time machine is not available yet (wave 2, strand A)"));

export class MockTimeMachine implements TimeMachineApi {
  async timeline(): Promise<TimelinePage> {
    return { entries: [], more: false };
  }
  snapshot(): Promise<Snapshot> {
    return notYet();
  }
  restorePlan(): Promise<DryRun> {
    return notYet();
  }
  restore(): Promise<OperationResult> {
    return notYet();
  }
  async settings(): Promise<TimeMachineSettings> {
    return { enabled: true, interval_minutes: 5, keep_days: 14, max_file_bytes: 10 * 1024 * 1024 };
  }
  setSettings(): Promise<TimeMachineSettings> {
    return notYet();
  }
  async recovery(): Promise<Recovery | null> {
    return null;
  }
  resolveRecovery(): Promise<OperationResult | null> {
    return notYet();
  }
}
