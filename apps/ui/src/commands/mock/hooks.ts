// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `HooksApi` (wave 3, strand F; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type HooksApi } from "../backend";
import type { ExternalTool, HookEnvironment, HookInfo, HookRun, OperationResult } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "running hooks and external tools is not available yet (wave 3, strand F)"));

export class MockHooks implements HooksApi {
  async environment(): Promise<HookEnvironment> {
    return { hooks_path: ".git/hooks" };
  }
  async list(): Promise<HookInfo[]> {
    return [];
  }
  async runs(): Promise<HookRun[]> {
    return [];
  }
  cancel(): Promise<void> {
    return notYet();
  }
  skipNext(): Promise<boolean> {
    return notYet();
  }
  async tools(): Promise<ExternalTool[]> {
    return [];
  }
  diff(): Promise<void> {
    return notYet();
  }
  merge(): Promise<OperationResult> {
    return notYet();
  }
  open(): Promise<void> {
    return notYet();
  }
}
