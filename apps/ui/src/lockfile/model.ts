// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Pure helpers of the lockfile dialog.

import type { RegeneratePlan } from "../commands/types";

/** A command as a person would type it: words with blanks or quotes in quotes. */
export function commandLine(command: readonly string[]): string {
  return command.map((w) => (w === "" || /[\s"'\\$`|&;<>()*?~{}]/.test(w) ? `"${w.replace(/(["\\$`])/g, "\\$1")}"` : w)).join(" ");
}

/** The plan of a conflicted file, when it is one of the lockfiles. */
export function planFor(plans: readonly RegeneratePlan[], path: string): RegeneratePlan | undefined {
  const norm = `/${path.replace(/^\/+/, "")}`;
  return plans.find((p) => p.path === norm);
}

/** The name of the file for the action's label (`package-lock.json`). */
export function fileName(path: string): string {
  return path.slice(path.lastIndexOf("/") + 1);
}
