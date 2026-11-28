// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand F, commit form part (wave 8: owner strand C): the commit template (`commit.template`),
// Conventional Commit help and "Change last commit" (the kit's amend wizard: plan, backup ref,
// undo) next to the commit message, and ⌘/Ctrl+Enter anywhere to go to the message. Pull, push,
// fetch and the pull request live in `sync-actions.ts` (owner strand D). The commit, push, pull
// and conflict views are the kit's own (`GitPanel`, `GitWizard`, the merge views).

import type { ExtensionAction, GitExtension } from "@tailor-kit/git-ui";

import { registerWorkspace } from "../workspace/register";
import ConventionalCommitDialog from "./ConventionalCommitDialog.svelte";
import type { ExtensionDeps } from "./index";
import { syncStateFor } from "./sync-state.svelte";

/** ⌘/Ctrl+Enter outside a field goes to the commit message; inside it the kit's form commits
 *  with the same keys. Two keystrokes from app start to a commit (`commit_keystrokes`). */
export function commitShortcut(target: Window): () => void {
  const mac = /Mac/.test(target.navigator.platform);
  const keydown = (e: KeyboardEvent) => {
    if (e.key !== "Enter" || !(mac ? e.metaKey : e.ctrlKey) || e.shiftKey || e.altKey || e.defaultPrevented) return;
    const el = e.target as HTMLElement | null;
    if (el?.closest("input:not([type=checkbox]):not([type=radio]), textarea, select, [contenteditable='true'], [role='dialog']")) return;
    const field = target.document.querySelector<HTMLTextAreaElement>('textarea[data-testid="git-message"]');
    if (!field) return;
    e.preventDefault();
    field.focus();
  };
  target.addEventListener("keydown", keydown);
  return () => target.removeEventListener("keydown", keydown);
}

export function syncExtension(deps: ExtensionDeps): GitExtension | null {
  const { app } = deps;
  const state = syncStateFor(app);
  // The default views of the main area (changes while dirty, else the history; wave 8, strand C).
  registerWorkspace(app);
  if (typeof window !== "undefined") commitShortcut(window);
  return {
    id: "sync",
    commitFormActions(_ctx, target): readonly ExtensionAction[] {
      const actions: ExtensionAction[] = [];
      const template = state.template;
      if (template !== null) {
        actions.push({
          id: "template",
          label: "Use commit template",
          icon: "file-text",
          run: () => {
            const current = target.message.get().trim();
            target.message.set(current ? `${template}\n\n${current}` : template);
          },
        });
      }
      actions.push(
        {
          id: "conventional",
          label: "Conventional commit…",
          icon: "edit",
          run: () =>
            app.showDialog({
              title: "Conventional commit",
              width: 480,
              component: ConventionalCommitDialog,
              props: { message: target.message.get(), apply: (text: string) => target.message.set(text) },
            }),
        },
      );
      return actions;
    },
  };
}
