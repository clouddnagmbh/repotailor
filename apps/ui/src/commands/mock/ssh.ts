// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `SshApi` (wave 1, strand A): an empty `~/.ssh` and an agent without keys. Writes are
// refused until the strand fills this in.

import { BackendError, type SshApi } from "../backend";

const refuse = (what: string) => (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", `${what} is not available yet (wave 1, strand A)`));

export class MockSsh implements SshApi {
  keys: SshApi["keys"] = async () => [];
  agent: SshApi["agent"] = async () => ({ source: "none", fingerprints: [] });
  generateKey: SshApi["generateKey"] = refuse("ssh_generate_key");
  importKey: SshApi["importKey"] = refuse("ssh_import_key");
  deleteKey: SshApi["deleteKey"] = refuse("ssh_delete_key");
  restoreKey: SshApi["restoreKey"] = refuse("ssh_restore_key");
  setPassphrase: SshApi["setPassphrase"] = refuse("ssh_set_passphrase");
  forgetPassphrase: SshApi["forgetPassphrase"] = refuse("ssh_forget_passphrase");
  knownHosts: SshApi["knownHosts"] = async () => [];
  removeKnownHost: SshApi["removeKnownHost"] = refuse("ssh_remove_known_host");
  pendingHostKeys: SshApi["pendingHostKeys"] = async () => [];
  answerHostKey: SshApi["answerHostKey"] = refuse("ssh_answer_host_key");
}
