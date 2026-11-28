// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// AI at the place of the task (wave 4 strand E made the two tasks, wave 8 strand F moves them to where
// they are needed):
//
// - the commit box: a sparkle in the message field (slot `assist`, ⌘⇧G) suggests a message and the
//   answer streams into the field; Esc or ⌘Z puts the old text back;
// - "Explain" on a commit, a file, the changes and a conflict (⌘⇧E on the selection): the answer
//   streams into the inspector tab "Explain";
// - every call asks first, in a small popover with one "Send" (docs/wellen/welle-8.md 2.1, decision 4);
// - the sparkle of the context bar opens the palette on the actions of the group "ai" of the
//   selection; the actions of this file carry that group, and so can an add-on's;
// - nothing is shown until AI is set up; the palette has "AI: Set up with your own key…".
//
// The controller (`ai/controller.svelte.ts`) goes through `ai.preview` and `ai.run` of the core, the
// only path: masking, the policy and an override's destination are the core's. No key and no
// repository content passes through this file. The old dialog (`ai/AiTaskDialog.svelte`) stays as a
// fallback and is not used by default.

import type { ExtensionAction, GitExtension } from "@tailor-kit/git-ui";
import { mount } from "svelte";

import AiLayer from "../ai/AiLayer.svelte";
import CommitAssist from "../ai/CommitAssist.svelte";
import { aiInline, type AiInline } from "../ai/controller.svelte";
import ExplainTab from "../ai/ExplainTab.svelte";
import ToolbarSpark from "../ai/ToolbarSpark.svelte";
import type { AiTask } from "../commands/types";
import type { AppState } from "../state/app.svelte";
import type { ExtensionDeps } from "./index";

const wired = new WeakSet<AppState>();

/** What ⌘⇧E explains: the selected commit (or one file of it), else the open changes. */
export function selectionTask(app: Pick<AppState, "nav">): { task: AiTask; title: string } | null {
  const sel = app.nav.current?.selection;
  if (sel?.commit && sel.path) {
    return { task: { task: "explain", target: { what: "diff", from: `${sel.commit}^`, path: sel.path } }, title: "Explain changes" };
  }
  if (sel?.commit) return { task: { task: "explain", target: { what: "commit", rev: sel.commit } }, title: "Explain commit" };
  if (sel?.path) return { task: { task: "explain", target: { what: "working-copy", paths: [sel.path] } }, title: "Explain changes" };
  return { task: { task: "explain", target: { what: "working-copy" } }, title: "Explain open changes" };
}

function wire(app: AppState, ai: AiInline): void {
  if (wired.has(app)) return;
  wired.add(app);
  ai.listen();
  if (typeof document !== "undefined") mount(AiLayer, { target: document.body, props: { ai } });
  const r = app.regions;
  r.register("inspector", { id: "explain", title: "Explain", icon: "spark", order: 50, when: () => ai.configured || ai.explain.status !== "idle", component: ExplainTab });
  r.register("commit-box", { id: "ai-suggest", slot: "assist", title: "Suggest a commit message", when: () => ai.configured, component: CommitAssist });
  r.register("toolbar", { id: "ai", placement: "right", title: "AI actions for the selection", order: 10, when: () => ai.configured, component: ToolbarSpark });
  r.register("shortcut", { id: "ai-message", run: () => (ai.target ? void ai.suggest() : false) });
  const explainSelection = (a: Pick<AppState, "nav">) => {
    const s = selectionTask(a);
    if (!s) return false;
    void ai.explainTask(s.task, s.title);
  };
  ai.onExplainKey = () => void explainSelection(app);
  r.register("shortcut", { id: "ai-explain", run: explainSelection });
  r.register("palette", { id: "ai-setup", title: "AI: Set up with your own key…", group: "AI", keywords: ["assistant", "provider", "api key", "model"], icon: "spark", when: () => !ai.configured, run: () => ai.setup() });
  r.register("palette", { id: "ai-providers", title: "AI: Providers and keys…", group: "AI", keywords: ["assistant", "provider", "api key", "model"], icon: "spark", when: () => ai.configured, run: () => ai.setup() });
}

export function aiExtension({ app }: ExtensionDeps): GitExtension | null {
  const ai = aiInline(app);
  wire(app, ai);

  const explain = (id: string, label: string, task: AiTask, inline = false): ExtensionAction => ({
    id,
    label,
    icon: "spark",
    group: "ai",
    inline,
    run: () => void ai.explainTask(task, label),
  });

  return {
    id: "ai",
    commitFormActions: (_ctx, target) => {
      const form = { message: target.message, paths: target.paths, staged: target.staged };
      ai.target = form;
      return [
        {
          id: "suggest",
          label: "Suggest message",
          icon: "spark",
          group: "ai",
          // Until the commit box draws its own sparkle (slot `assist`), the kit's form shows it as a button
          // (the kit reads this list once, so it cannot follow `ai.configured`; a press then explains the setup).
          inline: true,
          run: () => void ai.suggest(form),
        },
      ];
    },
    gitActions: (_ctx, target): readonly ExtensionAction[] => {
      switch (target.kind) {
        case "commit":
          return [explain("explain", "Explain", { task: "explain", target: { what: "commit", rev: target.commit } }, true)];
        case "changes":
          return [explain("explain", "Explain changes", { task: "explain", target: { what: "working-copy", paths: target.paths } })];
        case "file":
          if (target.directory) return [];
          // In a commit: what that commit changed in the file; else the open changes of the file.
          return [
            target.rev
              ? explain("explain", "Explain", { task: "explain", target: { what: "diff", from: `${target.rev}^`, path: target.path } }, true)
              : explain("explain", "Explain", { task: "explain", target: { what: "working-copy", paths: [target.path] } }, true),
          ];
        case "conflict":
          // The working file with its conflict markers; the explanation says what each side did.
          return [explain("explain-conflict", "Explain this conflict", { task: "explain", target: { what: "working-copy", paths: [target.path] } }, true)];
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
