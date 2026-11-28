// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, strand C: "Try first…" on every rewriting action, and the dry-run view (`dryrun/preview`,
// props `{ action }`) with the result graph and diff. Merge, delete on a branch; cherry-pick,
// revert, reset on a commit; pull on the repository; commit and amend next to the commit message.
// The conflict radar (strand D) opens the same view for a merge.

import type { ExtensionAction, GitActionTarget, GitExtension, GitViews } from "@tailor-kit/git-ui";
import type { GitAction } from "@tailor-kit/git-ui/types";

import DryRunView from "../dryrun/DryRunView.svelte";
import { refName } from "../dryrun/text";
import type { ExtensionDeps } from "./index";

export const EXTENSION_ID = "dryrun";
/** The preview's view key: `views.open({ kind: "extension", id: PREVIEW_VIEW, props: { action } })`. */
export const PREVIEW_VIEW = `${EXTENSION_ID}/preview`;

export function tryFirst(views: GitViews, action: GitAction): void {
  views.open({ kind: "extension", id: PREVIEW_VIEW, props: { action } });
}

/** The "Try first…" actions on a thing in the Git views. */
export function tryActions(target: GitActionTarget): { id: string; label: string; action: GitAction }[] {
  switch (target.kind) {
    case "ref": {
      const name = refName(target.ref);
      if (target.ref.startsWith("refs/heads/")) {
        return [
          { id: "try-merge", label: `Try merging ${name} first…`, action: { action: "merge", from: name } },
          { id: "try-delete", label: `Try deleting ${name} first…`, action: { action: "delete-branch", name } },
        ];
      }
      if (target.ref.startsWith("refs/remotes/") || target.ref.startsWith("refs/tags/")) {
        return [{ id: "try-merge", label: `Try merging ${name} first…`, action: { action: "merge", from: name } }];
      }
      return [];
    }
    case "commit":
      return [
        { id: "try-cherry-pick", label: "Try cherry-pick first…", action: { action: "cherry-pick", commit: target.commit } },
        { id: "try-revert", label: "Try revert first…", action: { action: "revert", commit: target.commit } },
        { id: "try-reset", label: "Try resetting here first…", action: { action: "reset", target: target.commit, mode: "keep-changes" } },
      ];
    case "repository":
      return [{ id: "try-pull", label: "Try pull first…", action: { action: "pull" } }];
    default:
      return [];
  }
}

export function dryRunExtension(deps: ExtensionDeps): GitExtension | null {
  const { views } = deps;
  const entries = (list: { id: string; label: string; action: GitAction }[]): ExtensionAction[] =>
    list.map((t) => ({ id: t.id, label: t.label, icon: "eye", run: () => tryFirst(views, t.action) }));
  return {
    id: EXTENSION_ID,
    gitViews: () => [{ id: "preview", title: "Dry run", icon: "eye", component: DryRunView }],
    gitActions: (_ctx, target) => entries(tryActions(target)),
    commitFormActions(_ctx, target): readonly ExtensionAction[] {
      const message = target.message.get().trim();
      const what = target.staged ? { staged: true } : { paths: target.paths.map((p) => (p.startsWith("/") ? p : `/${p}`)) };
      const list: { id: string; label: string; action: GitAction }[] = [
        { id: "try-amend", label: "Try changing the last commit first…", action: { action: "amend", ...(message ? { message } : {}), ...what } },
      ];
      if (message && (target.staged || target.paths.length > 0)) {
        list.unshift({ id: "try-commit", label: "Try the commit first…", action: { action: "commit", message, ...what } });
      }
      return entries(list);
    },
  };
}
