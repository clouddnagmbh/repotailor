// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Wave 4, strand D: team rules from .gittailor.yml: violations in the commit form, hook trust.
//
// - Commit form: while the message breaks a rule of the file, an action next to the message says
//   how many; it opens the list in plain words, before the commit. A `block` also refuses the
//   commit itself (`gt_app::team::before_action`). A file that cannot be read says so there too.
// - Hooks the file names wait for the user's trust: a hint in the Git views opens a dialog with
//   exactly the commands; trust is tied to that list.

import type { ExtensionAction, ExtensionHint, GitExtension } from "@tailor-kit/git-ui";

import TrustDialog from "../team/TrustDialog.svelte";
import ViolationsDialog from "../team/ViolationsDialog.svelte";
import { TeamStore } from "../team/state.svelte";
import type { ExtensionDeps } from "./index";

export function teamExtension({ app }: ExtensionDeps): GitExtension | null {
  const store = new TeamStore(app);
  return {
    id: "team",
    commitFormActions(_ctx, target): readonly ExtensionAction[] {
      const list = store.violations(target.message.get());
      if (!list || list.length === 0) return [];
      const blocks = list.filter((v) => v.level === "block").length;
      return [
        {
          id: "violations",
          label: blocks > 0 ? `Team rules: ${blocks} to fix before committing` : `Team rules: ${list.length} to look at`,
          icon: "warning",
          inline: true,
          run: () => app.showDialog({ title: "Team rules", width: 560, component: ViolationsDialog, props: { violations: list } }),
        },
      ];
    },
    gitHints(_ctx, target): readonly ExtensionHint[] {
      if (target.view !== "graph" && target.view !== "changes") return [];
      const state = store.rules();
      const hooks = state?.rules?.hooks ?? [];
      if (!state || hooks.length === 0 || state.hooks_trusted || !state.hooks_hash) return [];
      const hash = state.hooks_hash;
      return [
        {
          id: `trust-${hash}`,
          text: `.gittailor.yml names ${hooks.map((h) => h.hook).join(", ")} to run on your computer. They wait for your trust and have not run.`,
          scope: "target",
          actions: [
            {
              label: "Review hooks…",
              run: async () => {
                const done = await app.showDialog({ title: "Trust hooks from .gittailor.yml", width: 560, component: TrustDialog, props: { backend: app.backend, hash, hooks } });
                if (done === true) await app.reload();
              },
            },
          ],
        },
      ];
    },
  };
}
