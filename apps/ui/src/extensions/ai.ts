// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 4, strand E: AI basics through the kit's extension points, two tasks and nothing more.
//
// - The commit form: "Suggest message" writes a message for what the form would commit. The answer
//   streams into a dialog and goes into the form only when the user presses "Use message".
// - "Explain" on a commit, on the changed files (the whole working copy, or the selection), on one
//   file (what it changed in a commit, or the open changes) and on two revisions selected together.
//
// The dialog (`ai/AiTaskDialog.svelte`) checks that AI is set up and allowed for this repository,
// shows what will be sent (masked) when the settings ask for it, and streams the answer. No key and
// no repository content ever passes through this file.

import type { ExtensionAction, GitExtension } from "@tailor-kit/git-ui";

import AiTaskDialog from "../ai/AiTaskDialog.svelte";
import type { AiTask } from "../commands/types";
import type { ExtensionDeps } from "./index";

export function aiExtension({ app }: ExtensionDeps): GitExtension | null {
  const open = (title: string, task: AiTask, apply?: (text: string) => void) =>
    app.showDialog({ title, width: 720, component: AiTaskDialog, props: { backend: app.backend, task, apply } });

  const explain = (id: string, label: string, task: AiTask): ExtensionAction => ({
    id,
    label,
    icon: "spark",
    run: () => open("Explain", task),
  });

  return {
    id: "ai",
    commitFormActions: (_ctx, target) => [
      {
        id: "suggest",
        label: "Suggest message",
        icon: "generate",
        inline: true,
        run: () =>
          open("Suggest a commit message", { task: "commit-message", paths: [...target.paths], staged: target.staged }, (text) =>
            target.message.set(text),
          ),
      },
    ],
    gitActions: (_ctx, target): readonly ExtensionAction[] => {
      switch (target.kind) {
        case "commit":
          return [explain("explain", "Explain commit", { task: "explain", target: { what: "commit", rev: target.commit } })];
        case "changes":
          return [explain("explain", "Explain changes", { task: "explain", target: { what: "working-copy", paths: target.paths } })];
        case "file":
          if (target.directory) return [];
          // In a commit: what that commit changed in the file; else the open changes of the file.
          return [
            target.rev
              ? explain("explain", "Explain changes", { task: "explain", target: { what: "diff", from: `${target.rev}^`, path: target.path } })
              : explain("explain", "Explain changes", { task: "explain", target: { what: "working-copy", paths: [target.path] } }),
          ];
        case "repository":
          return [explain("explain", "Explain open changes", { task: "explain", target: { what: "working-copy" } })];
        default:
          return [];
      }
    },
    rangeActions: (_ctx, target) => [
      explain("explain", "Explain changes between these", { task: "explain", target: { what: "diff", from: target.from, to: target.to } }),
    ],
  };
}
