// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand A: SSH in the Git views. The host-key question is mounted once next to the app (it
// polls `backend.ssh.pendingHostKeys`, so a fetch, clone or push waiting for an answer is asked
// about). Keys, agent and known hosts are the SSH page of the settings view (`settings/ssh.ts`).

import type { GitExtension } from "@tailor-kit/git-ui";
import { mount } from "svelte";

import HostKeyPrompt from "../settings/ssh.host-key.svelte";
import type { ExtensionDeps } from "./index";

/** The backends whose host-key question is already mounted (one per app). */
const mounted = new WeakSet<object>();

export function sshExtension({ app }: ExtensionDeps): GitExtension | null {
  if (typeof document !== "undefined" && !mounted.has(app.backend)) {
    mounted.add(app.backend);
    mount(HostKeyPrompt, { target: document.body, props: { ssh: app.backend.ssh } });
  }
  return { id: "ssh" };
}
