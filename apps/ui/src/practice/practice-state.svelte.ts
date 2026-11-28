// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The state of the practice ground for the views: the lessons the core offers, and the session of
// the active repository when it is a practice repository, with every task checked by the core
// against the repository's state. The core is asked again after every reload of the views
// (`AppState.reloadCount`) and every few seconds while the practice view is open, so a task gets
// its tick as soon as the repository is as the task wants it, without reloading anything.
// Reads are synchronous (the kit's extension points call them inside `$derived`); requests and
// writes happen in a microtask, never inside a derivation.

import { BackendError } from "../commands/backend";
import type { LessonInfo, OperationResult, PracticeSession } from "../commands/types";
import type { AppState } from "../state/app.svelte";

/** How often the open practice view asks the core which tasks are done. */
export const POLL_MS = 2500;

export function words(e: unknown): string {
  return BackendError.from(e).message;
}

/** The first task that is not done yet. */
export function currentTask(s: PracticeSession | null) {
  return s?.tasks.find((t) => !t.done) ?? null;
}

export class PracticeStore {
  lessons = $state<LessonInfo[]>([]);
  /** The session of the tab `#sessionTab`; `null`: that tab is not a practice repository. */
  #session = $state<PracticeSession | null>(null);
  #sessionTab = $state<string | null>(null);
  busy = $state(false);
  error = $state<string | null>(null);
  notice = $state<string | null>(null);
  loaded = $state(false);
  #asked = new Set<string>();
  #timer: ReturnType<typeof setInterval> | null = null;

  constructor(readonly app: AppState) {}

  /** The session of `repo` as last read; `null` for other repositories and until it is known. */
  session(repo: string | null | undefined): PracticeSession | null {
    if (!repo || repo !== this.app.activeTab?.id) return null;
    const key = `${this.app.reloadCount}\n${repo}`;
    if (!this.#asked.has(key)) {
      this.#asked.add(key);
      queueMicrotask(() => void this.#read(repo));
    }
    return this.#sessionTab === repo ? this.#session : null;
  }

  async #read(repo: string): Promise<void> {
    try {
      const s = await this.app.backend.practice.progress();
      if (this.app.activeTab?.id === repo) {
        this.#session = s;
        this.#sessionTab = repo;
      }
    } catch {
      // Not a practice repository, or the backend is not ready: no session.
      if (this.app.activeTab?.id === repo) {
        this.#session = null;
        this.#sessionTab = repo;
      }
    }
  }

  /** Reads the lessons and the session now (the view calls it when it opens). */
  async refresh(): Promise<void> {
    try {
      if (this.lessons.length === 0) this.lessons = await this.app.backend.practice.lessons();
      const repo = this.app.activeTab?.id;
      if (repo) await this.#read(repo);
      else {
        this.#session = null;
        this.#sessionTab = null;
      }
      this.error = null;
    } catch (e) {
      this.error = words(e);
    } finally {
      this.loaded = true;
    }
  }

  /** Polls while the view is open; returns what stops it. */
  watch(): () => void {
    this.#timer ??= setInterval(() => {
      const repo = this.app.activeTab?.id;
      if (repo && this.#sessionTab === repo && this.#session) void this.#read(repo);
    }, POLL_MS);
    return () => {
      if (this.#timer) clearInterval(this.#timer);
      this.#timer = null;
    };
  }

  async #do<T>(run: () => Promise<T>): Promise<T | undefined> {
    this.busy = true;
    this.error = null;
    this.notice = null;
    try {
      return await run();
    } catch (e) {
      this.error = words(e);
      return undefined;
    } finally {
      this.busy = false;
    }
  }

  /** Builds the lesson's repository and opens it as the active tab. */
  async start(lesson: string): Promise<boolean> {
    const done = await this.#do(() => this.app.backend.practice.start(lesson));
    if (!done) return false;
    this.app.set = done.tabs;
    this.app.error = null;
    this.#session = done.session;
    this.#sessionTab = done.tabs.active;
    await this.app.reload();
    return true;
  }

  /** Back to the start of the lesson: one operation, ⌘/Ctrl+Z takes it back. */
  async reset(): Promise<OperationResult | undefined> {
    const done = await this.#do(() => this.app.backend.practice.reset());
    if (done) {
      this.notice = `${done.message}. Undo with ⌘/Ctrl+Z.`;
      await this.app.reload();
    }
    return done;
  }

  /** Moves the practice repository to the trash and closes its tab. */
  async remove(): Promise<boolean> {
    const id = this.app.activeTab?.id;
    if (!id) return false;
    const set = await this.#do(() => this.app.backend.practice.remove(id));
    if (!set) return false;
    this.app.set = set;
    this.#session = null;
    this.#sessionTab = null;
    this.notice = "The practice repository was moved to the trash.";
    await this.app.reload();
    return true;
  }
}
