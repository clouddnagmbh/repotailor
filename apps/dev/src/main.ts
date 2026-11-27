// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The UI on the mock backend. URL parameters set up a scenario for Playwright:
//   ?open=<n>         the first n mock repositories are open at start (the last one active)
//   ?picks=<a>,<b>    answers of the folder picker in order; "-" is a cancelled picker
//   ?readme=multi     README.md of the mock repository has several changed lines (staging tests)
//   ?graph=<n>        the kit's synthetic history of n commits behind every repository (the
//                     graph budgets, e2e-perf/); read by @tailor-kit/git-ui/mock, no code here
//   ?summary=<n>:<ahead>:<behind>:<changes>   the tab summary of the n-th mock repository (1-based)
//   ?fetchIssue=<n>   the last background fetch of the n-th mock repository failed
//   ?settingsPages=none   the settings view without any page

import { startApp } from "@gittailor/ui";
import { MOCK_REPOSITORIES, MockBackend, type MockOptions } from "@gittailor/ui/mock";
import { overrideSettingsPages } from "@gittailor/ui/settings";

const params = new URLSearchParams(location.search);
const options: MockOptions = {};
const open = Number(params.get("open") ?? 0);
if (open > 0) {
  const tabs = MOCK_REPOSITORIES.slice(0, open).map((t) => ({ ...t }));
  options.initial = { tabs, active: tabs.at(-1)?.id ?? null };
}
const picks = params.get("picks");
if (picks !== null) options.picks = picks.split(",").map((p) => (p === "-" ? null : p));

const summary = params.get("summary")?.split(":").map(Number);
if (summary && summary.length === 4) {
  const [n, ahead, behind, changes] = summary as [number, number, number, number];
  const repo = MOCK_REPOSITORIES[n - 1];
  if (repo) options.summaries = { [repo.id]: { ahead, behind, changes } };
}
const issue = Number(params.get("fetchIssue") ?? 0);
const issueRepo = MOCK_REPOSITORIES[issue - 1];
if (issueRepo) options.fetchIssues = [issueRepo.id];
if (params.get("settingsPages") === "none") overrideSettingsPages([]);

const backend = new MockBackend(options);
if (params.get("readme") === "multi") {
  backend.git.writeWork("README.md", "# Demo, changed\n\nA small project with a longer description.\nA fourth line.\n(edited here)\n");
}

startApp(document.getElementById("app")!, backend);
