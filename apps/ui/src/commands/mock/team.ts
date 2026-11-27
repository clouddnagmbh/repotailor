// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `TeamRulesApi` (wave 4, strand D; interface stub): no `.gittailor.yml`, no violations;
// trusting hooks and creating the file reject with `unsupported` until the strand fills it in.

import { BackendError, type TeamRulesApi } from "../backend";
import type { OperationResult, RuleViolation, TeamRulesState } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "Team rules are not available yet (wave 4, strand D)"));

export class MockTeam implements TeamRulesApi {
  async rules(): Promise<TeamRulesState> {
    return { found: false, hooks_trusted: false };
  }
  async checkCommit(): Promise<RuleViolation[]> {
    return [];
  }
  trustHooks(): Promise<TeamRulesState> {
    return notYet();
  }
  init(): Promise<OperationResult> {
    return notYet();
  }
}
