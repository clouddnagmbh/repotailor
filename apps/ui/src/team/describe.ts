// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The rules of a `.repotailor.yml` in plain words, one line each, for the settings page.

import type { RuleLevel, TeamRules } from "../commands/types";

export interface RuleLine {
  key: string;
  title: string;
  text: string;
}

const LEVEL: Record<RuleLevel, string> = { off: "off", warn: "warns", block: "blocks" };

export function describe(rules: TeamRules): RuleLine[] {
  const out: RuleLine[] = [];
  if (rules.protected.branches.length > 0) {
    out.push({
      key: "protected",
      title: "Protected branches",
      text: `${rules.protected.branches.join(", ")}. No force push, no rewriting published commits; a direct commit ${LEVEL[rules.protected.direct_commits]}.`,
    });
  }
  const c = rules.commits;
  if (c.level !== "off") {
    const parts: string[] = [];
    if (c.convention === "conventional") {
      parts.push(`Conventional Commits${c.types && c.types.length > 0 ? ` (types: ${c.types.join(", ")})` : ""}`);
    }
    if (c.scopes && c.scopes.length > 0) parts.push(`scopes: ${c.scopes.join(", ")}`);
    if (c.subject_max !== undefined) parts.push(`subject at most ${c.subject_max} characters`);
    if (c.issue) parts.push(`an issue like ${c.issue}`);
    if (c.signoff) parts.push("a Signed-off-by line");
    if (c.signed) parts.push("a signature");
    if (parts.length > 0) out.push({ key: "commits", title: "Commits", text: `${parts.join("; ")}. A break ${LEVEL[c.level]}.` });
  }
  if (rules.branches.pattern && rules.branches.level !== "off") {
    out.push({ key: "branches", title: "Branch names", text: `Must match ${rules.branches.pattern}. A break ${LEVEL[rules.branches.level]}.` });
  }
  if (rules.templates.commit) out.push({ key: "template-commit", title: "Commit template", text: rules.templates.commit });
  if (rules.templates.pull_request) out.push({ key: "template-pr", title: "Pull request template", text: rules.templates.pull_request });
  if (!rules.ai.enabled) out.push({ key: "ai", title: "AI", text: "Off for this repository." });
  return out;
}
