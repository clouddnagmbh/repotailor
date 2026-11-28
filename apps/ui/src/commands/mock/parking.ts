// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `ParkingApi` (wave 2, strand E): the parked changes live in memory, with the same rules
// as `rpt_app::parking`: one parked state per branch, bringing back removes it, dropping keeps
// nothing in the list. The mock Git of the kit does the switching itself and knows nothing of
// parking, so `switch` only answers what a switch with nothing to park and nothing to bring back
// answers; the browser harness seeds parked changes with `seed` (`?parked=1`).

import { BackendError, type ParkingApi } from "../backend";
import type { Operation, OperationResult, ParkedChanges, ParkingSettings, SwitchOutcome } from "../types";

let seq = 0;

function operation(action: string, summary: string): Operation {
  return {
    id: `mock-${++seq}`,
    action,
    summary,
    time: Math.floor(Date.now() / 1000),
    source: "app",
    worktree: "main",
    refs: [],
    undoable: true,
    interrupted: false,
  };
}

function result(action: string, message: string): OperationResult {
  return { message, operation: operation(action, message), reload: true };
}

export class MockParking implements ParkingApi {
  #parked: ParkedChanges[] = [];
  #settings: ParkingSettings = { enabled: true };
  /** Branches that still exist, for `orphaned`; `null`: every branch does. */
  #branches: Set<string> | null = null;

  /** The browser harness' parked changes. */
  seed(parked: ParkedChanges[]): void {
    this.#parked = parked.map((p) => ({ ...p, files: [...p.files] }));
  }

  /** Marks the parked changes of branches not in `names` as orphaned. */
  branchesExist(names: string[] | null): void {
    this.#branches = names ? new Set(names) : null;
  }

  async list(): Promise<ParkedChanges[]> {
    return this.#parked.map((p) => ({
      ...p,
      files: [...p.files],
      orphaned: p.orphaned || (this.#branches !== null && !this.#branches.has(p.branch)),
    }));
  }

  async switch(target: string): Promise<SwitchOutcome> {
    const restored = this.#parked.find((p) => p.branch === target);
    if (restored) this.#parked = this.#parked.filter((p) => p !== restored);
    return {
      result: result("switch-parked", restored ? `Switched to ${target}, brought back ${restored.files.length} changes` : `Switched to ${target}`),
      ...(restored ? { restored } : {}),
    };
  }

  async unpark(branch: string): Promise<OperationResult> {
    const parked = this.#parked.find((p) => p.branch === branch);
    if (!parked) throw new BackendError("not-found", `nothing is parked for ${branch}`);
    this.#parked = this.#parked.filter((p) => p !== parked);
    return result("unpark", `Brought back ${parked.files.length} changes parked on ${branch}`);
  }

  async drop(branch: string): Promise<ParkedChanges[]> {
    if (!this.#parked.some((p) => p.branch === branch)) throw new BackendError("not-found", `nothing is parked for ${branch}`);
    this.#parked = this.#parked.filter((p) => p.branch !== branch);
    return this.list();
  }

  async settings(): Promise<ParkingSettings> {
    return { ...this.#settings };
  }

  async setSettings(settings: ParkingSettings): Promise<ParkingSettings> {
    this.#settings = { ...settings };
    return this.settings();
  }
}
