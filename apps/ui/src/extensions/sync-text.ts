// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand F: the texts of the commit form helpers, without any view: the commit template as the
// message starts, and Conventional Commits (https://www.conventionalcommits.org) read from and
// written into a message.

/** The config key whose value is the text of the file `commit.template` names (rpt_app::sync). */
export const TEMPLATE_TEXT_KEY = "repotailor.commit.templatetext";

/** The template as a message starts: without Git's comment lines (`git commit` strips them; the
 *  views commit the message as typed) and without trailing blank lines. */
export function templateMessage(template: string): string {
  return template
    .replaceAll("\r\n", "\n")
    .split("\n")
    .filter((l) => !l.startsWith("#"))
    .join("\n")
    .replace(/\s+$/, "");
}

export const CONVENTIONAL_TYPES: readonly { type: string; label: string }[] = [
  { type: "feat", label: "feat: a new feature" },
  { type: "fix", label: "fix: a bug fix" },
  { type: "docs", label: "docs: documentation only" },
  { type: "style", label: "style: formatting, no code change" },
  { type: "refactor", label: "refactor: neither a fix nor a feature" },
  { type: "perf", label: "perf: faster" },
  { type: "test", label: "test: tests only" },
  { type: "build", label: "build: build system or dependencies" },
  { type: "ci", label: "ci: CI configuration" },
  { type: "chore", label: "chore: anything else" },
  { type: "revert", label: "revert: reverts a commit" },
];

export interface Conventional {
  type: string;
  scope: string;
  breaking: boolean;
  /** What breaks and how to migrate (`BREAKING CHANGE:` footer); empty: the `!` alone says it. */
  breakingNote: string;
  description: string;
  /** Everything after the subject line, as it was (without a `BREAKING CHANGE:` footer). */
  body: string;
}

const HEADER = /^([a-z]+)(?:\(([^)]*)\))?(!)?: (.*)$/;
const FOOTER = /^BREAKING[ -]CHANGE: ?(.*)$/;

/** Reads `message` as a Conventional Commit; a message that is none becomes the description. */
export function parseConventional(message: string): Conventional {
  const [subject = "", ...rest] = message.replaceAll("\r\n", "\n").split("\n");
  const m = HEADER.exec(subject);
  let breakingNote = "";
  const body = rest.filter((l) => {
    const f = FOOTER.exec(l);
    if (f) breakingNote = f[1] ?? "";
    return !f;
  });
  return {
    type: m?.[1] ?? "feat",
    scope: m?.[2] ?? "",
    breaking: Boolean(m?.[3]) || breakingNote !== "",
    breakingNote,
    description: m ? (m[4] ?? "") : subject,
    body: body.join("\n").replace(/^\n+/, "").replace(/\s+$/, ""),
  };
}

/** `type(scope)!: description`, the body, and a `BREAKING CHANGE:` footer when there is a note. */
export function formatConventional(c: Conventional): string {
  const scope = c.scope.trim();
  const subject = `${c.type}${scope ? `(${scope})` : ""}${c.breaking ? "!" : ""}: ${c.description.trim()}`;
  const parts = [subject];
  if (c.body.trim()) parts.push(c.body.trim());
  if (c.breaking && c.breakingNote.trim()) parts.push(`BREAKING CHANGE: ${c.breakingNote.trim()}`);
  return parts.join("\n\n");
}

/** What is missing before the message can be used; `null`: nothing. */
export function conventionalProblem(c: Conventional): string | null {
  if (!CONVENTIONAL_TYPES.some((t) => t.type === c.type)) return "Choose a type.";
  if (/[()\s]/.test(c.scope.trim())) return "A scope is one word, without spaces or brackets.";
  if (!c.description.trim()) return "Describe the change in a few words.";
  return null;
}
