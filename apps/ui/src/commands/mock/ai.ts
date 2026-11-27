// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `AiApi` (wave 4, strand E; interface stub): not set up, no keys, allowed; everything
// that writes settings, previews or runs rejects with `unsupported` until the strand fills it in
// (then with recorded answers, never a real provider).

import { BackendError, type AiApi } from "../backend";
import type { AiPolicy, AiPreview, AiSettings, AiTaskResult } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "AI is not available yet (wave 4, strand E)"));

export class MockAi implements AiApi {
  async settings(): Promise<AiSettings | null> {
    return null;
  }
  setSettings(): Promise<void> {
    return notYet();
  }
  async hasKey(): Promise<boolean> {
    return false;
  }
  deleteKey(): Promise<void> {
    return notYet();
  }
  async hasProfileKey(): Promise<boolean> {
    return false;
  }
  setProfileKey(): Promise<void> {
    return notYet();
  }
  deleteProfileKey(): Promise<void> {
    return notYet();
  }
  async policy(): Promise<AiPolicy> {
    return { file_off: false, device_off: false };
  }
  setDeviceOptOut(): Promise<void> {
    return notYet();
  }
  preview(): Promise<AiPreview> {
    return notYet();
  }
  confirmPreview(): Promise<void> {
    return notYet();
  }
  run(): Promise<AiTaskResult> {
    return notYet();
  }
  async cancel(): Promise<void> {}
}
