// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The lesson texts are plain words with `code` in backticks. This cuts a text into runs so the
// view can show the code in a code style without any HTML from the text.

export interface Run {
  code: boolean;
  text: string;
}

export function runs(text: string): Run[] {
  const out: Run[] = [];
  text.split("`").forEach((part, i) => {
    if (part !== "") out.push({ code: i % 2 === 1, text: part });
  });
  return out;
}
