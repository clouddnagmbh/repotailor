// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The mock's staging (wave 1, strand B). The kit's mock Git already stages, unstages and commits
// the index in memory; what it cannot do is bring discarded lines back, because its discard keeps
// the result outside the working tree. So the mock replaces `discardPatch` with one that really
// writes the working file and keeps the file as it was (the backup point of the Rust side), and
// adds `restoreDiscard`. Same rules as `gt_app::staging`: a stale choice is refused, a discard of a
// file that is not tracked is refused, nothing else changes.

import type { MockGit } from "@tailor-kit/git-ui/mock";
import { applyLineSelection, chosenLines } from "@tailor-kit/git-ui/line-selection";

import { BackendError } from "../backend";
import type { StagingGit } from "../../staging/api";

export type MockGitWithStaging = MockGit & StagingGit;

const noSlash = (p: string) => p.replace(/^\//, "");

export function withMockStaging(git: MockGit): MockGitWithStaging {
  /** The file as it was before each discard, newest last (the backup refs of the Rust side). */
  const backups: { path: string; text: string }[] = [];
  const extra = git as MockGitWithStaging;

  extra.discardPatch = async (patch) => {
    if (patch.side !== "unstaged") throw new BackendError("git", "This change works on the other side of the file.");
    const d = await git.indexDiff(patch.path, "unstaged");
    if (d.old !== patch.old || d.new !== patch.new) {
      throw new BackendError("git", `${patch.path} changed since you chose these lines: reload it and choose again.`);
    }
    if (d.diff.binary) throw new BackendError("git", `${patch.path} is not a text file: choose it as a whole.`);
    if (d.old === "") throw new BackendError("git", `${patch.path} is not tracked yet: there is nothing to go back to.`);
    const chosen = chosenLines(d.diff, patch.hunks);
    if (chosen.size === 0) return;
    const work = (await git.blob(null, patch.path)).text ?? "";
    const next = applyLineSelection(await indexTextOf(git, patch.path), work, d.diff, chosen, true);
    backups.push({ path: noSlash(patch.path), text: work });
    git.writeWork(noSlash(patch.path), next);
  };

  extra.restoreDiscard = async (path) => {
    const at = backups.map((b) => b.path).lastIndexOf(noSlash(path));
    if (at < 0) throw new BackendError("not-found", `There is no saved copy of discarded lines in ${noSlash(path)}.`);
    const [backup] = backups.splice(at, 1);
    git.writeWork(backup!.path, backup!.text);
  };

  return extra;
}

/** The text the index holds for `path`: `HEAD`'s text with the staged diff applied (the mock only
 *  exposes the index as ids and diffs). */
async function indexTextOf(git: MockGit, path: string): Promise<string> {
  const head = await git.blob("HEAD", path).then((b) => b.text ?? "", () => "");
  return rebuild(head, (await git.indexDiff(path, "staged")).diff);
}

function rebuild(head: string, diff: { hunks: { old_start: number; old_lines: number; lines: { kind: string; text: string }[] }[] }): string {
  const lines = head.match(/[^\n]*\n|[^\n]+$/g) ?? [];
  const out: string[] = [];
  let at = 0;
  for (const h of diff.hunks) {
    const start = h.old_lines === 0 ? h.old_start : h.old_start - 1;
    while (at < start) out.push(lines[at++]!);
    for (const l of h.lines) {
      if (l.kind === "context") out.push(lines[at++]!);
      else if (l.kind === "removed") at++;
      else out.push(`${l.text}\n`);
    }
  }
  while (at < lines.length) out.push(lines[at++]!);
  return out.join("");
}
