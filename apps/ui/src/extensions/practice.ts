// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand C: the practice ground: lessons, tasks, hints, the command-line way.
//
// - The Git panel (repository actions): "Practice…" opens the view `practice/lessons` (lessons to
//   start, and the tasks of the current lesson with their hint and the command-line way).
// - While the active repository is a practice repository, the changes and the graph carry a calm
//   hint with the next task, and "Show the lesson" opens the view.

import type { GitExtension } from "@tailor-kit/git-ui";

import { currentTask, PracticeStore } from "../practice/practice-state.svelte";
import PracticeView from "../practice/PracticeView.svelte";
import type { ExtensionDeps } from "./index";

export const PRACTICE_VIEW = "practice/lessons";

export function practiceExtension({ app, views }: ExtensionDeps): GitExtension | null {
  const store = new PracticeStore(app);
  function show() {
    return views.open({ kind: "extension", id: PRACTICE_VIEW, props: { store, show: () => setTimeout(show, 0) } });
  }
  return {
    id: "practice",
    gitViews: () => [{ id: "lessons", title: "Practice", icon: "play", component: PracticeView }],
    gitActions: (_ctx, target) => {
      if (target.kind !== "repository") return [];
      return [{ id: "practice", label: "Practice…", icon: "play", run: show }];
    },
    gitHints: (_ctx, target) => {
      if (target.view !== "changes" && target.view !== "graph") return [];
      const session = store.session(target.repository);
      if (!session) return [];
      const next = currentTask(session);
      const done = session.tasks.filter((t) => t.done).length;
      return [
        {
          id: `practice-${session.lesson}-${next?.id ?? "finished"}`,
          text: next
            ? `Practice, ${session.title}: task ${done + 1} of ${session.tasks.length}. ${next.title}.`
            : `Practice, ${session.title}: all tasks are done.`,
          actions: [{ label: "Show the lesson", run: show }],
        },
      ];
    },
  };
}
