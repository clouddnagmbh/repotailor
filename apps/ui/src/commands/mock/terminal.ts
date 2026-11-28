// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `TerminalApi` (wave 7, strand A; interface stub): no sessions; starting one rejects with
// `unsupported` until the strand fills it in. The mock has no shell; the strand gives it a scripted
// one so the interface can be shown and tested in the browser harness.

import { BackendError, type TerminalApi } from "../backend";
import type { TerminalEvent, TerminalSession } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "The terminal is not available yet (wave 7, strand A)"));

export class MockTerminal implements TerminalApi {
  spawn(): Promise<TerminalSession> {
    return notYet();
  }
  async list(): Promise<TerminalSession[]> {
    return [];
  }
  write(): Promise<void> {
    return notYet();
  }
  resize(): Promise<void> {
    return notYet();
  }
  close(): Promise<void> {
    return notYet();
  }
  onEvent(_handler: (event: TerminalEvent) => void): () => void {
    return () => {};
  }
}
