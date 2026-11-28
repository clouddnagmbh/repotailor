// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `TeamRulesApi` (wave 4, strand D): `.repotailor.yml` of the mock repository. The harness
// picks the file with `?team=` (`demo`: rules with a warning and hooks waiting for trust, `broken`:
// a file with an error, default: no file). The checks repeat the ones of `rpt_app::team` for the
// commit rules (type, subject length, issue, sign-off), so the commit form shows the same words.

import { BackendError, type TeamRulesApi } from "../backend";
import type { Operation, OperationResult, RuleViolation, TeamRules, TeamRulesState } from "../types";

const DEFAULT_TYPES = ["build", "chore", "ci", "docs", "feat", "fix", "perf", "refactor", "revert", "style", "test"];

const DEMO: TeamRules = {
  version: 1,
  protected: { branches: ["main", "release/*"], direct_commits: "warn" },
  commits: { convention: "conventional", level: "block", types: ["feat", "fix", "docs"], subject_max: 50, signoff: false, signed: false },
  branches: { pattern: "(feature|fix|release)/[a-z0-9._-]+", level: "warn" },
  templates: {},
  hooks: [{ hook: "pre-commit", run: ["npm run lint"] }],
  ai: { enabled: true },
};

function mode(): string | null {
  try {
    return typeof location === "undefined" ? null : new URLSearchParams(location.search).get("team");
  } catch {
    return null;
  }
}

function hashOf(rules: TeamRules): string | undefined {
  const hooks = rules.hooks ?? [];
  return hooks.length === 0 ? undefined : `mock-${hooks.map((h) => `${h.hook}:${h.run.join("&")}`).join("|")}`;
}

function conventional(subject: string): { kind: string; scope?: string } | null {
  const m = /^([A-Za-z]+)(?:\(([^()]+)\))?!?: \S/.exec(subject);
  return m ? { kind: m[1]!, scope: m[2] } : null;
}

export function violationsOf(rules: TeamRules, message: string): RuleViolation[] {
  const c = rules.commits;
  if (c.level === "off") return [];
  const out: RuleViolation[] = [];
  const add = (rule: string, text: string) => out.push({ rule, level: c.level, message: `${text} (.repotailor.yml, ${rule})` });
  const subject = (message.split("\n")[0] ?? "").trimEnd();
  if (c.convention === "conventional" && !/^(Merge |Revert "|fixup! |squash! |amend! )/.test(subject)) {
    const parsed = conventional(subject);
    if (!parsed) add("commits.convention", "The subject must look like `type(scope): description`, as Conventional Commits asks");
    else {
      const allowed = c.types && c.types.length > 0 ? c.types : DEFAULT_TYPES;
      if (!allowed.includes(parsed.kind)) add("commits.types", `The type "${parsed.kind}" is not allowed; use one of ${allowed.join(", ")}`);
      if (parsed.scope && c.scopes && c.scopes.length > 0 && !c.scopes.includes(parsed.scope)) {
        add("commits.scopes", `The scope "${parsed.scope}" is not allowed; use one of ${c.scopes.join(", ")}`);
      }
    }
  }
  if (c.subject_max !== undefined && [...subject].length > c.subject_max) {
    add("commits.subject_max", `The subject has ${[...subject].length} characters; at most ${c.subject_max} are allowed`);
  }
  if (c.issue && !new RegExp(c.issue).test(message)) add("commits.issue", `The message must mention an issue (pattern ${c.issue})`);
  if (c.signoff && !/^Signed-off-by: .+<.+>\s*$/m.test(message)) add("commits.signoff", "The message needs a `Signed-off-by: Name <email>` line");
  return out;
}

export class MockTeam implements TeamRulesApi {
  #state: TeamRulesState;
  #trusted: string | null = null;
  #seq = 0;

  constructor() {
    const m = mode();
    if (m === "demo") this.#state = { found: true, rules: DEMO, problems: [{ line: 14, severity: "warning", message: "unknown key `commits.colour`; ignored" }], hooks_hash: hashOf(DEMO), hooks_trusted: false };
    else if (m === "broken") this.#state = { found: true, problems: [{ line: 7, severity: "error", message: "`commits.level` must be off, warn or block" }], hooks_trusted: false };
    else this.#state = { found: false, hooks_trusted: false };
  }

  #now(): TeamRulesState {
    const s = this.#state;
    return { ...s, hooks_trusted: !!s.hooks_hash && s.hooks_hash === this.#trusted };
  }

  async rules(): Promise<TeamRulesState> {
    return this.#now();
  }

  async checkCommit(message: string): Promise<RuleViolation[]> {
    const s = this.#state;
    if (s.found && !s.rules) {
      return (s.problems ?? [])
        .filter((p) => p.severity === "error")
        .map((p) => ({ rule: ".repotailor.yml", level: "warn" as const, message: `.repotailor.yml line ${p.line}: ${p.message}; its rules do not apply` }));
    }
    return s.rules ? violationsOf(s.rules, message) : [];
  }

  async trustHooks(hash: string): Promise<TeamRulesState> {
    if (hash === "") this.#trusted = null;
    else if (hash === this.#state.hooks_hash) this.#trusted = hash;
    else throw new BackendError("invalid", ".repotailor.yml changed since you looked at its hooks; read them again before trusting them");
    return this.#now();
  }

  async init(rules: TeamRules): Promise<OperationResult> {
    if (this.#state.found) throw new BackendError("invalid", ".repotailor.yml exists; edit it in your editor (RepoTailor never rewrites it)");
    this.#state = { found: true, rules, problems: [], hooks_hash: hashOf(rules), hooks_trusted: false };
    const n = ++this.#seq;
    const time = Math.floor(Date.now() / 1000);
    const operation: Operation = {
      id: `${time}-team-${n}`,
      action: "team-init",
      summary: "Create .repotailor.yml",
      time,
      source: "app",
      worktree: "main",
      refs: [],
      files: ["/.repotailor.yml"],
      snapshot: `refs/repotailor/snapshots/main/${time}-${n}`,
      undoable: true,
      interrupted: false,
    };
    return { message: "Created .repotailor.yml", operation, reload: true };
  }
}
