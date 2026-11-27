// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `SubmodulesApi` (wave 3, strand D; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type SubmodulesApi } from "../backend";
import type { OperationResult, SparseCheckout, SubmoduleInfo, WorktreeInfo } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "submodules is not available yet (wave 3, strand D)"));

export class MockSubmodules implements SubmodulesApi {
  async list(): Promise<SubmoduleInfo[]> {
    return [];
  }
  update(): Promise<OperationResult> {
    return notYet();
  }
  add(): Promise<OperationResult> {
    return notYet();
  }
  remove(): Promise<OperationResult> {
    return notYet();
  }
  async sparse(): Promise<SparseCheckout> {
    return { enabled: false, cone: true, patterns: [] };
  }
  setSparse(): Promise<OperationResult> {
    return notYet();
  }
  addWorktree(): Promise<WorktreeInfo> {
    return notYet();
  }
  removeWorktree(): Promise<WorktreeInfo[]> {
    return notYet();
  }
}
