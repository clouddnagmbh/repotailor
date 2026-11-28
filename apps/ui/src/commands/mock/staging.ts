// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock's staging (wave 1, strand B). The kit's mock Git already stages, unstages and commits
// the index in memory; what it cannot do is bring discarded lines back, because its discard keeps
// the result outside the working tree. So the mock replaces `discardPatch` with one that really
// writes the working file and keeps the file as it was (the backup point of the Rust side), and
// adds `restoreDiscard`. Same rules as `rpt_app::staging`: a stale choice is refused, a discard of a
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

  // The kit's mock never says which files are staged; the changes view groups by it.
  const workingCopy = git.workingCopy.bind(git);
  extra.workingCopy = async () => {
    const copy = await workingCopy();
    const files = await Promise.all(
      copy.files.map(async (f) => {
        if (f.state === "conflicted") return f;
        const staged = await git.indexDiff(`/${noSlash(f.path)}`, "staged").catch(() => null);
        if (!staged || (staged.diff.hunks.length === 0 && !staged.diff.binary)) return f;
        const unstaged = await git.indexDiff(`/${noSlash(f.path)}`, "unstaged").catch(() => null);
        const left = unstaged ? unstaged.diff.hunks.length > 0 : false;
        return { ...f, staged: f.state === "untracked" ? ("added" as const) : f.state === "deleted" ? ("deleted" as const) : ("modified" as const), unstaged: left };
      }),
    );
    return { ...copy, files };
  };

  // The kit's mock commits whole files of the model and refuses a file staged in part. The changes
  // view commits chosen lines through the index, so the mock commits what the index holds and
  // leaves the rest of the file as a change, like Git.
  extra.commitStaged = async (commit) => {
    const status = await git.status();
    const picked: { path: string; work: string | null; index: string }[] = [];
    for (const f of status.files) {
      const path = `/${f.path}`;
      const staged = await git.indexDiff(path, "staged");
      if (staged.diff.hunks.length === 0 && !staged.diff.binary) continue;
      const work = await git.blob(null, path).then((b) => b.text ?? null, () => null);
      picked.push({ path: f.path, work, index: staged.diff.binary ? (work ?? "") : await indexTextOf(git, path) });
    }
    if (picked.length === 0) throw new BackendError("git", "Nothing is staged.");
    for (const p of picked) if (p.work !== null && p.work !== p.index) git.writeWork(p.path, p.index);
    try {
      const done = await git.commit(commit.message, picked.map((p) => p.path));
      await git.unstage(picked.map((p) => `/${p.path}`));
      return done;
    } finally {
      for (const p of picked) if (p.work !== null && p.work !== p.index) git.writeWork(p.path, p.work);
    }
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
