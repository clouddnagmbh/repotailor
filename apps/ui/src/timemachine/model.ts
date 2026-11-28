// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Plain functions of the timeline view (tested without a browser).

import type { RestorePoint, TimelineEntry } from "../commands/types";

/** The point a timeline entry restores: a snapshot, or the state after an operation (`before`:
 *  the state before it). */
export function pointOf(entry: TimelineEntry, before = false): RestorePoint {
  return entry.kind === "snapshot" ? { kind: "snapshot", id: entry.id } : { kind: "operation", id: entry.id, before };
}

export function entryKey(entry: TimelineEntry): string {
  return `${entry.kind}:${entry.id}`;
}

const REASONS: Record<string, string> = {
  timer: "Snapshot",
  "before-action": "Before an action",
  manual: "Snapshot by hand",
};

/** The title of an entry in plain words. */
export function entryTitle(entry: TimelineEntry): string {
  if (entry.kind === "snapshot") return REASONS[entry.reason] ?? "Snapshot";
  return entry.summary || entry.action;
}

/** Who exactly started an operation (`agent:claude-code#3`), when it says more than the source. */
export function entryActor(entry: TimelineEntry): string | null {
  return entry.kind === "operation" && entry.actor ? entry.actor : null;
}

/** A short line under the title. */
export function entryDetail(entry: TimelineEntry): string {
  if (entry.kind === "snapshot") {
    const n = entry.files.length;
    const files = n === 0 ? "no uncommitted changes" : n === 1 ? "1 changed file" : `${n} changed files`;
    return entry.branch ? `${files} on ${entry.branch}` : files;
  }
  const parts: string[] = [];
  if (entry.interrupted) parts.push("interrupted");
  const refs = entry.refs.filter((r) => r.name !== "HEAD").length;
  if (refs > 0) parts.push(refs === 1 ? "1 ref moved" : `${refs} refs moved`);
  const files = entry.files?.length ?? 0;
  if (files > 0) parts.push(files === 1 ? "1 file" : `${files} files`);
  return parts.join(" · ") || entry.action;
}

/** Local date and time of a Unix second. */
export function when(unix: number, now = Date.now() / 1000): string {
  const d = new Date(unix * 1000);
  const time = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const today = new Date(now * 1000).toDateString() === d.toDateString();
  return today ? time : `${d.toLocaleDateString()} ${time}`;
}

/** A ref name as shown. */
export function shortRef(name: string): string {
  return name.replace(/^refs\/(heads|tags)\//, "").replace(/^refs\/remotes\//, "");
}
