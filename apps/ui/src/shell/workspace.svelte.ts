// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// What the shell shows beyond the tabs themselves (wave 1, strand C): a summary per tab, the
// worktrees of the active repository, recent repositories for the quick switcher, the quiet
// signs of failed background fetches, and which of switcher and settings view is open. Every
// value is what the backend last answered; nothing is computed here.

import type { GitRef, GitRemote, GitRepoSummary, GitStash, PullRequest } from "@tailor-kit/git-ui/types";

import { BackendError } from "../commands/backend";
import { TabActivityCache } from "./tab-activity";
import type { CloneRequest, ParkedChanges, RepoSet, RepoTab, TabActivity, WorktreeInfo } from "../commands/types";
import type { AppState } from "../state/app.svelte";

/** How often the summaries are read again (the core keeps "behind" current by fetching). */
export const SUMMARY_REFRESH_MS = 15_000;

/** `main ↑1 ↓2 ●5`, the text next to a tab's name. */
export function summaryText(s: GitRepoSummary | undefined): string {
  if (!s) return "";
  const parts = [s.branch ?? "detached"];
  if (s.ahead > 0) parts.push(`↑${s.ahead}`);
  if (s.behind > 0) parts.push(`↓${s.behind}`);
  if (s.changes > 0) parts.push(`●${s.changes}`);
  return parts.join(" ");
}

/** The same in words, for the accessible name and the tooltip. */
export function summarySentence(s: GitRepoSummary | undefined): string {
  if (!s) return "";
  const parts = [s.branch ? `Branch ${s.branch}` : "No branch"];
  if (s.operation) parts.push(`${s.operation} in progress`);
  if (s.ahead > 0) parts.push(`${s.ahead} to push`);
  if (s.behind > 0) parts.push(`${s.behind} to pull`);
  parts.push(s.changes === 0 ? "no changes" : `${s.changes} ${s.changes === 1 ? "change" : "changes"}`);
  return parts.join(", ");
}

export class WorkspaceState {
  summaries = $state<Record<string, GitRepoSummary>>({});
  /** Tab id to the message of its last failed background fetch. */
  issues = $state<Record<string, string>>({});
  worktrees = $state<WorktreeInfo[]>([]);
  /** Branches (local and remote) and tags of the active repository. */
  refs = $state<GitRef[]>([]);
  remotes = $state<GitRemote[]>([]);
  stashes = $state<GitStash[]>([]);
  /** Changes parked by switching branches (wave 2), per branch. */
  parked = $state<ParkedChanges[]>([]);
  /** The host of `origin` is one the review part knows: the sidebar lists its pull requests. */
  hasHost = $state(false);
  pulls = $state<PullRequest[]>([]);
  /** Branches and files the conflict radar expects to collide (0: nothing to show). */
  radarConflicts = $state(0);
  /** Changed files of the working copy (what the default view and the Working copy row follow). */
  changes = $state(0);
  recent = $state<RepoTab[]>([]);
  switcherOpen = $state(false);
  /** The settings view is open (the state lives in [`AppState`], which add-ons can reach). */
  get settingsOpen(): boolean {
    return this.app.settingsOpen;
  }

  /** V15: the sparkline numbers of the tabs, asked lazily (see `tab-activity.ts`). */
  #activity: TabActivityCache;
  #activityTick = $state(0);
  #activityReload = -1;

  constructor(readonly app: AppState) {
    this.#activity = new TabActivityCache(app.backend.stats, () => this.#activityTick++);
  }

  /** The commits of the last 4 weeks of an open tab; `undefined` until asked and answered,
   *  `null` when it could not be read. */
  activityOf(tab: string): TabActivity | null | undefined {
    void this.#activityTick;
    return this.#activity.get(tab);
  }

  /** Asks for the numbers of `tab`; once per tab until the app reloads. */
  askActivity = (tab: string): void => {
    if (this.#activityReload !== this.app.reloadCount) {
      this.#activityReload = this.app.reloadCount;
      this.#activity.invalidate();
    }
    this.#activity.ask(tab);
  };

  /** Reads the summary of every open tab and the fetch issues. A tab that cannot be read (its
   *  folder is gone) simply has no summary; a refresh never raises the app's error line. */
  refreshSummaries = async (): Promise<void> => {
    const tabs = this.app.set.tabs;
    const { workspace } = this.app.backend;
    const [read, issues] = await Promise.all([
      Promise.all(tabs.map((t) => workspace.summary(t.id).then((s) => [t.id, s] as const, () => null))),
      workspace.fetchIssues().catch(() => []),
    ]);
    // A newer set may have arrived meanwhile: keep what is still open.
    const open = new Set(this.app.set.tabs.map((t) => t.id));
    this.summaries = Object.fromEntries(read.filter((r) => r !== null && open.has(r[0])) as [string, GitRepoSummary][]);
    this.issues = Object.fromEntries(issues.filter((i) => open.has(i.id)).map((i) => [i.id, i.message]));
  };

  /** What the sidebar lists besides the Git panel: branches, remotes, tags, stashes and
   *  worktrees of the active repository (empty without one). Each part fails on its own. */
  refreshSidebar = async (): Promise<void> => {
    const id = this.app.set.active;
    if (id === null) {
      this.worktrees = [];
      this.refs = [];
      this.remotes = [];
      this.stashes = [];
      this.parked = [];
      this.hasHost = false;
      this.pulls = [];
      this.radarConflicts = 0;
      this.changes = 0;
      return;
    }
    const { workspace, git, parking, review, radar } = this.app.backend;
    const [worktrees, refs, remotes, stashes, parked, host, status, forecast] = await Promise.allSettled([
      workspace.worktrees(id),
      git.refs(),
      git.remotes(),
      git.stashes(),
      parking.list(),
      review.repo(),
      git.status(),
      radar.get(),
    ]);
    // Pull requests only where the host is known; a missing token or no network is no error here.
    const pulls = host.status === "fulfilled" && host.value ? await review.list().catch(() => [] as PullRequest[]) : [];
    // Another tab may have been activated meanwhile.
    if (this.app.set.active !== id) return;
    this.worktrees = worktrees.status === "fulfilled" ? worktrees.value : [];
    this.refs = refs.status === "fulfilled" ? refs.value : [];
    this.remotes = remotes.status === "fulfilled" ? remotes.value : [];
    this.stashes = stashes.status === "fulfilled" ? stashes.value : [];
    this.parked = parked.status === "fulfilled" ? parked.value : [];
    this.hasHost = host.status === "fulfilled" && host.value !== null;
    this.pulls = pulls.filter((p) => p.state === "open");
    this.changes = status.status === "fulfilled" ? status.value.files.length : 0;
    this.radarConflicts =
      forecast.status === "fulfilled" ? forecast.value.forecasts.reduce((n, f) => n + f.conflicts, 0) : 0;
  };

  openSwitcher = async (): Promise<void> => {
    this.switcherOpen = true;
    try {
      this.recent = await this.app.backend.workspace.recent();
    } catch {
      this.recent = [];
    }
  };

  closeSwitcher = () => {
    this.switcherOpen = false;
  };

  openSettings = () => {
    this.app.openSettings();
  };

  closeSettings = () => {
    this.app.closeSettings();
  };

  /** Clones and opens the result as a tab. Rejects with a `BackendError` the dialog shows. */
  clone = async (request: CloneRequest): Promise<void> => {
    this.#adopt(await this.app.backend.workspace.clone(request));
  };

  /** Folder picker, `git init`, a new tab. A failure shows in the status line. */
  init = async (): Promise<void> => {
    try {
      this.#adopt(await this.app.backend.workspace.init());
      this.app.error = null;
    } catch (e) {
      this.app.error = BackendError.from(e).message;
    }
  };

  #adopt(set: RepoSet): void {
    this.app.set = set;
    this.app.error = null;
  }
}
