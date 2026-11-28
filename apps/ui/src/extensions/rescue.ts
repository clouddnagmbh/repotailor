// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 2, strand F: the push hint with findings and the secret rescue wizard. A push with a secret
// in an unpublished commit is stopped by the core; this hint tells before, and the wizard removes
// the secret from the local history (backup ref, preview, undo). "Find secrets in history…" on
// the repository scans every local commit.

import type { ExtensionAction, ExtensionHint, GitExtension } from "@tailor-kit/git-ui";

import type { CommitFinding } from "../commands/types";
import { RescueState } from "../rescue/rescue-state.svelte";
import RescueDialog from "../rescue/RescueDialog.svelte";
import type { ExtensionDeps } from "./index";

export function rescueExtension(deps: ExtensionDeps): GitExtension | null {
  const { app } = deps;
  const state = new RescueState(app);

  const open = async (findings: CommitFinding[]) => {
    const done = await app.showDialog({
      title: "Remove a secret from the history",
      width: 560,
      component: RescueDialog,
      props: { backend: app.backend, findings },
    });
    if (done === true) {
      await app.reload();
    }
  };

  return {
    id: "rescue",
    gitActions(_ctx, target): readonly ExtensionAction[] {
      if (target.kind !== "repository") return [];
      return [
        {
          id: "find-secrets",
          label: "Find secrets in history…",
          icon: "key",
          run: async () => {
            try {
              const findings = await app.backend.secrets.scanHistory();
              if (findings.length === 0) {
                app.error = "No password, key or token found in the commits of this repository.";
                return;
              }
              await open(findings);
            } catch (e) {
              app.error = e instanceof Error ? e.message : String(e);
            }
          },
        },
      ];
    },
    gitHints(_ctx, target): readonly ExtensionHint[] {
      const n = state.findings.length;
      if (n === 0 || (target.view !== "changes")) return [];
      return [
        {
          id: "outgoing-secrets",
          scope: "target",
          text: `${n === 1 ? "A password, key or token is" : `${n} passwords, keys or tokens are`} in commits you have not pushed. A push would be stopped.`,
          actions: [{ label: "Review and remove…", run: () => open(state.findings) }],
        },
      ];
    },
  };
}
