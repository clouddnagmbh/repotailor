// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand E: a conflicted lockfile (`package-lock.json`, `Cargo.lock`, `yarn.lock`,
// `pnpm-lock.yaml`, `poetry.lock`, `composer.lock`, `Gemfile.lock`) is regenerated instead of merged
// by hand. In the conflict view the file gets the action "Regenerate lockfile…": the dialog shows the
// command (the default of its kind or the one `.repotailor.yml` names), runs it only after a click, and
// shows its output. One operation, undone as a whole.

import type { GitExtension } from "@tailor-kit/git-ui";

import LockfileDialog from "../lockfile/LockfileDialog.svelte";
import { fileName } from "../lockfile/model";
import type { ExtensionDeps } from "./index";

const FILES = new Set([
  "package-lock.json",
  "Cargo.lock",
  "yarn.lock",
  "pnpm-lock.yaml",
  "poetry.lock",
  "composer.lock",
  "Gemfile.lock",
]);

export function lockfileExtension({ app }: ExtensionDeps): GitExtension | null {
  return {
    id: "lockfile",
    gitActions: (_ctx, target) => {
      if (target.kind !== "conflict" || !FILES.has(fileName(target.path))) return [];
      return [
        {
          id: "regenerate",
          label: "Regenerate lockfile…",
          icon: "lock",
          inline: true,
          run: async () => {
            const done = await app.showDialog({
              title: "Regenerate lockfile",
              width: 560,
              component: LockfileDialog,
              props: { backend: app.backend, path: target.path },
            });
            if (done === true) await app.reload();
          },
        },
      ];
    },
  };
}
