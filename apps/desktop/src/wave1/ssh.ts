// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand A: `SshApi` on the Tauri commands `ssh_*` (crates/rpt-app/src/ssh.rs).

import type { SshApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function sshApi(call: Call): SshApi {
  return {
    keys: () => call("ssh_keys"),
    agent: () => call("ssh_agent"),
    generateKey: (request) => call("ssh_generate_key", { request }),
    importKey: (path) => call("ssh_import_key", { path }),
    deleteKey: (id) => call("ssh_delete_key", { id }),
    restoreKey: (id) => call("ssh_restore_key", { id }),
    setPassphrase: (id, passphrase) => call("ssh_set_passphrase", { id, passphrase }),
    forgetPassphrase: (id) => call("ssh_forget_passphrase", { id }),
    knownHosts: () => call("ssh_known_hosts"),
    removeKnownHost: (host) => call("ssh_remove_known_host", { host }),
    pendingHostKeys: () => call("ssh_pending_host_keys"),
    answerHostKey: (id, decision) => call("ssh_answer_host_key", { id, decision }),
  };
}
