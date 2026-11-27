// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `GitCommandApi` (wave 4, strand A; interface stub): everything rejects with
// `unsupported` until the strand fills it in (parsing needs the strand's table).

import { BackendError, type GitCommandApi } from "../backend";
import type { CommandParse, CommandPlan, OperationResult } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "Pasting a Git command is not available yet (wave 4, strand A)"));

export class MockGitCommand implements GitCommandApi {
  parse(): Promise<CommandParse> {
    return notYet();
  }
  plan(): Promise<CommandPlan> {
    return notYet();
  }
  run(): Promise<OperationResult> {
    return notYet();
  }
  async commandFor(): Promise<string[]> {
    return [];
  }
}
