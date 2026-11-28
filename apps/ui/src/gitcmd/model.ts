// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 4, strand A: what the "Paste Git command" dialog derives from a parse (no backend calls).

import type { GitView } from "@tailor-kit/git-ui";

import type { CommandStep, CommandView, ParsedCommand } from "../commands/types";

/** The line as it was understood (quoted again where `sh` needs quotes). */
export function line(argv: string[]): string {
  return argv.map((w) => (/^[A-Za-z0-9_./:=@%+,^~{}-]+$/.test(w) ? w : `'${w.replace(/'/g, "'\\''")}'`)).join(" ");
}

/** A step that changes the repository (one operation each). */
export function writes(step: CommandStep | undefined): boolean {
  return step !== undefined && step.step !== "view" && step.step !== "clone";
}

/** Index-only steps have no kit plan; their undo is their own (stage ↔ unstage). */
export function indexOnly(step: CommandStep | undefined): boolean {
  return step?.step === "stage" || step?.step === "unstage" || step?.step === "untrack";
}

/** The Git view a read command opens. */
export function viewOf(v: CommandView): GitView {
  switch (v.view) {
    case "graph":
      return v.rev ? { kind: "graph", select: v.rev } : { kind: "graph" };
    case "changes":
      return { kind: "changes" };
    case "commit":
      return { kind: "graph", select: v.rev };
    case "diff":
      if (v.path) return { kind: "file-history", path: v.path };
      return { kind: "graph", select: v.to ?? v.from };
    case "blame":
      return v.rev ? { kind: "blame", path: v.path, rev: v.rev } : { kind: "blame", path: v.path };
    case "rebase-editor":
      return { kind: "extension", id: "rebase/editor", props: { request: { onto: v.onto } } };
  }
}

/** What the badge of a command says. */
export function kindLabel(c: ParsedCommand): string {
  switch (c.kind) {
    case "read":
      return "Shows";
    case "write":
      return c.exact ? "Changes" : "Changes (differs from Git)";
    case "unsupported":
      return "Not run here";
    case "not-git":
      return "Not Git";
  }
}

/** Text for the palette: a line that starts with `git `. */
export function isGitLine(text: string): boolean {
  return /^\s*(\$\s+)?git\s+\S/.test(text);
}
