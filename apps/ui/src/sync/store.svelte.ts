// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand D: what the sync cluster and its popover know about the active repository, as
// the core last said it (`SyncOverviewApi`), plus the conflict radar's collisions with the
// upstream and the last failure of a fetch. Read again with the active tab, after every reload
// and every `POLL_MS` (the background fetch moves the numbers without asking the window). The
// actions are the core's own (`GitApi.apply`: plan, snapshot, undo); nothing here writes by
// itself, and a failure is a warning at the cluster, never a dialog.

import type { GitViews } from "@tailor-kit/git-ui";
import type { GitAction, GitActionResult } from "@tailor-kit/git-ui/types";

import { BackendError } from "../commands/backend";
import type { SyncOverview } from "../commands/types";
import type { AppState } from "../state/app.svelte";
import { LeaseState } from "../lease/lease-state.svelte";
import { actionOf, primary, pullTitle, pushResult, remoteOf, type SyncKind, type SyncPrimary } from "./model";

/** How often the numbers are read again without a reload. */
export const POLL_MS = 15_000;
/** How long "Pushed 2 commits" and its pull request offer stay. */
export const NOTICE_MS = 12_000;

export interface SyncNotice {
  text: string;
  /** Offers "Create pull request" (the branch is on the server and a host is known). */
  pull: boolean;
  /** The title the pull request form starts with. */
  title?: string;
}

export class SyncStore {
  overview = $state<SyncOverview | null>(null);
  /** The first remote of the repository; `null`: none. */
  remote = $state<string | null>(null);
  /** Files a pull would make collide, from the conflict radar. */
  collisions = $state<string[]>([]);
  /** Why the last fetch, pull or push failed. */
  problem = $state<string | null>(null);
  /** The kind running right now. */
  busy = $state<SyncKind | null>(null);
  notice = $state<SyncNotice | null>(null);
  /** Which side the open popover was asked for (`null`: closed). */
  popover = $state<"in" | "out" | "both" | null>(null);
  /** Seconds since the epoch, moved by the poll (for "12 s ago"). */
  now = $state(Math.floor(Date.now() / 1000));
  /** Set by the sync actions extension: the token first, then the kit's form, prefilled. */
  createPull: (head?: string, title?: string) => Promise<void> = async () => {};
  readonly lease: LeaseState;
  #cleanup: () => void;
  #timer: ReturnType<typeof setInterval>;
  #noticeTimer: ReturnType<typeof setTimeout> | undefined;
  #token = 0;
  /** `problem` is the background fetch's, so a later good fetch clears it. */
  #fromIssue = false;

  constructor(
    readonly app: AppState,
    readonly views: GitViews,
  ) {
    this.lease = new LeaseState(app);
    this.#cleanup = $effect.root(() => {
      $effect(() => {
        void app.activeTab?.id;
        void app.reloadCount;
        void this.refresh();
      });
    });
    this.#timer = setInterval(() => void this.refresh(), POLL_MS);
  }

  dispose(): void {
    this.#cleanup();
    this.lease.dispose();
    clearInterval(this.#timer);
    clearTimeout(this.#noticeTimer);
  }

  get primary(): SyncPrimary | null {
    return this.overview ? primary(this.overview, { now: this.now, remote: this.remote, collisions: this.collisions, problem: this.problem }) : null;
  }

  async refresh(): Promise<void> {
    const token = ++this.#token;
    const { backend, activeTab } = this.app;
    if (!activeTab) {
      this.overview = null;
      this.collisions = [];
      return;
    }
    try {
      const [overview, remotes, radar, issues] = await Promise.all([
        backend.syncOverview.get(),
        backend.git.remotes().catch(() => []),
        backend.radar.get().catch(() => null),
        backend.workspace.fetchIssues().catch(() => []),
      ]);
      if (token !== this.#token) return;
      this.overview = overview;
      this.remote = remotes[0]?.name ?? null;
      this.now = Math.floor(Date.now() / 1000);
      const up = radar?.forecasts.find((f) => f.target.kind === "upstream" && f.conflicts > 0);
      this.collisions = up ? up.files.filter((f) => f.conflicts?.length).map((f) => f.path) : [];
      const issue = issues.find((i) => i.id === activeTab.id);
      if (issue) {
        this.problem = issue.message;
        this.#fromIssue = true;
      } else if (this.#fromIssue) {
        this.problem = null;
        this.#fromIssue = false;
      }
    } catch (e) {
      if (token === this.#token) this.problem = BackendError.from(e).message;
    }
  }

  /** The action of the main button. */
  async run(kind: SyncKind): Promise<void> {
    const o = this.overview;
    if (!o || this.busy) return;
    if (kind === "resolve") {
      this.popover = "both";
      return;
    }
    const action = actionOf(kind, o, this.remote ?? remoteOf(o.upstream ?? "origin/"));
    if (action) await this.apply(action, kind);
  }

  /** Runs `action` as one core operation; failures become the warning at the cluster. */
  async apply(action: GitAction, kind: SyncKind | null = null): Promise<GitActionResult | null> {
    const o = this.overview;
    if (this.busy) return null;
    this.busy = kind ?? "pull";
    this.popover = null;
    try {
      const result = await this.app.backend.git.apply(action);
      this.problem = null;
      if (result.outcome?.outcome === "conflicts") this.views.open({ kind: "merge" });
      await this.app.reload();
      if (kind === "push" && o?.upstream) await this.#pushed(o);
      else if (kind === "publish" && o) await this.#published(o);
      return result;
    } catch (e) {
      const err = BackendError.from(e);
      this.problem = err.kind === "git-auth" ? `Sign-in needed for ${err.message}.` : err.message;
      return null;
    } finally {
      this.busy = null;
    }
  }

  async #pushed(o: SyncOverview): Promise<void> {
    const review = await this.app.backend.review.repo().catch(() => null);
    this.#notify({ text: pushResult(o.ahead, o.upstream ?? ""), pull: Boolean(review) && !isDefault(o.branch), title: await this.#title(o) });
  }

  async #published(o: SyncOverview): Promise<void> {
    const review = await this.app.backend.review.repo().catch(() => null);
    const remote = this.remote ?? "origin";
    this.#notify({ text: `Published ${o.branch} to ${remote}.`, pull: Boolean(review) && !isDefault(o.branch), title: await this.#title(o) });
  }

  /** The title of the pull request: the one commit the branch has beyond the default branch, else
   *  the branch's own name in words. */
  async #title(o: SyncOverview): Promise<string> {
    const { git } = this.app.backend;
    for (const base of ["main", "master", "develop", "trunk"]) {
      try {
        await git.revParse(base);
        const own = await git.commits(base, o.branch, 2);
        if (own.length === 1 && own[0]) return own[0].summary;
        break;
      } catch {
        /* try the next default branch */
      }
    }
    return pullTitle(null, o.branch);
  }

  #notify(notice: SyncNotice): void {
    this.notice = notice;
    clearTimeout(this.#noticeTimer);
    this.#noticeTimer = setTimeout(() => (this.notice = null), NOTICE_MS);
  }

  dismissNotice(): void {
    clearTimeout(this.#noticeTimer);
    this.notice = null;
  }

  /** Fetch, as its own entry (⟳, the keys). */
  fetch = (): Promise<void> => this.run("fetch");

  /** The popover's other doors. */
  openCompare(left?: string, right?: string): void {
    this.popover = null;
    this.views.open({ kind: "extension", id: COMPARE_VIEW, props: { left, right } });
  }

  preview(action: GitAction): void {
    this.popover = null;
    this.views.open({ kind: "extension", id: "dryrun/preview", props: { action } });
  }
}

export const COMPARE_VIEW = "sync-actions/compare";

const DEFAULTS = new Set(["main", "master", "develop", "trunk"]);
const isDefault = (branch: string) => DEFAULTS.has(branch);

const stores = new WeakMap<AppState, SyncStore>();

export function syncStoreFor(app: AppState, views?: GitViews): SyncStore {
  let store = stores.get(app);
  if (!store) {
    if (!views) throw new Error("The sync store of this window was not created.");
    stores.set(app, (store = new SyncStore(app, views)));
  }
  return store;
}
