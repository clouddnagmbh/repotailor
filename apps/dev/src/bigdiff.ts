// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// `?bigdiff=<MB>`: README.md becomes a text file of about that many megabytes in the repository
// and in the working tree, with an edit every few hundred lines, so the diff view has a 10 MB
// diff to show (the `large_diff_frame` measurement, and looking at it by hand).

import type { MockBackend } from "@repotailor/ui/mock";

const LINE = "row 000000: the quick brown fox jumps over the lazy dog 0123456789";

export function bigText(megabytes: number, edited: boolean): string {
  const lines = Math.ceil((megabytes * 1024 * 1024) / (LINE.length + 1));
  const out: string[] = [];
  for (let i = 0; i < lines; i++) {
    out.push(edited && i % 8 === 3 ? `row ${i}: edited line, ${"x".repeat(i % 37)}` : `row ${i}${LINE.slice(10)}`);
  }
  return `${out.join("\n")}\n`;
}

export function installBigDiff(backend: MockBackend, megabytes: number): void {
  const git = backend.git;
  const original = git.blob.bind(git);
  const texts = { old: bigText(megabytes, false), next: bigText(megabytes, true) };
  git.blob = async (rev, path) => {
    const blob = await original(rev, path);
    if (path !== "/README.md" || blob.binary) return blob;
    const text = rev === null ? texts.next : texts.old;
    return { ...blob, text, size: text.length, truncated: false };
  };
}
