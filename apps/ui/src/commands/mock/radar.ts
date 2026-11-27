// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `ConflictRadarApi` (wave 2, strand D; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type ConflictRadarApi } from "../backend";
import type { ConflictRadar } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "the conflict radar is not available yet (wave 2, strand D)"));

export class MockRadar implements ConflictRadarApi {
  async get(): Promise<ConflictRadar> {
    return { forecasts: [], computed: 0, pending: false };
  }
  async refresh(): Promise<ConflictRadar> {
    return this.get();
  }
}
