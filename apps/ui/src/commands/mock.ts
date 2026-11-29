// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock backend: everything in memory, same rules as the Rust side (crates/rpt-app/src/repos.rs;
// mock.test.ts repeats its cases). Used by apps/dev, Playwright and the unit tests; never shipped.

import { createMockGitBackend, type MockGit, type MockRepositories } from "@tailor-kit/git-ui/mock";
import type { ReviewApi } from "@tailor-kit/git-ui/api";
import type { GitRepoSummary } from "@tailor-kit/git-ui/types";

import { BackendError, type Backend, type RepositoryTabsApi } from "./backend";
import { MockAi } from "./mock/ai";
import { MockFeatures } from "./mock/features";
import { MockGroups } from "./mock/groups";
import { MockBack } from "./mock/back";
import { MockBranches } from "./mock/branches";
import { MockLockfile } from "./mock/lockfile";
import { MockOpen } from "./mock/open";
import { MockTerminal } from "./mock/terminal";
import { MockDryRun } from "./mock/dryrun";
import { MockHooks } from "./mock/hooks";
import { MockHosts } from "./mock/hosts";
import { MockGitCommand } from "./mock/gitcmd";
import { MockForcePush } from "./mock/lease";
import { MockLfs } from "./mock/lfs";
import { MockMaintenance } from "./mock/maintenance";
import { MockParking } from "./mock/parking";
import { MockPlugins } from "./mock/plugins";
import { MockPractice } from "./mock/practice";
import { MockProfiles } from "./mock/profiles";
import { MockRadar } from "./mock/radar";
import { MockRebase } from "./mock/rebase";
import { withMockPullRebase } from "./mock/pull-rebase";
import { MockSecrets } from "./mock/rescue";
import { MockSigning } from "./mock/signing";
import { MockSsh } from "./mock/ssh";
import { MockStacks } from "./mock/stacks";
import { MockStats } from "./mock/stats";
import { withMockStaging, type MockGitWithStaging } from "./mock/staging";
import { MockSubmodules } from "./mock/submodules";
import { MockSyncOverview } from "./mock/sync-overview";
import { MockTeam } from "./mock/team";
import { MockTimeMachine } from "./mock/timemachine";
import { MockUndo } from "./mock/undo";
import { MockWorkspace } from "./mock/workspace";
import type { RepoSet, RepoTab } from "./types";

/** Working trees the mock knows, by path. A path inside one opens it (like `find_worktree`). */
/** For the dev harness (strand F): the mock's Git configuration and the host of its origin. */
export { MOCK_GIT_CONFIG, MOCK_REMOTE_HOST, MOCK_REVIEW_TOKEN } from "@tailor-kit/git-ui/mock";
export { MockBranches } from "./mock/branches";

export const MOCK_REPOSITORIES: readonly RepoTab[] = [
  { id: "/Users/dev/src/repotailor", name: "repotailor", location: "~/src/repotailor", linked: false },
  { id: "/Users/dev/src/webshop", name: "webshop", location: "~/src/webshop", linked: false },
  { id: "/Users/dev/src/webshop-review", name: "webshop-review", location: "~/src/webshop-review", linked: true },
];

export interface MockOptions {
  /** Tabs open at start. */
  initial?: RepoSet;
  /** Answers of the folder picker, in order; `null` is a cancelled picker. Default: the
   *  repositories of `MOCK_REPOSITORIES` that are not open, one per call. */
  picks?: (string | null)[];
  /** The state of the one mock repository every tab shows (`MockGit.scenario`); default
   *  `showcase`: branches, a merge, a tag and a working tree with a modified, a new and a
   *  deleted file. */
  scenario?: Parameters<MockGit["scenario"]>[0];
  /** What the tab summaries show instead of the mock repository's own status, by tab id. */
  summaries?: Record<string, Partial<Omit<GitRepoSummary, "id">>>;
  /** Tab ids whose last background fetch failed. */
  fetchIssues?: string[];
  /** `broken`: every structure diff falls back to the line diff, as when a plugin fails. */
  plugins?: "broken";
  /** Feature ids the mock switch answers `true` for (default none). */
  features?: string[];
}

function clone(set: RepoSet): RepoSet {
  return {
    tabs: set.tabs.map((t) => ({ ...t })),
    active: set.active,
    ...(set.groups ? { groups: set.groups.map((g) => ({ ...g, repos: [...g.repos] })) } : {}),
  };
}

export class MockTabs implements RepositoryTabsApi {
  #set: RepoSet;
  #picks: (string | null)[] | undefined;
  /** The working trees this mock knows: the fixed ones plus what was cloned or created. */
  #known: RepoTab[] = MOCK_REPOSITORIES.map((r) => ({ ...r }));
  /** Repositories opened before, newest first (what the quick switcher lists). */
  #history: RepoTab[] = [];

  constructor(options: MockOptions = {}) {
    this.#set = clone(options.initial ?? { tabs: [], active: null });
    this.#picks = options.picks ? [...options.picks] : undefined;
  }

  /** Teaches the mock a working tree that did not exist before (clone, init). */
  addKnown(tab: RepoTab): void {
    this.#known.push({ ...tab });
  }

  get history(): RepoTab[] {
    const open = this.#history.map((t) => ({ ...t }));
    const seen = new Set(open.map((t) => t.id));
    return [...open, ...this.#known.filter((t) => !seen.has(t.id)).map((t) => ({ ...t }))];
  }

  #index(id: string): number {
    const i = this.#set.tabs.findIndex((t) => t.id === id);
    if (i < 0) throw new BackendError("not-found", `repository tab ${id}`);
    return i;
  }

  /** The active working tree (for the mock profiles). */
  get activeId(): string | null {
    return this.#set.active;
  }

  async list(): Promise<RepoSet> {
    return clone(this.#set);
  }

  /** Applies `f` to a copy of the set and keeps it only when `f` does not throw (the group rules
   *  of wave 7, strand B; the same copy-then-keep as `Tabs::change`). */
  change(f: (set: RepoSet) => void): RepoSet {
    const next = clone(this.#set);
    f(next);
    this.#set = next;
    return clone(next);
  }

  async pick(): Promise<RepoSet> {
    const next = this.#picks
      ? this.#picks.shift()
      : this.#known.find((r) => !this.#set.tabs.some((t) => t.id === r.id))?.id;
    if (next === null || next === undefined) return clone(this.#set);
    return this.open(next);
  }

  async open(path: string): Promise<RepoSet> {
    // The innermost working tree (a submodule inside its parent).
    const tab = this.#known
      .filter((r) => path === r.id || path.startsWith(`${r.id}/`))
      .sort((a, b) => b.id.length - a.id.length)[0];
    if (!tab) throw new BackendError("not-found", `${path} is not inside a Git working tree`);
    const existing = this.#set.tabs.findIndex((t) => t.id === tab.id);
    if (existing >= 0) this.#set.tabs[existing] = { ...tab };
    else this.#set.tabs.push({ ...tab });
    this.#set.active = tab.id;
    this.#history = [{ ...tab }, ...this.#history.filter((t) => t.id !== tab.id)];
    return clone(this.#set);
  }

  async activate(id: string): Promise<RepoSet> {
    this.#index(id);
    this.#set.active = id;
    return clone(this.#set);
  }

  async close(id: string): Promise<RepoSet> {
    const i = this.#index(id);
    this.#set.tabs.splice(i, 1);
    if (this.#set.active === id) {
      this.#set.active = (this.#set.tabs[i] ?? this.#set.tabs[i - 1])?.id ?? null;
    }
    return clone(this.#set);
  }

  async reorder(id: string, to: number): Promise<RepoSet> {
    const from = this.#index(id);
    const [tab] = this.#set.tabs.splice(from, 1);
    this.#set.tabs.splice(Math.min(Math.max(to, 0), this.#set.tabs.length), 0, tab!);
    return clone(this.#set);
  }
}

export class MockBackend implements Backend {
  readonly kind = "mock" as const;
  readonly tabs: MockTabs;
  /** The Git part is the kit's in-memory Git: one demo repository behind every tab. */
  readonly git: MockGitWithStaging;
  readonly repositories: MockRepositories;
  readonly review: ReviewApi;
  readonly ssh = new MockSsh();
  readonly profiles: MockProfiles;
  readonly signing: MockSigning;
  readonly workspace: MockWorkspace;
  readonly timeMachine = new MockTimeMachine();
  readonly undo: MockUndo;
  readonly dryRun = new MockDryRun(() => this.git);
  readonly radar = new MockRadar();
  readonly parking = new MockParking();
  readonly secrets = new MockSecrets();
  readonly rebase: MockRebase;
  readonly lease = new MockForcePush(() => this.git);
  readonly stacks = new MockStacks();
  readonly submodules: MockSubmodules;
  readonly lfs = new MockLfs();
  readonly hooks = new MockHooks();
  readonly plugins: MockPlugins;
  readonly hosts: MockHosts;
  readonly gitCommand = new MockGitCommand(
    () => this.git,
    () => this.undo,
    () => this.dryRun,
  );
  readonly maintenance = new MockMaintenance(() => this.git);
  readonly practice: MockPractice;
  readonly team = new MockTeam();
  readonly ai = new MockAi();
  readonly features: MockFeatures;
  readonly terminal = new MockTerminal(() => this.tabs.activeId);
  readonly groups: MockGroups;
  readonly open = new MockOpen();
  readonly lockfile = new MockLockfile(() => this.git);
  readonly back: MockBack;
  readonly branches = new MockBranches(
    () => this.git,
    () => this.parking,
  );
  readonly syncOverview = new MockSyncOverview(() => this.git);
  readonly stats = new MockStats(() => this.git);

  constructor(options: MockOptions = {}) {
    this.features = new MockFeatures(options.features);
    this.plugins = new MockPlugins(options.plugins === "broken");
    this.tabs = new MockTabs(options);
    this.groups = new MockGroups(this.tabs);
    this.submodules = new MockSubmodules(this.tabs);
    const git = createMockGitBackend();
    git.git.scenario(options.scenario ?? "showcase");
    this.git = withMockStaging(git.git);
    this.back = new MockBack(git.git);
    this.undo = new MockUndo(git.git);
    this.rebase = new MockRebase(git.git);
    withMockPullRebase(this.git, this.rebase);
    this.practice = new MockPractice(git.git, this.tabs);
    this.repositories = git.repositories;
    this.review = git.review;
    this.hosts = new MockHosts(git.review);
    this.workspace = new MockWorkspace(git.git, this.tabs, options);
    this.signing = new MockSigning(git.git);
    this.profiles = new MockProfiles({ activeId: () => this.tabs.activeId, git: this.git });
  }
}
