// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `PracticeApi` (wave 4, strand C; interface stub): no lessons, no session; starting,
// resetting and removing reject with `unsupported` until the strand fills it in.

import { BackendError, type PracticeApi } from "../backend";
import type { LessonInfo, OperationResult, PracticeSession, PracticeStarted, RepoSet } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "The practice ground is not available yet (wave 4, strand C)"));

export class MockPractice implements PracticeApi {
  async lessons(): Promise<LessonInfo[]> {
    return [];
  }
  start(): Promise<PracticeStarted> {
    return notYet();
  }
  async progress(): Promise<PracticeSession | null> {
    return null;
  }
  reset(): Promise<OperationResult> {
    return notYet();
  }
  remove(): Promise<RepoSet> {
    return notYet();
  }
}
