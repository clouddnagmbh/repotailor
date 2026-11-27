// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `ParkingApi` (wave 2, strand E; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type ParkingApi } from "../backend";
import type { OperationResult, ParkedChanges, ParkingSettings, SwitchOutcome } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "switching without a stash is not available yet (wave 2, strand E)"));

export class MockParking implements ParkingApi {
  async list(): Promise<ParkedChanges[]> {
    return [];
  }
  switch(): Promise<SwitchOutcome> {
    return notYet();
  }
  unpark(): Promise<OperationResult> {
    return notYet();
  }
  drop(): Promise<ParkedChanges[]> {
    return notYet();
  }
  async settings(): Promise<ParkingSettings> {
    return { enabled: true };
  }
  setSettings(): Promise<ParkingSettings> {
    return notYet();
  }
}
