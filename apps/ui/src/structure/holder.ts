// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The editors the kit renders get only `ctx` (null in RepoTailor), so the backend they call is
// handed over once by the extension.

import type { Backend } from "../commands/backend";

let current: Backend | null = null;

export function setStructureBackend(backend: Backend): void {
  current = backend;
}

export function structureBackend(): Backend {
  if (!current) throw new Error("the structure view has no backend");
  return current;
}
