// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Git LFS for the views (wave 3, strand E): the status of the active repository (tracked
// patterns, LFS files, which objects are missing), "Download", track and untrack, and the
// progress of a running transfer for the status bar. One store per app, shared by the LFS view
// and the status bar. Reads in the kit's extension points are synchronous (`get`), requests run
// in a microtask, never inside a derivation.

import { BackendError } from "../commands/backend";
import type { LfsProgress, LfsStatus, OperationResult } from "../commands/types";
import type { AppState } from "../state/app.svelte";

/** How often the progress is asked for while a transfer may run (one of ours, or a checkout). */
export const PROGRESS_MS = 250;
/** How often it is asked for otherwise, while the active repository uses LFS. */
export const IDLE_MS = 2000;

export function size(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let v = bytes / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

/** "Downloading 2 of 5 LFS files (3.1 MB of 12 MB)". */
export function progressText(p: LfsProgress): string {
  const verb = p.direction === "download" ? "Downloading" : "Uploading";
  const files = p.files === 1 ? "1 LFS file" : `${p.files_done} of ${p.files} LFS files`;
  return `${verb} ${files} (${size(p.bytes_done)} of ${size(p.bytes)})`;
}

export function missing(s: LfsStatus | null): number {
  return s ? s.files.filter((f) => !f.checked_out).length : 0;
}

export class LfsStore {
  #status = $state<Record<string, LfsStatus>>({});
  error = $state<string | null>(null);
  /** The transfer running in the active repository, if any. */
  progress = $state<LfsProgress | null>(null);
  /** What runs from here (`download`, `track`, `untrack`). */
  busy = $state<string | null>(null);
  #asked = new Set<string>();
  #timer: ReturnType<typeof setTimeout> | null = null;
  /** The running progress loop (0: none) and the last number given out. */
  #loop = 0;
  #loops = 0;

  constructor(readonly app: AppState) {}

  /** The status of `repo` (the active repository only); `null` until it is known. */
  get(repo: string): LfsStatus | null {
    if (repo !== this.app.activeTab?.id) return null;
    const key = `${this.app.reloadCount}\n${repo}`;
    if (!this.#asked.has(key)) {
      this.#asked.add(key);
      queueMicrotask(() => void this.load(repo));
    }
    return this.#status[repo] ?? null;
  }

  async load(repo: string): Promise<void> {
    try {
      const s = await this.app.backend.lfs.status();
      if (repo !== this.app.activeTab?.id) return;
      this.#status = { ...this.#status, [repo]: s };
      this.error = null;
      if (s.enabled) this.watch();
    } catch (e) {
      this.error = BackendError.from(e).message;
    }
  }

  /** Asks for the progress until no transfer runs and the repository has no LFS; `now` asks at
   *  once (a transfer starts) instead of after the idle pause. */
  watch(now = false): void {
    if (this.#loop !== 0 && !now) return;
    if (this.#timer !== null) clearTimeout(this.#timer);
    // One loop at a time: a loop whose number is no longer current stops.
    const loop = ++this.#loops;
    this.#loop = loop;
    const tick = async () => {
      this.#timer = null;
      const repo = this.app.activeTab?.id;
      if (repo) {
        try {
          const before = this.progress;
          const progress = await this.app.backend.lfs.progress();
          if (loop !== this.#loop) return;
          this.progress = progress;
          // A transfer ended (here or in a checkout): the files changed.
          if (before && !progress && !this.busy) void this.load(repo);
        } catch {
          if (loop !== this.#loop) return;
          this.progress = null;
        }
        const using = this.#status[repo]?.enabled || this.busy !== null || this.progress !== null;
        if (using) {
          this.#timer = setTimeout(tick, this.progress || this.busy ? PROGRESS_MS : IDLE_MS);
          return;
        }
      }
      if (loop === this.#loop) this.#loop = 0;
    };
    this.#timer = setTimeout(tick, 0);
  }

  async #run(what: string, repo: string, call: () => Promise<OperationResult>): Promise<OperationResult | null> {
    this.busy = what;
    this.error = null;
    this.watch(true);
    try {
      const r = await call();
      await this.load(repo);
      // The views read again; the undo hint offers the operation.
      if (r.reload) await this.app.reload();
      return r;
    } catch (e) {
      this.error = BackendError.from(e).message;
      return null;
    } finally {
      this.busy = null;
    }
  }

  /** Downloads `paths` (empty: every missing one). */
  download(repo: string, paths: string[]): Promise<OperationResult | null> {
    return this.#run("download", repo, () => this.app.backend.lfs.pull(paths));
  }

  track(repo: string, pattern: string): Promise<OperationResult | null> {
    return this.#run("track", repo, () => this.app.backend.lfs.track(pattern));
  }

  untrack(repo: string, pattern: string): Promise<OperationResult | null> {
    return this.#run("untrack", repo, () => this.app.backend.lfs.untrack(pattern));
  }
}

const stores = new WeakMap<AppState, LfsStore>();

/** The one store of `app`. */
export function lfsStore(app: AppState): LfsStore {
  let s = stores.get(app);
  if (!s) {
    s = new LfsStore(app);
    stores.set(app, s);
  }
  return s;
}
