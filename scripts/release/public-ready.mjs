// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// H-9: is the repository ready to become public? Runs the checks that decide it:
//   - gitleaks over the whole history (all refs)
//   - docs/KONZEPT.md and docs/IMPLEMENTIERUNG.md never in the history of any ref
//   - every source file has its licence header
//   - README.md, LICENSE, NOTICE, TRADEMARKS.md, CONTRIBUTING.md exist and the README is not a status note of the early days
// Prints, but does not fail on, tracked files that mention the private repositories (the owner decides).
//
// Usage: node scripts/release/public-ready.mjs [--skip-gitleaks]

import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

import { ROOT, parseArgs, runner } from "./lib.mjs";

export const REQUIRED_FILES = ["README.md", "LICENSE", "NOTICE", "TRADEMARKS.md", "CONTRIBUTING.md"];
export const PRIVATE_DOCS = ["docs/KONZEPT.md", "docs/IMPLEMENTIERUNG.md"];

/** Problems of the README for a public repository. */
export function readmeProblems(text) {
  const problems = [];
  if (/early development|nothing is released yet|wave \d/i.test(text)) problems.push("README.md still describes the early development");
  if (!/Apache/i.test(text)) problems.push("README.md does not name the licence");
  if (!/download|install/i.test(text)) problems.push("README.md has no installation or download section");
  return problems;
}

function main() {
  const args = parseArgs(process.argv.slice(2), { "skip-gitleaks": "flag" });
  const problems = [];
  const git = (...a) => runner({ cwd: ROOT })("git", a, { capture: true, quiet: true, always: true }).stdout.trim();

  for (const f of REQUIRED_FILES) if (!existsSync(join(ROOT, f))) problems.push(`missing: ${f}`);
  if (existsSync(join(ROOT, "README.md"))) problems.push(...readmeProblems(readFileSync(join(ROOT, "README.md"), "utf8")));

  const hist = git("log", "--all", "--oneline", "--", ...PRIVATE_DOCS);
  console.log(`history of ${PRIVATE_DOCS.join(", ")}: ${hist === "" ? "empty" : "NOT EMPTY"}`);
  if (hist !== "") problems.push(`private documents are in the history:\n${hist}`);
  const tracked = git("ls-files", "--", ...PRIVATE_DOCS);
  if (tracked !== "") problems.push(`private documents are tracked: ${tracked}`);

  const run = runner({ cwd: ROOT });
  if (!args["skip-gitleaks"]) {
    const r = run("gitleaks", ["git", "--no-banner", "--redact", "--config", ".gitleaks.toml", "--log-opts=--all", "."], { allowFail: true });
    if (r.status !== 0) problems.push("gitleaks found something in the history");
  }
  const headers = run("node", ["scripts/check-license-headers.mjs"], { allowFail: true });
  if (headers.status !== 0) problems.push("licence headers are missing");

  const mentions = git("grep", "-l", "-E", "requesttailor-pro|repotailor-pro", "--", ".", ":(exclude)scripts/release/public-ready.mjs");
  if (mentions !== "") console.log(`\nnote: tracked files that name a private repository (decide before going public):\n${mentions}`);

  if (problems.length > 0) {
    console.error(`\nnot ready for the public:\n- ${problems.join("\n- ")}`);
    process.exit(1);
  }
  console.log("\nready: nothing in the checks stands in the way of making the repository public");
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    main();
  } catch (e) {
    console.error(`public-ready: ${e.message}`);
    process.exit(1);
  }
}
