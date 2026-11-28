// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// A demo add-on that exists only in this harness (`?addons=demo`): it shows that every extension
// point of `startApp` works, and is never shipped. It names no product feature.

import type { AppAddons, RebasePlanSource } from "@repotailor/ui";

import DemoPage from "./DemoPage.svelte";
import DemoPanel from "./DemoPanel.svelte";
import DemoStatus from "./DemoStatus.svelte";

const reverse: RebasePlanSource = {
  id: "demo-reverse",
  title: "reverse order",
  async propose(_request, todo) {
    return { todo: { ...todo, items: [...todo.items].reverse() }, notes: ["Reversed the order of the commits (demo)."] };
  },
};

/** A proposal with a commit that is not in the rebase: the editor must refuse it. */
const alien: RebasePlanSource = {
  id: "demo-alien",
  title: "unknown commit",
  async propose(_request, todo) {
    const [first, ...rest] = todo.items;
    if (!first) return { todo, notes: [] };
    return { todo: { ...todo, items: [{ ...first, step: { ...first.step, commit: "f".repeat(40) } }, ...rest] }, notes: [] };
  },
};

export const demoAddon: AppAddons = {
  extensions: ({ app }) => [
    {
      id: "demo-addon",
      // Offers a message to the commit form through the app; the form decides whether to show it.
      commitFormActions: () => [
        { id: "demo-draft", label: "Demo: draft a commit message", icon: "spark", run: () => void app.setCommitDraft("feat: drafted by the demo add-on") },
      ],
      gitActions: (_ctx, target) =>
        target.kind === "changes"
          ? [
              { id: "demo-note", label: "Demo: note these changes", icon: "spark", inline: true, badge: "Demo", run: () => void (app.error = `Demo action on ${target.paths.length} file(s)`) },
              { id: "demo-settings", label: "Demo: open its settings", icon: "spark", inline: true, run: () => app.openSettings("demo") },
            ]
          : [],
    },
  ],
  settingsPages: [{ id: "demo", title: "Demo add-on", component: DemoPage }],
  rebasePlanSources: [reverse, alien],
  panels: [{ id: "demo", title: "Demo", icon: "spark", component: DemoPanel }],
  conflictBanners: [
    {
      id: "demo-banner",
      banner: (app, path) => ({
        text: `Demo note about ${path}`,
        tone: "warning",
        actions: [{ label: "Demo: acknowledge", run: () => void (app.error = `Demo acknowledged ${path}`) }],
      }),
    },
  ],
  statusItems: [{ id: "demo", component: DemoStatus }],
};
