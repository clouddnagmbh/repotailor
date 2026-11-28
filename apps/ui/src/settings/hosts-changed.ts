// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The hosts page tells the Git views that the list of hosts (or a token) changed, so the pull-request
// actions follow without a restart. The extension in `extensions/hosts.ts` listens.

type Listener = () => void;
const listeners = new Set<Listener>();

export function onHostsChanged(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function notifyHostsChanged(): void {
  for (const l of listeners) l();
}
