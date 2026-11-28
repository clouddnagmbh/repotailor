// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `LfsApi` (wave 3, strand E), with the rules of `rpt_app::lfs`: the patterns are the LFS
// lines of the mock's `.gitattributes` (track appends `<pattern> filter=lfs diff=lfs merge=lfs
// -text` with spaces as `[[:space:]]`, untrack removes them; tracking twice or untracking an
// unknown pattern is refused), each change is an operation; "Download" takes a moment and shows
// its progress, then the files are here. The demo repository has every LFS file downloaded;
// `?lfs=missing` in the dev harness (or `MockLfs({ missing: true })`) leaves two as pointers.

import { BackendError, type LfsApi } from "../backend";
import type { LfsFile, LfsProgress, LfsStatus, Operation, OperationResult } from "../types";

export const MOCK_LFS_ENDPOINT = "https://git.example.com/team/demo.git/info/lfs";
/** How long the mock's download of one file takes. */
export const MOCK_LFS_FILE_MS = 600;

const escape = (p: string) => {
  const s = p.trim().replaceAll(" ", "[[:space:]]");
  return s.startsWith("#") ? `\\${s}` : s;
};

function fromHarness(): boolean {
  const search = (globalThis as { location?: { search?: string } }).location?.search ?? "";
  return new URLSearchParams(search).get("lfs") === "missing";
}

const pointer = (n: number, size: number) => ({ oid: n.toString(16).padStart(64, "0"), size });

export interface MockLfsOptions {
  /** Two LFS files are only pointers (default: what `?lfs=missing` says). */
  missing?: boolean;
  /** Milliseconds per downloaded file. */
  fileMs?: number;
}

export class MockLfs implements LfsApi {
  patterns = ["*.psd", "*.mov"];
  readonly files: LfsFile[];
  #progress: LfsProgress | null = null;
  #seq = 0;
  readonly #fileMs: number;

  constructor(options: MockLfsOptions = {}) {
    const absent = options.missing ?? fromHarness();
    this.#fileMs = options.fileMs ?? MOCK_LFS_FILE_MS;
    this.files = [
      { path: "/design/logo.psd", pointer: pointer(1, 2_480_311), downloaded: true, checked_out: true },
      { path: "/media/intro.mov", pointer: pointer(2, 48_201_733), downloaded: !absent, checked_out: !absent },
      { path: "/media/demo.mov", pointer: pointer(3, 12_904_112), downloaded: !absent, checked_out: !absent },
    ];
  }

  async status(): Promise<LfsStatus> {
    return {
      enabled: true,
      patterns: [...this.patterns],
      files: this.files.map((f) => ({ ...f, pointer: { ...f.pointer } })),
      endpoint: MOCK_LFS_ENDPOINT,
    };
  }

  #result(action: string, summary: string, message: string, files: string[]): OperationResult {
    const n = ++this.#seq;
    const time = Math.floor(Date.now() / 1000);
    const operation: Operation = {
      id: `${time}-lfs-${n}`,
      action,
      summary,
      time,
      source: "app",
      worktree: "main",
      refs: [],
      files,
      snapshot: `refs/repotailor/snapshots/main/${time}-${n}`,
      undoable: true,
      interrupted: false,
    };
    return { message, operation, reload: true };
  }

  async pull(paths: string[]): Promise<OperationResult> {
    if (this.#progress) throw new BackendError("git", "An LFS transfer is already running.");
    const wanted = this.files.filter((f) => !f.checked_out && (paths.length === 0 || paths.includes(f.path)));
    if (wanted.length === 0) throw new BackendError("invalid", "Every LFS file asked for is already in the working tree.");
    const bytes = wanted.reduce((n, f) => n + f.pointer.size, 0);
    const p: LfsProgress = { direction: "download", files_done: 0, files: wanted.length, bytes_done: 0, bytes };
    this.#progress = p;
    try {
      for (const f of wanted) {
        p.current = f.path;
        for (let step = 1; step <= 4; step++) {
          await new Promise((r) => setTimeout(r, this.#fileMs / 4));
          p.bytes_done += step < 4 ? Math.floor(f.pointer.size / 4) : f.pointer.size - 3 * Math.floor(f.pointer.size / 4);
        }
        p.files_done++;
        f.downloaded = true;
        f.checked_out = true;
      }
    } finally {
      this.#progress = null;
    }
    const what = wanted.length === 1 ? "1 LFS file" : `${wanted.length} LFS files`;
    return this.#result("lfs-pull", `Download ${what}`, `Downloaded ${what}.`, wanted.map((f) => f.path));
  }

  async track(pattern: string): Promise<OperationResult> {
    const p = escape(pattern);
    if (!p) throw new BackendError("invalid", "Name a pattern, such as *.psd.");
    if (this.patterns.includes(p)) throw new BackendError("invalid", `${pattern.trim()} is already tracked by LFS.`);
    this.patterns = [...this.patterns, p];
    return this.#result("lfs-track", `Track ${pattern.trim()} with LFS`, `${pattern.trim()} is stored with LFS from the next commit on.`, ["/.gitattributes"]);
  }

  async untrack(pattern: string): Promise<OperationResult> {
    const p = escape(pattern);
    if (!this.patterns.includes(p)) throw new BackendError("invalid", `${pattern.trim()} is not tracked by LFS.`);
    this.patterns = this.patterns.filter((x) => x !== p);
    return this.#result("lfs-untrack", `Stop tracking ${pattern.trim()} with LFS`, `${pattern.trim()} is no longer stored with LFS.`, ["/.gitattributes"]);
  }

  async progress(): Promise<LfsProgress | null> {
    return this.#progress ? { ...this.#progress } : null;
  }
}
