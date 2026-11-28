// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand D: the state machine of the sync cluster (docs/wellen/welle-8.md, section 7.1).
// Plain functions of the overview the core reports: which one action the state asks for, what
// the plan says, the sentence under the diverged picture. No Git here, nothing that writes.

import type { GitAction } from "@tailor-kit/git-ui/types";

import type { SyncOverview } from "../commands/types";

/** The one action the cluster offers as its main button. */
export type SyncKind = "fetch" | "pull" | "push" | "resolve" | "publish";

/** The six states of the cluster. */
export type SyncState = "idle" | "behind" | "ahead" | "diverged" | "unpublished" | "detached";

export interface SyncContext {
  /** Seconds since the epoch, for "12 s ago". */
  now: number;
  /** The remote a branch is published to (the first one); `null`: the repository has none. */
  remote: string | null;
  /** Files a pull would make collide, from the conflict radar (empty: none). */
  collisions: string[];
  /** Why the last fetch failed (network, sign-in); `null`: it did not. */
  problem: string | null;
}

export interface SyncPrimary {
  kind: SyncKind;
  state: SyncState;
  label: string;
  /** The button is the yellow one; Fetch is the grey one. */
  emphasis: boolean;
  /** The tooltip, one sentence. */
  plan: string;
  /** A warning for the ⚠ at the cluster (collision or fetch problem); `null`: none. */
  warning: string | null;
}

export const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? "" : "s"}`;

/** "12 s ago", "3 min ago", "2 h ago", "4 days ago". */
export function ago(now: number, then: number): string {
  const s = Math.max(0, now - then);
  if (s < 60) return `${s} s ago`;
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86_400) return `${Math.floor(s / 3600)} h ago`;
  const d = Math.floor(s / 86_400);
  return d === 1 ? "1 day ago" : `${d} days ago`;
}

export function stateOf(o: SyncOverview | null, ctx: Pick<SyncContext, "remote">): SyncState {
  if (!o || !o.branch) return "detached";
  if (!o.upstream) return ctx.remote ? "unpublished" : "idle";
  if (o.ahead > 0 && o.behind > 0) return "diverged";
  if (o.behind > 0) return "behind";
  if (o.ahead > 0) return "ahead";
  return "idle";
}

/** "origin" of "origin/main". */
export function remoteOf(upstream: string): string {
  const i = upstream.indexOf("/");
  return i > 0 ? upstream.slice(0, i) : upstream;
}

const files = (n: number) => (n === 1 ? "1 file would collide" : `${n} files would collide`);

/** The collision warning: "2 files would collide with origin/main". */
export function collisionWarning(paths: string[], upstream: string): string | null {
  return paths.length > 0 ? `${files(paths.length)} with ${upstream}.` : null;
}

export function primary(o: SyncOverview | null, ctx: SyncContext): SyncPrimary {
  const state = stateOf(o, ctx);
  const warning = ctx.problem ? `Could not reach the server: ${ctx.problem}` : o?.upstream ? collisionWarning(ctx.collisions, o.upstream) : null;
  if (!o || state === "detached") {
    return { kind: "fetch", state, label: "Fetch", emphasis: false, plan: "Not on a branch: fetch only updates what the server has.", warning };
  }
  const up = o.upstream ?? "";
  switch (state) {
    case "behind":
      return {
        kind: "pull",
        state,
        label: `Pull ↓${o.behind}`,
        emphasis: true,
        plan: `${plural(o.behind, "commit")} from ${up}, fast-forward.`,
        warning,
      };
    case "ahead":
      return { kind: "push", state, label: `Push ↑${o.ahead}`, emphasis: true, plan: `${plural(o.ahead, "commit")} to ${up}.`, warning };
    case "diverged":
      return {
        kind: "resolve",
        state,
        label: `Resolve ↓${o.behind} ↑${o.ahead}…`,
        emphasis: true,
        plan: `${up} and ${o.branch} both have new commits. Choose how to bring them together.`,
        warning,
      };
    case "unpublished": {
      const remote = ctx.remote ?? "origin";
      return {
        kind: "publish",
        state,
        label: "Publish branch",
        emphasis: true,
        plan: `Creates ${remote}/${o.branch} and tracks it.`,
        warning,
      };
    }
    default:
      return {
        kind: "fetch",
        state,
        label: "Fetch",
        emphasis: false,
        plan: o.fetched_at ? `Fetched ${ago(ctx.now, o.fetched_at)}.` : o.upstream ? "Not fetched yet." : "No remote to fetch from.",
        warning,
      };
  }
}

/** What the main button runs; `resolve` runs nothing, it opens the picture. */
export function actionOf(kind: SyncKind, o: SyncOverview, remote: string): GitAction | null {
  switch (kind) {
    case "fetch":
      return { action: "fetch" };
    case "pull":
      return { action: "pull" };
    case "push":
      return { action: "push" };
    case "publish":
      return { action: "publish", branch: o.branch, remote };
    case "resolve":
      return null;
  }
}

/** The sentence under the diverged picture. */
export function explain(o: SyncOverview): string {
  const since = o.base ? ` since ${o.base.slice(0, 7)}` : "";
  return `You and ${o.upstream ?? "the server"} both added commits${since}.`;
}

/** "+800" when a side lists fewer commits than it has. */
export function hiddenCount(total: number, listed: number): number {
  return Math.max(0, total - listed);
}

export function pushResult(n: number, upstream: string): string {
  return `Pushed ${plural(n, "commit")} to ${upstream}.`;
}

/** A title for a pull request made from the newest commit of the branch, or the branch's name. */
export function pullTitle(o: SyncOverview | null, branch: string): string {
  const only = o && o.outgoing.length === 1 ? o.outgoing[0] : null;
  if (only) return only.summary;
  const last = branch.split("/").pop() ?? branch;
  const words = last.replace(/[-_]+/g, " ").trim();
  return words ? words.charAt(0).toUpperCase() + words.slice(1) : branch;
}
