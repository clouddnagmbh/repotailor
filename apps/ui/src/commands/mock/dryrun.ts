// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `DryRunApi` (wave 2, strand C; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type DryRunApi } from "../backend";
import type { GitDiff } from "@tailor-kit/git-ui/types";

import type { DryRun, OperationResult } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "dry runs is not available yet (wave 2, strand C)"));

export class MockDryRun implements DryRunApi {
  run(): Promise<DryRun> {
    return notYet();
  }
  fileDiff(): Promise<GitDiff> {
    return notYet();
  }
  accept(): Promise<OperationResult> {
    return notYet();
  }
  discard(): Promise<void> {
    return notYet();
  }
}
