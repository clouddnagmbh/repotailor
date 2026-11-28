// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The rules of repository groups, the same as crates/rpt-app/src/groups.rs (the mock uses them;
// `groups/rules.test.ts` repeats the Rust cases). Each function changes the set it is given and
// throws a `BackendError` with the kind of the Rust `AppError` when the change is refused (the
// caller works on a copy, so a refusal changes nothing).

import { BackendError } from "../commands/backend";
import type { RepoGroup, RepoSet } from "../commands/types";

/** The longest group name, in characters (`rpt_app::groups::MAX_NAME`). */
export const MAX_NAME = 80;

function groupsOf(set: RepoSet): RepoGroup[] {
  return (set.groups ??= []);
}

function position(set: RepoSet, id: string): number {
  const i = groupsOf(set).findIndex((g) => g.id === id);
  if (i < 0) throw new BackendError("not-found", `repository group ${id}`);
  return i;
}

function checkedName(set: RepoSet, name: string, except?: string): string {
  const trimmed = name.trim();
  if (trimmed === "") throw new BackendError("invalid", "a group needs a name");
  if ([...trimmed].length > MAX_NAME) {
    throw new BackendError("invalid", `a group name is at most ${MAX_NAME} characters`);
  }
  const lower = trimmed.toLowerCase();
  if (groupsOf(set).some((g) => g.id !== except && g.name.toLowerCase() === lower)) {
    throw new BackendError("invalid", `a group named ${trimmed} exists`);
  }
  return trimmed;
}

function takeOut(set: RepoSet, repo: string): void {
  for (const g of groupsOf(set)) g.repos = g.repos.filter((r) => r !== repo);
}

/** Drops the `groups` key again when there are none (the JSON leaves it out). */
function tidy(set: RepoSet): void {
  if (set.groups && set.groups.length === 0) delete set.groups;
}

export function createGroup(set: RepoSet, name: string, repos: string[]): string {
  const checked = checkedName(set, name);
  let ms = Date.now();
  while (groupsOf(set).some((g) => g.id === `g-${ms}`)) ms++;
  const members = [...new Set(repos)];
  for (const r of members) takeOut(set, r);
  groupsOf(set).push({ id: `g-${ms}`, name: checked, repos: members, collapsed: false });
  return `g-${ms}`;
}

export function renameGroup(set: RepoSet, id: string, name: string): void {
  const i = position(set, id);
  groupsOf(set)[i]!.name = checkedName(set, name, id);
}

/** Moves `repo` into group `group` (at `to`, default the end), or out of every group. */
export function assignRepo(set: RepoSet, repo: string, group?: string | null, to?: number | null): void {
  const target = group == null ? null : position(set, group);
  takeOut(set, repo);
  if (target !== null) {
    const repos = groupsOf(set)[target]!.repos;
    repos.splice(to == null ? repos.length : Math.min(Math.max(to, 0), repos.length), 0, repo);
  }
}

export function collapseGroup(set: RepoSet, id: string, collapsed: boolean): void {
  groupsOf(set)[position(set, id)]!.collapsed = collapsed;
}

export function removeGroup(set: RepoSet, id: string): void {
  groupsOf(set).splice(position(set, id), 1);
  tidy(set);
}

export function members(set: RepoSet, id: string): string[] {
  return [...groupsOf(set)[position(set, id)]!.repos];
}
