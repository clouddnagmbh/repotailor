// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `PluginsApi` (wave 3, strand G; interface stub): reads answer empty, everything that
// computes or writes rejects with `unsupported` until the strand fills it in.

import { BackendError, type PluginsApi } from "../backend";
import type { DifferChoice, PluginInfo, StructureDiff } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "the structure diff is not available yet (wave 3, strand G)"));

export class MockPlugins implements PluginsApi {
  async list(): Promise<PluginInfo[]> {
    return [];
  }
  setEnabled(): Promise<PluginInfo[]> {
    return notYet();
  }
  install(): Promise<PluginInfo[]> {
    return notYet();
  }
  remove(): Promise<PluginInfo[]> {
    return notYet();
  }
  async differs(): Promise<DifferChoice[]> {
    return [];
  }
  diff(): Promise<StructureDiff> {
    return notYet();
  }
}
