// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand E: who commits. A hint at the top of the changes view and an action next to the commit
// message say as whom the next commit is made and let the user switch for this commit. The
// commit form asks for a name and email itself when there is neither a profile nor a Git
// identity (`backend.git.identity()` is `null`): nothing is guessed.

import type { ExtensionAction, ExtensionHint, GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";
import ProfilesDialog from "./ProfilesDialog.svelte";
import ProfileSwitchDialog from "./ProfileSwitchDialog.svelte";
import { reasonText, WhoCommits } from "./profiles-state.svelte";

export function profilesExtension(deps: ExtensionDeps): GitExtension | null {
  const who = new WhoCommits(deps.app);

  const switchDialog = async () => {
    await who.refresh();
    await deps.app.showDialog({
      title: "Commit as",
      width: 420,
      component: ProfileSwitchDialog,
      props: {
        backend: deps.app.backend,
        profiles: who.profiles,
        current: who.who?.profile?.id ?? null,
        changed: async () => {
          await who.refresh();
        },
      },
    });
    await who.refresh();
  };

  const manage = async () => {
    await deps.app.showDialog({
      title: "Profiles",
      width: 640,
      component: ProfilesDialog,
      props: { backend: deps.app.backend },
    });
    await who.refresh();
  };

  return {
    id: "profiles",
    gitHints(_ctx, target): readonly ExtensionHint[] {
      if (target.view !== "changes") return [];
      const w = who.who;
      if (!w) return [];
      if (w.source === "missing") {
        return [
          {
            id: "who:missing",
            scope: "target",
            text: "No name and email for commits yet. Add a profile, or enter them when you commit.",
            actions: [{ label: "Manage profiles", run: manage }],
          },
        ];
      }
      const from = w.profile ? `profile ${w.profile.name}, ${reasonText(w.reason)}` : "Git configuration";
      return [
        {
          id: `who:${w.profile?.id ?? "git-config"}:${w.email}`,
          scope: "target",
          text: `Commits as ${w.name} <${w.email}> (${from}).`,
          actions: [
            { label: "Change for this commit", run: switchDialog },
            { label: "Manage profiles", run: manage },
          ],
        },
      ];
    },
    commitFormActions(): readonly ExtensionAction[] {
      const w = who.who;
      if (!w) return [];
      return [
        {
          id: "who-commits",
          label: w.source === "missing" ? "Commit as: not set" : `Commit as ${w.name}`,
          icon: "user",
          inline: true,
          run: switchDialog,
        },
      ];
    },
  };
}
