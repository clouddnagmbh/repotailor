// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand D: signature badges through the kit's extension points.
//
// - Commit details and the graph's commit menu: an inline action whose label is the badge
//   ("Valid signature", "Signed, not trusted", "Invalid signature", "Unknown key", "Not
//   signed"); it opens the details (who signed, which key, what to do).
// - The graph: a hint that sums up the signatures of the newest commits, and the view
//   "Signatures" (the newest commits, each with its badge), offered on the repository too.
//
// The kit's graph rows have no extension point for a per-row badge; the view is the graph with
// badges until the kit has one.

import type { GitExtension } from "@tailor-kit/git-ui";

import type { ExtensionDeps } from "./index";
import SignatureDetails from "./SignatureDetails.svelte";
import SignaturesView from "./SignaturesView.svelte";
import { RECENT, SignatureStore, signatureBadge } from "./signing-state.svelte";

export const SIGNATURES_VIEW = "signing/signatures";

export function signingExtension({ app, views }: ExtensionDeps): GitExtension | null {
  const store = new SignatureStore(app);
  const details = (repository: string, oid: string) =>
    void app.showDialog({ title: "Signature", component: SignatureDetails, props: { store, repository, oid }, width: 480 });
  const show = () => views.open({ kind: "extension", id: SIGNATURES_VIEW, props: { store } });

  return {
    id: "signing",
    gitActions: (_ctx, target) => {
      if (target.kind === "commit") {
        const b = signatureBadge(store.get(target.repository, target.commit));
        return [{ id: "signature", label: b.label, icon: b.icon, inline: true, run: () => details(target.repository, target.commit) }];
      }
      if (target.kind === "repository") {
        return [{ id: "signatures", label: "Show signatures", icon: "lock", run: show }];
      }
      return [];
    },
    gitViews: () => [{ id: "signatures", title: "Signatures", icon: "lock", component: SignaturesView }],
    gitHints: (_ctx, target) => {
      if (target.view !== "graph") return [];
      const recent = store.recent(target.repository);
      if (!recent || recent.length === 0) return [];
      const checks = recent.map((c) => store.get(target.repository, c.oid));
      if (checks.some((c) => c === undefined)) return [];
      const count = (s: string) => checks.filter((c) => c?.state === s).length;
      const bad = count("bad");
      const signed = checks.length - count("unsigned");
      if (signed === 0) return [];
      const n = Math.min(recent.length, RECENT);
      const text =
        bad > 0
          ? `${bad} of the newest ${n} commits ${bad === 1 ? "has a signature that does" : "have signatures that do"} not match. ${count("good")} are validly signed.`
          : `${count("good")} of the newest ${n} commits are validly signed, ${signed - count("good")} signed but not trusted or not checked.`;
      return [{ id: bad > 0 ? "bad-signatures" : "signatures", text, scope: "target", actions: [{ label: "Show signatures", run: show }] }];
    },
  };
}
