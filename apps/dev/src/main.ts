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
//   ?bigdiff=<MB>    README.md as a text file of that size with edits (the 10 MB diff of `large_diff_frame`)
//   ?plugins=broken  every structure diff falls back to the line diff (a failing plugin)
//   ?scenario=<name>  the state of the mock repository (`MockGit.scenario`, default `showcase`)
//   ?identity=1       a name and email for commits are set (as if the Git configuration had them)
//   ?template=1       `commit.template` names a template (strand F)
//   ?lockfile=conflict|fail  a local and a remote commit change package-lock.json, so the next pull
//                           stops on it; `fail`: the regeneration command fails (the file stays)
//   ?incoming=conflict  a local commit and a commit on origin change the same line of README.md
//   ?secrets=1|published  a secret in unpublished commits (the rescue wizard) or in published ones (refused)
//   ?token=1          (with review=github) the mock token is stored, pull requests list (wave 8)
//   ?review=github    origin's host is a GitHub the review part knows (pull requests)
//   ?parked=1         changes are parked on two branches, one of them deleted (strand E)
//   ?outside=1        `window.gtCommitOutside()` commits as `git` on the command line would (no
//                     operation of GitTailor), so the last operation is stale (strand B)
//   ?hooks=demo|hang  hook runs: two finished ones, or a pre-commit that runs until it is stopped (strand F)
//   ?recovery=1       the last run did not finish an operation (the time machine's question, strand A)
//   ?ai=configured|off  a provider is set up (its first-use preview still to confirm), or set up but off for this repository (wave 4, strand E)
//   ?features=a,b    the feature ids the mock switch answers `true` for (wave 5)
//   ?addons=demo     installs the demo add-on of this harness (src/demo-addon.ts): an action in the changes, a
//                     settings page, a panel and a rebase plan source (wave 5); never part of the app
//   ?localbranches=a,b  local branches at the current commit (wave 8: something to go back from)
//   ?syncbig=<n>      the checked-out branch is n commits ahead and n behind (the `sync_popover` measurement, wave 8)
//   ?syncfail=1       the next fetch fails ("Network is unreachable"), the cluster shows a warning (wave 8)
//   ?commands=<n>    n made-up palette commands from an add-on (the `palette_open` measurement uses 500)
//   ?branches=<a,b>   the branch switcher's data (wave 8, strand B): `clean` commits the working changes (so a
//                     switch is not blocked, the kit's mock knows nothing of parking), `remote` adds remote
//                     branches without a local one (feature/search, feature/payments), `parked` parks three
//                     files on feature/auth, `<n>` adds n made-up branches (the `branch_switcher` budget)
//   ?rewritten=1      feature/login was pushed and then rewritten here: a normal push is refused (wave 3, strand B)

import { mount } from "svelte";
import { BackendError, startApp, type AppAddons } from "@gittailor/ui";
import ToolbarShim from "./ToolbarShim.svelte";
import { installBigDiff } from "./bigdiff";
import { demoAddon } from "./demo-addon";
import { MOCK_GIT_CONFIG, MOCK_REMOTE_HOST, MOCK_REPOSITORIES, MOCK_REVIEW_TOKEN, MockBackend, MockBranches, type MockOptions } from "@gittailor/ui/mock";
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
if (params.get("plugins") === "broken") options.plugins = "broken";
const scenario = params.get("scenario");
if (scenario) options.scenario = scenario as NonNullable<MockOptions["scenario"]>;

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

const features = params.get("features");
if (features) options.features = features.split(",").filter((f) => f !== "");

const backend = new MockBackend(options);
if (params.get("syncfail") === "1") {
  const apply = backend.git.apply.bind(backend.git);
  backend.git.apply = async (action) => {
    if (action.action === "fetch") throw new BackendError("git", "Network is unreachable");
    return apply(action);
  };
}
// The mock backend itself, for tests that set a state up before the task they count.
(window as unknown as { gtMock: MockBackend }).gtMock = backend;
const bigdiff = Number(params.get("bigdiff") ?? 0);
if (bigdiff > 0) installBigDiff(backend, bigdiff);
if (params.get("readme") === "multi") {
  backend.git.writeWork("README.md", "# Demo, changed\n\nA small project with a longer description.\nA fourth line.\n(edited here)\n");
}
if (params.get("template") === "1") {
  MOCK_GIT_CONFIG.set("gittailor.commit.templatetext", "Subject in a few words\n\n# Why is this change needed?\nWhy:\n");
}
if (params.get("recovery") === "1") backend.timeMachine.seedRecovery();
const syncbig = Number(params.get("syncbig") ?? 0);
if (syncbig > 0) backend.syncOverview.big = syncbig;
if (params.get("rewritten") === "1") backend.lease.seedRewritten();
const ai = params.get("ai");
if (ai === "configured" || ai === "off") backend.ai.seed(ai);
// Wave 8, strand F: how many AI calls the mock really received (a call without "Send" never counts).
(window as unknown as { gtAiCalls: () => number }).gtAiCalls = () => backend.ai.calls.length;
const hooks = params.get("hooks");
if (hooks === "demo" || hooks === "hang") backend.hooks.seed(hooks);
if (params.get("submodules") === "1") {
  const repo = options.initial?.tabs.at(-1);
  if (repo) backend.submodules.seed(repo.id, repo.location);
}
if (params.get("parked") === "1") {
  const parked = (branch: string, files: string[], time: number) => ({
    branch,
    worktree: "main",
    reference: `refs/gittailor/parked/main/${branch.replaceAll("/", "%2F")}`,
    commit: "c0ffee".repeat(6) + "c0ff",
    base: "bad0ff".repeat(6) + "bad0",
    time,
    files,
    orphaned: false,
  });
  backend.parking.seed([
    parked("feature/login", ["/src/login.ts", "/src/session.ts"], 1_790_000_000),
    parked("old-experiment", ["/notes.md"], 1_780_000_000),
  ]);
  backend.parking.branchesExist(["main", "feature/login"]);
}
async function prepare(): Promise<void> {
  for (const what of (params.get("branches") ?? "").split(",").filter((w) => w !== "")) {
    if (what === "clean") {
      await backend.git.setIdentity({ name: "Ada Lovelace", email: "ada@example.org" });
      const status = await backend.git.status();
      await backend.git.commit("Save work", status.files.map((f) => f.path));
    } else if (what === "remote") {
      backend.git.remoteCommit({ "search.md": "Search\n" }, "Add the search page", "feature/search");
      backend.git.remoteCommit({ "payments.md": "Payments\n" }, "Add payments", "feature/payments");
      await backend.git.apply({ action: "fetch" });
    } else if (what === "parked") {
      const files = ["/src/auth.ts", "/src/session.ts", "/README.md"];
      backend.parking.seed([{ branch: "feature/auth", worktree: "main", reference: "refs/gittailor/parked/main/feature%2Fauth", commit: "c0ffee".repeat(6) + "c0ff", base: "bad0ff".repeat(6) + "bad0", time: 1_790_000_000, files, orphaned: false }]);
    } else if (/^\d+$/.test(what)) {
      backend.branches.seed(MockBranches.synthetic(Number(what), Math.floor(Date.now() / 1000)));
    }
  }
  const secrets = params.get("secrets");
  if (secrets === "1" || secrets === "published") backend.secrets.seed(secrets === "1" ? "outgoing" : "published");
  for (const name of params.get("localbranches")?.split(",").filter(Boolean) ?? []) await backend.git.createBranch(name, false);
  if (params.get("identity") === "1") await backend.git.setIdentity({ name: "Ada Lovelace", email: "ada@example.org" });
  if (params.get("review") === "github") {
    await backend.review.setHosts([{ host: MOCK_REMOTE_HOST, kind: "github", api: `https://${MOCK_REMOTE_HOST}/api/v3` }]);
  }
  // Wave 8: `?token=1` stores the mock token for that host, so its open pull requests list.
  if (params.get("review") === "github" && params.get("token") === "1") await backend.review.setToken(MOCK_REMOTE_HOST, MOCK_REVIEW_TOKEN);
  if (params.get("incoming") === "conflict") {
    const readme = await backend.git.show("HEAD", "README.md");
    backend.git.localCommit({ "README.md": `${readme}Ours.\n` }, "Our line", "Ada Lovelace");
    backend.git.remoteCommit({ "README.md": `${readme}Theirs.\n` }, "Their line");
  }
  const lockfile = params.get("lockfile");
  if (lockfile === "conflict" || lockfile === "fail") {
    backend.git.localCommit({ "package-lock.json": '{\n  "name": "demo",\n  "packages": { "a": "1.0.0" }\n}\n' }, "Lock a", "Ada Lovelace");
    backend.git.remoteCommit({ "package-lock.json": '{\n  "name": "demo",\n  "packages": { "b": "2.0.0" }\n}\n' }, "Lock b");
    if (lockfile === "fail") backend.lockfile.fail = "npm error code E404\nnpm error 404 Not Found - GET https://registry.npmjs.org/b";
  }
}
// Wave 7, strand D: a link that arrives before the window listens (`?link=<url>`), and later ones.
const link = params.get("link");
if (link) backend.open.receive(link);
(window as unknown as { gtOpenLink: (url: string) => void }).gtOpenLink = (url) => backend.open.receive(url);
if (params.get("outside") === "1") {
  (window as unknown as { gtCommitOutside: () => Promise<void> }).gtCommitOutside = () =>
    backend.undo.outside(() => void backend.git.localCommit({ "outside.txt": "from the command line\n" }, "On the command line", "Ada Lovelace"));
}
// `?commands=<n>` adds n palette commands from an add-on (the `palette_open` measurement: 500).
const commands = Number(params.get("commands") ?? 0);
const filler: AppAddons | undefined =
  commands > 0
    ? {
        paletteCommands: Array.from({ length: commands }, (_, i) => ({
          id: `filler-${i}`,
          title: `Filler command ${i} ${["alpha", "beta", "gamma", "delta"][i % 4]}`,
          group: `Group ${i % 12}`,
          run: () => {},
        })),
      }
    : undefined;

// Wave 8: `window.gtDrop(paths)` is what the desktop hull calls when folders are dropped on the window.
void prepare().then(() => {
  const app = startApp(document.getElementById("app")!, backend, params.get("addons") === "demo" ? demoAddon : filler);
  (window as unknown as { gtApp: typeof app }).gtApp = app;
  (window as unknown as { gtDrop: (paths: string[]) => void }).gtDrop = (paths) => void app.openDropped(paths);
  // Until the shell has its context bar (wave 8, strand A), the toolbar region is drawn here.
  setTimeout(() => {
    if (!document.querySelector('[data-testid="context-bar"]')) mount(ToolbarShim, { target: document.body, props: { app } });
  }, 0);
});
