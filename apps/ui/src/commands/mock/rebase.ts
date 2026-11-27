// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `RebaseApi` (wave 3, strand A; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type RebaseApi } from "../backend";
import type { DryRun, OperationResult, RebaseOutcome, RebaseProgress, RebaseTodo } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "rebasing is not available yet (wave 3, strand A)"));

export class MockRebase implements RebaseApi {
  todo(): Promise<RebaseTodo> {
    return notYet();
  }
  preview(): Promise<DryRun> {
    return notYet();
  }
  async progress(): Promise<RebaseProgress | null> {
    return null;
  }
  start(): Promise<RebaseOutcome> {
    return notYet();
  }
  continue(): Promise<RebaseOutcome> {
    return notYet();
  }
  skip(): Promise<RebaseOutcome> {
    return notYet();
  }
  abort(): Promise<OperationResult> {
    return notYet();
  }
  pull(): Promise<RebaseOutcome> {
    return notYet();
  }
}
