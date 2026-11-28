// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand E: who commits in the active repository, as the backend last said it. Reactive, so the
// hint and the commit form action follow the active tab and every reload (a commit, a switch).

import type { Profile, ResolvedProfile } from "../commands/types";
import type { AppState } from "../state/app.svelte";

export type WhoSource = "profile" | "git-config" | "missing";

export interface Who {
  source: WhoSource;
  name?: string;
  email?: string;
  profile?: Profile;
  reason: ResolvedProfile["reason"];
}

const REASON: Record<ResolvedProfile["reason"], string> = {
  chosen: "chosen for this commit or repository",
  remote: "remote rule",
  folder: "folder rule",
  default: "default profile",
  none: "no rule matches",
};

export function reasonText(reason: ResolvedProfile["reason"]): string {
  return REASON[reason];
}

export class WhoCommits {
  who = $state<Who | null>(null);
  profiles = $state<Profile[]>([]);
  #app: AppState;
  #cleanup: () => void;
  #token = 0;

  constructor(app: AppState) {
    this.#app = app;
    this.#cleanup = $effect.root(() => {
      $effect(() => {
        void app.activeTab?.id;
        void app.reloadCount;
        void this.refresh();
      });
    });
  }

  dispose(): void {
    this.#cleanup();
  }

  /** Reads the profiles and the identity again. Late answers of an older call are dropped. */
  async refresh(): Promise<void> {
    const token = ++this.#token;
    const { backend, activeTab } = this.#app;
    if (!activeTab) {
      this.who = null;
      return;
    }
    try {
      const [list, resolved, identity] = await Promise.all([
        backend.profiles.list(),
        backend.profiles.resolve(),
        backend.git.identity(),
      ]);
      if (token !== this.#token) return;
      this.profiles = list.profiles;
      const who: Who = { source: "missing", reason: resolved.reason };
      if (identity) {
        who.name = identity.name;
        who.email = identity.email;
        who.source = resolved.profile ? "profile" : "git-config";
      }
      if (resolved.profile) who.profile = resolved.profile;
      this.who = who;
    } catch {
      if (token === this.#token) this.who = null;
    }
  }
}
