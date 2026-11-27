// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `UndoApi` (wave 2, strand B; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type UndoApi } from "../backend";
import type { OperationResult, UndoState } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "undo for every operation is not available yet (wave 2, strand B)"));

export class MockUndo implements UndoApi {
  async state(): Promise<UndoState> {
    return {};
  }
  undo(): Promise<OperationResult> {
    return notYet();
  }
  redo(): Promise<OperationResult> {
    return notYet();
  }
}
