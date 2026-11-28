// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand F, sync part (wave 8: owner strand D): "Create pull request…" on the repository and on a
// published branch (GitHub, GitLab and the hosts of wave 3; the token lives in the keychain), its
// access token, and the hint after a push. The commit form part is `sync.ts` (owner strand C).

import { openNewPull, type ExtensionAction, type ExtensionHint, type GitExtension, type GitHost } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";
import PullTokenDialog from "./PullTokenDialog.svelte";
import { registerSync } from "../sync/register";
import { pullTitle } from "../sync/model";
import { syncStoreFor } from "../sync/store.svelte";
import CompareView from "../compare/CompareView.svelte";
import { syncStateFor } from "./sync-state.svelte";

export function syncActionsExtension(deps: ExtensionDeps): GitExtension | null {
  const { app, views } = deps;
  registerSync(app, views);
  const sync = syncStoreFor(app, views);
  const state = syncStateFor(app);
  // The kit's dialog openers only use `showDialog`; the views' host is not handed to extensions.
  const dialogs = { showDialog: (d: Parameters<GitHost["showDialog"]>[0]) => app.showDialog(d) } as unknown as GitHost;

  /** The token first if there is none, then the kit's "Create pull request" dialog. */
  const createPull = async (head?: string, title?: string) => {
    try {
      const review = state.review ?? (await app.backend.review.repo());
      if (!review) {
        app.error = "The origin of this repository is on no Git host RepoTailor knows. Add it under Settings, Hosts, to open pull requests there.";
        return;
      }
      if (!(await app.backend.review.hasToken(review.host))) {
        const saved = await app.showDialog({
          title: `Token for ${review.host}`,
          width: 480,
          component: PullTokenDialog,
          props: { backend: app.backend, host: review.host, stored: false },
        });
        if (saved !== true) return;
      }
      await openNewPull(dialogs, { ...(head ? { head } : {}), ...(title ? { title } : {}) });
    } catch (e) {
      app.error = e instanceof Error ? e.message : String(e);
    }
  };

  const token = async () => {
    const review = state.review;
    if (!review) return;
    const stored = await app.backend.review.hasToken(review.host).catch(() => false);
    await app.showDialog({
      title: `Token for ${review.host}`,
      width: 480,
      component: PullTokenDialog,
      props: { backend: app.backend, host: review.host, stored },
    });
  };

  sync.createPull = (head, title) => createPull(head, title);

  return {
    id: "sync-actions",
    gitActions(_ctx, target): readonly ExtensionAction[] {
      const out: ExtensionAction[] = [];
      if (target.kind === "repository") {
        out.push({ id: "compare", label: "Compare branches…", icon: "compare", run: () => sync.openCompare() });
        if (state.review) {
          out.push(
            { id: "pull-request", label: "Create pull request…", icon: "review", run: () => createPull() },
            { id: "pull-token", label: `Access token for ${state.review.host}…`, icon: "key", run: token },
          );
        }
      } else if (target.kind === "ref") {
        const name = /^refs\/(heads|remotes)\//.test(target.ref) ? target.ref.replace(/^refs\/(heads|remotes)\//, "") : null;
        if (name) out.push({ id: "compare", label: "Compare with…", icon: "compare", run: () => sync.openCompare(undefined, name) });
        if (state.review && target.ref.startsWith("refs/heads/")) {
          const head = target.ref.slice("refs/heads/".length);
          out.push({ id: "pull-request", label: "Create pull request…", icon: "review", run: () => createPull(head, pullTitle(null, head)) });
        }
      }
      return out;
    },
    gitViews: () => [{ id: "compare", title: "Compare", icon: "compare", component: CompareView }],
    gitHints(_ctx, target): readonly ExtensionHint[] {
      const branch = state.pullBranch;
      if (target.view !== "changes" || !branch) return [];
      return [
        {
          id: `pull-request:${branch}`,
          scope: "target",
          text: `${branch} is on the server. Open a pull request for it?`,
          actions: [{ label: "Create pull request", run: () => createPull(branch, pullTitle(null, branch)) }],
        },
      ];
    },
  };
}
