// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `StacksApi` (wave 3, strand C; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type StacksApi } from "../backend";
import type { DryRun, FlowConfig, OperationResult, StackList, StackPullRequest } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "stacked branches is not available yet (wave 3, strand C)"));

export class MockStacks implements StacksApi {
  async list(): Promise<StackList> {
    return { stacks: [] };
  }
  track(): Promise<StackList> {
    return notYet();
  }
  untrack(): Promise<StackList> {
    return notYet();
  }
  create(): Promise<OperationResult> {
    return notYet();
  }
  restackPlan(): Promise<DryRun> {
    return notYet();
  }
  restack(): Promise<OperationResult> {
    return notYet();
  }
  push(): Promise<OperationResult> {
    return notYet();
  }
  pullRequests(): Promise<StackPullRequest[]> {
    return notYet();
  }
  async flowConfig(): Promise<FlowConfig> {
    return {
      initialized: false,
      master: "main",
      develop: "develop",
      feature: "feature/",
      release: "release/",
      hotfix: "hotfix/",
      version_tag: "",
    };
  }
  flowInit(): Promise<OperationResult> {
    return notYet();
  }
  flowStart(): Promise<OperationResult> {
    return notYet();
  }
  flowFinish(): Promise<OperationResult> {
    return notYet();
  }
}
