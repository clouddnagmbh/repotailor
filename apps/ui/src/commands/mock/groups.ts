// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `GroupsApi` (wave 7, strand B; interface stub): the set the tabs show (no groups); every
// change rejects with `unsupported` until the strand fills it in (it uses `MockTabs`, which keeps
// the groups beside the tabs).

import { BackendError, type GroupsApi } from "../backend";
import type { MockTabs } from "../mock";
import type { RepoSet } from "../types";

const notYet = (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", "Repository groups are not available yet (wave 7, strand B)"));

export class MockGroups implements GroupsApi {
  readonly #tabs: MockTabs;

  constructor(tabs: MockTabs) {
    this.#tabs = tabs;
  }

  list(): Promise<RepoSet> {
    return this.#tabs.list();
  }
  create(): Promise<RepoSet> {
    return notYet();
  }
  rename(): Promise<RepoSet> {
    return notYet();
  }
  assign(): Promise<RepoSet> {
    return notYet();
  }
  collapse(): Promise<RepoSet> {
    return notYet();
  }
  remove(): Promise<RepoSet> {
    return notYet();
  }
  open(): Promise<RepoSet> {
    return notYet();
  }
  close(): Promise<RepoSet> {
    return notYet();
  }
}
