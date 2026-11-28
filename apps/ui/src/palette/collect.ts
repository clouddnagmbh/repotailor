// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Where the palette's commands come from (docs/wellen/welle-8.md, decision 1): every Git action
// every extension offers on the repository (and on the commit and file that are selected, if
// any), the kit's own commands (wizards, review, "Browse files"), and what the window and the
// add-ons registered in the `palette` region. Nothing is listed twice under the same name.

import {
  commandsFor,
  gitWizardCommands,
  reviewCommands,
  type ActionCommand,
  type GitActionTarget,
  type GitHost,
  type GitViews,
} from "@tailor-kit/git-ui";

import type { AppState } from "../state/app.svelte";
import { dedupe, normalized, type PaletteRow } from "./model";

/** The words Git users type for the kit's plain-language commands. */
const ALIASES: Record<string, string> = {
  "send changes": "push",
  "get changes": "pull merge",
  "check for changes": "fetch",
  "undo last git action": "undo revert",
  "undo a commit": "revert",
  "copy a commit here": "cherry-pick",
  "new branch": "branch checkout -b",
  "park changes": "stash",
  "bring back parked changes": "stash pop apply",
  "delete parked changes": "stash drop",
  "stop the merge": "merge abort",
  "move branch back": "reset",
  "discard changes": "restore checkout clean",
  "publish branch": "push upstream",
  "browse files": "tree files",
};

/** The targets actions are asked for: the repository, and the selection of the window. */
export function targets(app: AppState, views: GitViews): GitActionTarget[] {
  const repository = app.activeTab?.id;
  if (!repository) return [];
  const out: GitActionTarget[] = [{ kind: "repository", repository }];
  // What is selected: the open view says it (a file, a blame, a commit in the graph), the
  // navigation history remembers what the views reported.
  const sel = app.nav.current?.selection;
  const v = views.current;
  let commit = sel?.commit;
  let path = sel?.path;
  let rev: string | undefined;
  if (v && (v.kind === "file" || v.kind === "blame")) {
    path = v.path;
    rev = v.rev;
  } else if (v?.kind === "file-history") path = v.path;
  else if (v?.kind === "graph" && v.select) commit = v.select;
  if (commit && !commit.startsWith("refs/")) out.push({ kind: "commit", repository, commit });
  if (path) out.push(rev ? { kind: "file", repository, path, rev } : { kind: "file", repository, path });
  return out;
}

const KIND_GROUP: Record<GitActionTarget["kind"], string> = {
  repository: "Repository",
  commit: "Selected commit",
  commits: "Selected commits",
  ref: "Selected branch",
  file: "Selected file",
  changes: "Changes",
  stash: "Parked",
  conflict: "Conflict",
};

function fromAction(c: ActionCommand, target: GitActionTarget): PaletteRow {
  return {
    id: `action:${target.kind}:${c.key}`,
    kind: "command",
    title: c.label,
    group: c.group === "ai" ? "AI" : KIND_GROUP[target.kind],
    icon: c.icon,
    badge: c.badge,
    ai: c.group === "ai",
    run: c.run,
  };
}

/** Every command of the window, in the order of their sources: add-on and window commands (the
 *  `palette` region), the actions of the extensions, the kit's own commands. */
export function collectCommands(app: AppState, views: GitViews, host: GitHost | undefined): PaletteRow[] {
  const rows: PaletteRow[] = [];
  const onerror = (message: string) => {
    app.error = message;
  };

  for (const c of app.regions.entries("palette", app)) {
    rows.push({
      id: `region:${c.id}`,
      kind: "command",
      title: c.title,
      group: c.group ?? "Window",
      icon: c.icon,
      shortcut: c.shortcut,
      keywords: c.keywords?.join(" "),
      ai: c.group?.toLowerCase() === "ai",
      run: () => c.run(app),
    });
  }

  if (host) {
    for (const target of targets(app, views).reverse()) {
      for (const c of commandsFor(host.extensions as Parameters<typeof commandsFor>[0], target, onerror)) rows.push(fromAction(c, target));
    }
    const kit = [...host.commands(views), ...gitWizardCommands(host, views), ...reviewCommands(host, views)];
    for (const c of kit) {
      rows.push({ id: `kit:${c.id}`, kind: "command", title: c.label, group: "Git", keywords: ALIASES[normalized(c.label)], run: () => c.run() });
    }
  }
  return dedupe(rows);
}

/** "Merge <branch> into <current>": one row per other local branch, listed only when the words
 *  "merge" is typed (they would flood the list otherwise). Enter applies the merge as the Git
 *  action it is (backup ref, operation log, undo); the plan is shown under the list first. */
export function mergeRows(app: AppState, current: string, others: readonly string[]): PaletteRow[] {
  const git = app.backend.git;
  return others.map((name) => ({
    id: `merge:${name}`,
    kind: "command" as const,
    title: `Merge ${name} into ${current}`,
    group: "Branches",
    icon: "merge",
    keywords: "merge combine integrate",
    plan: async () => {
      const plan = await git.plan({ action: "merge", from: name });
      if (plan.blocked) return { text: plan.blocked.message, blocked: true };
      const text = [...plan.steps, ...(plan.warnings ?? [])].join(" ");
      return text ? { text, blocked: false } : null;
    },
    run: async () => {
      await git.apply({ action: "merge", from: name });
      await app.reload();
    },
  }));
}
