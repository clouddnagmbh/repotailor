// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `SubmodulesApi` (wave 3, strand D). Without `seed` every repository has no submodule.
// `seed()` (dev harness `?submodules=1`) gives the active repository the submodule `/kit` with
// new commits (checked out ahead of the pointer) and the nested, not yet initialized
// `/kit/vendor/deep`; `/kit` opens as a tab of its own. Writes answer like the core: one
// operation each.

import { BackendError, type SubmodulesApi } from "../backend";
import type {
  Operation,
  OperationResult,
  RepoTab,
  SparseCheckout,
  SubmoduleAdd,
  SubmoduleInfo,
  SubmoduleUpdate,
  WorktreeAdd,
  WorktreeInfo,
} from "../types";

/** What the mock needs of its tabs. */
export interface MockSubmoduleTabs {
  readonly activeId: string | null;
  addKnown(tab: RepoTab): void;
}

let seq = 0;

function result(action: string, message: string): OperationResult {
  const operation: Operation = {
    id: `mock-sub-${++seq}`,
    action,
    summary: message,
    time: Math.floor(Date.now() / 1000),
    source: "app",
    worktree: "main",
    refs: [],
    undoable: true,
    interrupted: false,
  };
  return { message, operation, reload: true };
}

const KIT_RECORDED = "1f0c3a9e2b7d4c5a6e8f9a0b1c2d3e4f5a6b7c8d";
const KIT_AHEAD = "7a1b2c3d4e5f60718293a4b5c6d7e8f9a0b1c2d3";

export class MockSubmodules implements SubmodulesApi {
  /** Submodules by repository (tab id). */
  #by = new Map<string, SubmoduleInfo[]>();
  #sparse = new Map<string, SparseCheckout>();

  constructor(readonly tabs?: MockSubmoduleTabs) {}

  /** The dev harness' demo: `/kit` with new commits in the repository at `id`. */
  seed(id: string, location: string): void {
    this.#by.set(id, [
      {
        name: "kit",
        path: "/kit",
        url: "https://example.org/tailor-kit.git",
        recorded: KIT_RECORDED,
        checked_out: KIT_AHEAD,
        state: "other-commit",
        nested: [{ name: "vendor/deep", path: "/kit/vendor/deep", url: "../deep.git", recorded: KIT_RECORDED, state: "uninitialized" }],
      },
    ]);
    this.tabs?.addKnown({ id: `${id}/kit`, name: "kit", location: `${location}/kit`, linked: false });
  }

  #active(): string {
    const id = this.tabs?.activeId;
    if (!id) throw new BackendError("not-found", "no repository is open");
    return id;
  }

  #list(): SubmoduleInfo[] {
    return this.#by.get(this.#active()) ?? [];
  }

  #find(path: string): SubmoduleInfo {
    const walk = (l: SubmoduleInfo[]): SubmoduleInfo | undefined =>
      l.map((s) => (s.path === path ? s : walk(s.nested ?? []))).find(Boolean);
    const found = walk(this.#list());
    if (!found) throw new BackendError("not-found", `${path} is no submodule`);
    return found;
  }

  async list(): Promise<SubmoduleInfo[]> {
    return structuredClone(this.#list());
  }

  async update(update: SubmoduleUpdate): Promise<OperationResult> {
    let n = 0;
    const walk = (l: SubmoduleInfo[], all: boolean) => {
      for (const s of l) {
        const wanted = all || (update.paths ?? []).includes(s.path);
        if (wanted && (s.state !== "uninitialized" || update.init)) {
          if (s.state === "uninitialized" || s.checked_out !== s.recorded) n++;
          s.state = "current";
          s.checked_out = s.recorded ?? "";
        }
        if (update.recursive) walk(s.nested ?? [], wanted);
      }
    };
    walk(this.#list(), !(update.paths?.length ?? 0));
    return result("submodule-update", n === 0 ? "The submodules were already up to date" : `Checked out ${n} submodule${n === 1 ? "" : "s"}`);
  }

  async add(add: SubmoduleAdd): Promise<OperationResult> {
    const path = `/${add.path.replace(/^\/+|\/+$/g, "")}`;
    const list = this.#list();
    if (list.some((s) => s.path === path)) throw new BackendError("invalid", `${path} is already in the repository`);
    list.push({ name: path.slice(1), path, url: add.url, recorded: KIT_AHEAD, checked_out: KIT_AHEAD, state: "current", ...(add.branch ? { branch: add.branch } : {}) });
    this.#by.set(this.#active(), list);
    return result("submodule-add", `Added the submodule ${path}`);
  }

  async remove(path: string): Promise<OperationResult> {
    this.#find(path);
    this.#by.set(
      this.#active(),
      this.#list().filter((s) => s.path !== path),
    );
    return result("submodule-remove", `Removed the submodule ${path}`);
  }

  async commitPointer(paths: string[], message: string): Promise<OperationResult> {
    if (paths.length === 0) throw new BackendError("invalid", "Choose the submodules whose new commits to record.");
    for (const p of paths) {
      const s = this.#find(p);
      if (s.state !== "other-commit") throw new BackendError("invalid", `${p} has no new commits to record`);
    }
    for (const p of paths) {
      const s = this.#find(p);
      s.recorded = s.checked_out ?? s.recorded;
      s.state = "current";
    }
    return result("submodule-commit", `Committed “${message}”`);
  }

  async sparse(): Promise<SparseCheckout> {
    const s = this.tabs?.activeId ? this.#sparse.get(this.tabs.activeId) : undefined;
    return s ? structuredClone(s) : { enabled: false, cone: true, patterns: [] };
  }

  async setSparse(sparse: SparseCheckout): Promise<OperationResult> {
    if (sparse.enabled && !sparse.cone) throw new BackendError("unsupported", "RepoTailor sets sparse checkouts in cone mode (folders) only.");
    const patterns = [...new Set(sparse.patterns.map((p) => p.replace(/^\/+|\/+$/g, "")).filter(Boolean))].sort();
    this.#sparse.set(this.#active(), { enabled: sparse.enabled, cone: true, patterns: sparse.enabled ? patterns : [] });
    return result("sparse-set", sparse.enabled ? (patterns.length ? `Check out only ${patterns.join(", ")}` : "Check out only the files at the top") : "Check out all files");
  }

  addWorktree(_add: WorktreeAdd): Promise<WorktreeInfo> {
    return Promise.reject(new BackendError("unsupported", "The mock has no folders to add a worktree in."));
  }

  removeWorktree(name: string): Promise<WorktreeInfo[]> {
    return Promise.reject(new BackendError("not-found", `There is no worktree ${name}.`));
  }
}
