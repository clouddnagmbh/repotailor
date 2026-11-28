// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `GroupsApi` (wave 7, strand B): the rules of `rpt_app::groups` (apps/ui/src/groups/rules.ts)
// on the set that `MockTabs` keeps beside the tabs. Opening a group opens its members with the tab
// operations (a member the mock does not know is skipped; if none opens, the first error is thrown).

import {
  assignRepo,
  collapseGroup,
  createGroup,
  members,
  removeGroup,
  renameGroup,
} from "../../groups/rules";
import type { GroupsApi } from "../backend";
import type { MockTabs } from "../mock";
import type { RepoSet } from "../types";

export class MockGroups implements GroupsApi {
  readonly #tabs: MockTabs;

  constructor(tabs: MockTabs) {
    this.#tabs = tabs;
  }

  list(): Promise<RepoSet> {
    return this.#tabs.list();
  }
  async create(name: string, repos: string[]): Promise<RepoSet> {
    return this.#tabs.change((set) => void createGroup(set, name, repos));
  }
  async rename(id: string, name: string): Promise<RepoSet> {
    return this.#tabs.change((set) => renameGroup(set, id, name));
  }
  async assign(repo: string, group?: string, to?: number): Promise<RepoSet> {
    return this.#tabs.change((set) => assignRepo(set, repo, group, to));
  }
  async collapse(id: string, collapsed: boolean): Promise<RepoSet> {
    return this.#tabs.change((set) => collapseGroup(set, id, collapsed));
  }
  async remove(id: string): Promise<RepoSet> {
    return this.#tabs.change((set) => removeGroup(set, id));
  }

  async open(id: string): Promise<RepoSet> {
    const ids = members(await this.#tabs.list(), id);
    let first: unknown;
    let opened = 0;
    for (const member of ids) {
      try {
        await this.#tabs.open(member);
        opened++;
      } catch (e) {
        first ??= e;
      }
    }
    if (first !== undefined && opened === 0) throw first;
    return this.#tabs.list();
  }

  async close(id: string): Promise<RepoSet> {
    const ids = members(await this.#tabs.list(), id);
    for (const member of ids) {
      if ((await this.#tabs.list()).tabs.some((t) => t.id === member)) await this.#tabs.close(member);
    }
    return this.#tabs.list();
  }
}
