// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand F: hooks and external tools in the Git views, through the kit's extension points.
//
// - The Git panel (repository actions): "Hooks…" opens the view with the live output and the
//   last runs; "Skip hooks once" skips pre-commit, commit-msg and pre-push for the next action
//   (as `--no-verify`); "Open in Terminal / Finder or Explorer / editor".
// - A hook that is running shows a hint in the graph and the changes with "Show output" and
//   "Stop"; a hint says which hooks cannot run when there is no shell for them (Windows).
// - Files: "Open in diff tool"; conflicted files: "Resolve with merge tool" (an operation: undo
//   brings the conflict back); "Open in editor", "Show in Finder/Explorer".

import type { GitExtension } from "@tailor-kit/git-ui";

import { HooksStore, hookWords, isRunning } from "../hooks/hooks-state.svelte";
import HooksView from "../hooks/HooksView.svelte";
import type { ExtensionDeps } from "./index";

export const HOOKS_VIEW = "hooks/output";

/** Finder on macOS, Explorer on Windows, else the file manager. */
function folderWord(): string {
  const p = typeof navigator === "undefined" ? "" : navigator.platform;
  if (/mac/i.test(p)) return "Finder";
  if (/win/i.test(p)) return "Explorer";
  return "file manager";
}

export function hooksExtension({ app, views }: ExtensionDeps): GitExtension | null {
  const store = new HooksStore(app);
  const show = () => views.open({ kind: "extension", id: HOOKS_VIEW, props: { store } });
  const fail = (e: unknown) => {
    throw e instanceof Error ? e : new Error(String(e));
  };

  return {
    id: "hooks",
    gitActions: (_ctx, target) => {
      switch (target.kind) {
        case "repository": {
          // Out in the open while a hook runs or the last one failed; else in the "More" menu.
          const last = store.get(target.repository)[0];
          const attention = !!last && (isRunning(last) || (!last.cancelled && last.exit_code !== 0));
          return [
            { id: "output", label: attention && isRunning(last) ? `${last.name} is running…` : "Hooks…", icon: "code", inline: attention, run: show },
            {
              id: "skip",
              label: store.skipping ? "Do not skip hooks" : "Skip hooks once",
              icon: "close",
              run: () => store.toggleSkip(),
            },
            { id: "terminal", label: "Open in Terminal", icon: "code", run: () => app.backend.hooks.open("terminal") },
            { id: "folder", label: `Open in ${folderWord()}`, icon: "folder", run: () => app.backend.hooks.open("folder") },
            { id: "editor", label: "Open in editor", icon: "edit", run: () => app.backend.hooks.open("editor") },
          ];
        }
        case "file":
          if (target.directory) {
            return [{ id: "folder", label: `Show in ${folderWord()}`, icon: "folder", run: () => app.backend.hooks.open("folder", target.path) }];
          }
          return [
            ...(target.rev === undefined || target.rev === ""
              ? [{ id: "difftool", label: "Open in diff tool", icon: "compare", run: () => app.backend.hooks.diff(target.path).catch(fail) }]
              : [{ id: "difftool", label: "Open in diff tool", icon: "compare", run: () => app.backend.hooks.diff(target.path, `${target.rev}^`).catch(fail) }]),
            { id: "editor", label: "Open in editor", icon: "edit", run: () => app.backend.hooks.open("editor", target.path) },
            { id: "folder", label: `Show in ${folderWord()}`, icon: "folder", run: () => app.backend.hooks.open("folder", target.path) },
          ];
        case "conflict":
          return [
            {
              id: "mergetool",
              label: "Resolve with merge tool",
              icon: "merge",
              run: async () => {
                try {
                  await app.backend.hooks.merge(target.path);
                } finally {
                  app.reload();
                }
              },
            },
          ];
        default:
          return [];
      }
    },
    gitViews: () => [{ id: "output", title: "Hooks", icon: "code", component: HooksView }],
    gitHints: (_ctx, target) => {
      if (target.view !== "graph" && target.view !== "changes") return [];
      const running = store.running(target.repository);
      if (running && isRunning(running)) {
        return [
          {
            id: `running-${running.id}`,
            text: `${hookWords(running)} is running for your ${running.action}.`,
            actions: [
              { label: "Show output", run: show },
              { label: "Stop", run: () => store.cancel(running) },
            ],
          },
        ];
      }
      const problem = store.environment(target.repository)?.problem;
      if (problem) return [{ id: "no-shell", text: problem, actions: [{ label: "Show hooks", run: show }], scope: "target" }];
      return [];
    },
  };
}
