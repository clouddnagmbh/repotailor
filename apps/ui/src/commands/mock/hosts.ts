// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `HostsApi` (wave 3, strand H; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type HostsApi } from "../backend";
import type { DetectedHost, HostConfig } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "more Git hosts is not available yet (wave 3, strand H)"));

export class MockHosts implements HostsApi {
  async list(): Promise<HostConfig[]> {
    return [];
  }
  save(): Promise<HostConfig[]> {
    return notYet();
  }
  remove(): Promise<HostConfig[]> {
    return notYet();
  }
  async detect(): Promise<DetectedHost | null> {
    return null;
  }
}
