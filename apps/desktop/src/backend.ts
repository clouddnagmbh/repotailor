// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The Backend on Tauri commands. Every command is registered three times on the Rust side
// (src-tauri/build.rs, `generate_handler!` in src-tauri/src/lib.rs, capabilities/default.json);
// backend.test.ts checks that those three and COMMANDS below are the same list.

import type { GitApi } from "@tailor-kit/git-ui/api";
import { BackendError, type Backend, type RepositoryTabsApi } from "@repotailor/ui/backend";

import { profilesApi } from "./wave1/profiles";
import { workspaceApi } from "./wave1/repos";
import { signingApi, signingGit } from "./wave1/signing";
import { sshApi } from "./wave1/ssh";
import { stagingGit } from "./wave1/staging";
import { syncGit, syncReview } from "./wave1/sync";
import { dryRunApi } from "./wave2/dryrun";
import { parkingApi } from "./wave2/parking";
import { radarApi } from "./wave2/radar";
import { secretsApi } from "./wave2/rescue";
import { timeMachineApi } from "./wave2/timemachine";
import { undoApi } from "./wave2/undo";
import { hooksApi } from "./wave3/hooks";
import { hostsApi } from "./wave3/hosts";
import { leaseApi } from "./wave3/lease";
import { lfsApi } from "./wave3/lfs";
import { pluginsApi } from "./wave3/plugins";
import { rebaseApi } from "./wave3/rebase";
import { stacksApi } from "./wave3/stacks";
import { submodulesApi } from "./wave3/submodules";
import { aiApi } from "./wave4/ai";
import { gitCommandApi } from "./wave4/gitcmd";
import { maintenanceApi } from "./wave4/maintenance";
import { practiceApi } from "./wave4/practice";
import { teamApi } from "./wave4/team";
import { featuresApi } from "./wave5/features";
import { backApi } from "./wave8/back";
import { groupsApi } from "./wave7/groups";
import { lockfileApi } from "./wave7/lockfile";
import { openApi } from "./wave7/open";
import { terminalApi } from "./wave7/terminal";
import { branchesApi } from "./wave8/branches";
import { statsApi } from "./wave8/stats";
import { syncOverviewApi } from "./wave8/sync";

/** The read operations of the real Git core (`rpt_app::git::read`), one command each. They act on
 *  the active tab; wave 0 has no command that writes. */
export const GIT_COMMANDS = [
  "git_status",
  "git_diff",
  "git_log",
  "git_branches",
  "git_rev_parse",
  "git_show",
  "git_file_log",
  "git_graph",
  "git_refs",
  "git_changes",
  "git_file_diff",
  "git_remotes",
  "git_stashes",
  "git_last_action",
  "git_working_copy",
  "git_file_tree",
  "git_blob",
  "git_blame",
  "git_search_history",
  "git_reflog",
  "git_commit_info",
] as const;

/** Wave 1 (interface commit): registered on the Rust side with a body that answers `unsupported`
 *  until the strand named in the comment lands. Read-only ones are also in `READ_ONLY`; every other
 *  one has an undo class in `rpt_app::undo::WRITE_COMMANDS` (`backend.test.ts` checks both). */
export const WAVE1_COMMANDS = [
  // Strand A: SSH.
  "ssh_keys",
  "ssh_agent",
  "ssh_generate_key",
  "ssh_import_key",
  "ssh_delete_key",
  "ssh_restore_key",
  "ssh_set_passphrase",
  "ssh_forget_passphrase",
  "ssh_known_hosts",
  "ssh_remove_known_host",
  "ssh_pending_host_keys",
  "ssh_answer_host_key",
  // Strand B: staging.
  "git_index_diff",
  "git_stage",
  "git_unstage",
  "git_stage_patch",
  "git_unstage_patch",
  "git_discard_patch",
  "git_restore_discard",
  // Strand C: repositories.
  "repos_summary",
  "repos_worktrees",
  "repos_recent",
  "repos_fetch_issues",
  "repos_sync_settings",
  "repos_set_sync_settings",
  "repos_clone",
  "repos_init",
  // Strand D: signing.
  "signing_capabilities",
  "signing_gpg_keys",
  "signing_allowed_signers",
  "signing_allow_signer",
  "signing_remove_signer",
  "git_verify",
  // Strand E: profiles.
  "profiles_list",
  "profiles_save",
  "profiles_delete",
  "profiles_set_default",
  "profiles_assign",
  "profiles_resolve",
  // Strand F: commit and sync.
  "git_plan",
  "git_apply",
  "git_undo",
  "git_commit",
  "git_commit_staged",
  "git_checkout",
  "git_create_branch",
  "git_push",
  "git_pull",
  "git_conflict",
  "git_resolve",
  "git_resolve_text",
  "git_identity",
  "git_set_identity",
  "git_has_credentials",
  "git_set_credentials",
  "git_delete_credentials",
  "git_scan",
  "git_config",
  "review_repo",
  "review_has_token",
  "review_set_token",
  "review_delete_token",
  "review_create",
  "review_list",
  "review_open",
  "review_comments",
  "review_ci",
  "review_comment",
] as const;

/** Wave 2 (interface commit): the safety net, same rules as `WAVE1_COMMANDS`. */
export const WAVE2_COMMANDS = [
  // Strand A: time machine.
  "tm_timeline",
  "tm_snapshot",
  "tm_restore_plan",
  "tm_restore",
  "tm_settings",
  "tm_set_settings",
  "tm_recovery",
  "tm_resolve_recovery",
  "tm_file_diff",
  // Strand B: undo for everything.
  "undo_state",
  "undo_undo",
  "undo_redo",
  // Strand C: dry run.
  "dryrun_run",
  "dryrun_file_diff",
  "dryrun_accept",
  "dryrun_discard",
  // Strand D: conflict radar.
  "radar_get",
  "radar_refresh",
  // Strand E: switching without a stash.
  "parking_list",
  "parking_switch",
  "parking_unpark",
  "parking_drop",
  "parking_settings",
  "parking_set_settings",
  // Strand F: secret protection.
  "secrets_scan_outgoing",
  "secrets_scan_history",
  "secrets_rescue_plan",
  "secrets_rescue",
] as const;

/** Wave 3 (interface commit): the professional scope, same rules as `WAVE1_COMMANDS`. */
export const WAVE3_COMMANDS = [
  // Strand A: rebase.
  "rebase_todo",
  "rebase_preview",
  "rebase_progress",
  "rebase_start",
  "rebase_continue",
  "rebase_skip",
  "rebase_abort",
  "rebase_pull",
  // Strand B: force push with lease, protected branches.
  "lease_protected",
  "lease_set_protected",
  "lease_plan",
  "lease_push",
  // Strand C: stacked branches and git-flow.
  "stacks_list",
  "stacks_track",
  "stacks_untrack",
  "stacks_create",
  "stacks_restack_plan",
  "stacks_restack",
  "stacks_push",
  "stacks_pull_requests",
  "flow_config",
  "flow_init",
  "flow_start",
  "flow_finish",
  // Strand D: submodules, sparse checkout, worktrees.
  "submodules_list",
  "submodules_update",
  "submodules_add",
  "submodules_remove",
  "submodules_commit",
  "sparse_get",
  "sparse_set",
  "worktrees_add",
  "worktrees_remove",
  // Strand E: LFS.
  "lfs_status",
  "lfs_pull",
  "lfs_track",
  "lfs_untrack",
  "lfs_progress",
  // Strand F: hooks and external tools.
  "hooks_environment",
  "hooks_list",
  "hooks_runs",
  "hooks_cancel",
  "hooks_skip_next",
  "tools_list",
  "tools_diff",
  "tools_merge",
  "tools_open",
  // Strand G: plugins.
  "plugins_list",
  "plugins_set_enabled",
  "plugins_install",
  "plugins_remove",
  "structure_differs",
  "structure_diff",
  // Strand H: more hosts.
  "hosts_list",
  "hosts_save",
  "hosts_remove",
  "hosts_detect",
] as const;

/** Wave 4 (interface commit): the public launch of Free, same rules as `WAVE1_COMMANDS`. */
export const WAVE4_COMMANDS = [
  // Strand A: paste a Git command.
  "gitcmd_parse",
  "gitcmd_plan",
  "gitcmd_run",
  "gitcmd_command_for",
  // Strand B: repository maintenance.
  "maintenance_branches",
  "maintenance_large_files",
  "maintenance_health",
  "maintenance_cleanup_plan",
  "maintenance_cleanup",
  // Strand C: the practice ground.
  "practice_lessons",
  "practice_start",
  "practice_progress",
  "practice_reset",
  "practice_remove",
  // Strand D: team rules (.repotailor.yml).
  "team_rules",
  "team_check_commit",
  "team_trust_hooks",
  "team_init",
  // Strand E: AI basics.
  "ai_settings",
  "ai_set_settings",
  "ai_has_key",
  "ai_delete_key",
  "ai_has_profile_key",
  "ai_set_profile_key",
  "ai_delete_profile_key",
  "ai_policy",
  "ai_set_device_opt_out",
  "ai_preview",
  "ai_confirm_preview",
  "ai_run",
  "ai_cancel",
] as const;

/** Wave 5: the feature switch. Reads only. */
export const WAVE5_COMMANDS = ["features_enabled"] as const;

/** Wave 7: Free complete. Strand A the terminal, B repository groups, D links, E lockfiles. */
export const WAVE7_COMMANDS = [
  // Strand A: the built-in terminal.
  "terminal_settings",
  "terminal_set_settings",
  "terminal_spawn",
  "terminal_list",
  "terminal_write",
  "terminal_resize",
  "terminal_close",
  // Strand B: repository groups.
  "tabs_groups_list",
  "tabs_groups_create",
  "tabs_groups_rename",
  "tabs_groups_assign",
  "tabs_groups_collapse",
  "tabs_groups_remove",
  "tabs_groups_open",
  "tabs_groups_close",
  // Strand D: "Open in RepoTailor" and links.
  "open_parse_link",
  "open_take_pending",
  // Strand E: regenerate lockfiles.
  "lockfile_conflicted",
  "lockfile_plan",
  "lockfile_regenerate",
] as const;

/** Wave 8: the interface of the new window. Strand B the branch switcher, D remote versus local,
 *  E local statistics. All of them only read. */
export const WAVE8_COMMANDS = [
  // Strand B.
  "branches_list",
  // Strand D.
  "sync_overview",
  // Strand E.
  "stats_activity",
  "stats_authors",
  "stats_churn",
  "stats_tab_activity",
  "stats_cancel",
  // Back (strand `back`): the previous branch and the switch to it.
  "git_previous_branch",
  "git_switch_back",
] as const;

export const COMMANDS = [
  "tabs_list",
  "tabs_pick",
  "tabs_open",
  "tabs_activate",
  "tabs_close",
  "tabs_reorder",
  ...GIT_COMMANDS,
  ...WAVE1_COMMANDS,
  ...WAVE2_COMMANDS,
  ...WAVE3_COMMANDS,
  ...WAVE4_COMMANDS,
  ...WAVE5_COMMANDS,
  ...WAVE7_COMMANDS,
  ...WAVE8_COMMANDS,
] as const;

/** The commands that never change anything (undo needs none); every other command is in
 *  `rpt_app::undo::WRITE_COMMANDS`. */
export const READ_ONLY: ReadonlySet<string> = new Set([
  "tabs_list",
  ...GIT_COMMANDS,
  "ssh_keys",
  "ssh_agent",
  "ssh_known_hosts",
  "ssh_pending_host_keys",
  "git_index_diff",
  "repos_summary",
  "repos_worktrees",
  "repos_recent",
  "repos_fetch_issues",
  "repos_sync_settings",
  "signing_capabilities",
  "signing_gpg_keys",
  "signing_allowed_signers",
  "git_verify",
  "profiles_list",
  "profiles_resolve",
  "git_plan",
  "git_conflict",
  "git_identity",
  "git_has_credentials",
  "git_scan",
  "git_config",
  "review_repo",
  "review_has_token",
  // Wave 7 follow-up: reading pull requests (`review_open` only writes our own review refs).
  "review_list",
  "review_open",
  "review_comments",
  "review_ci",
  // Wave 2: reads, and dry runs that live in memory only.
  "tm_timeline",
  "tm_restore_plan",
  "tm_settings",
  "tm_recovery",
  "tm_file_diff",
  "undo_state",
  "dryrun_run",
  "dryrun_file_diff",
  "dryrun_discard",
  "radar_get",
  "radar_refresh",
  "parking_list",
  "parking_settings",
  "secrets_scan_outgoing",
  "secrets_scan_history",
  "secrets_rescue_plan",
  // Wave 3: reads, dry runs and previews; `hooks_cancel` only ends a process.
  "rebase_todo",
  "rebase_preview",
  "rebase_progress",
  "lease_protected",
  "lease_plan",
  "stacks_list",
  "stacks_restack_plan",
  "flow_config",
  "submodules_list",
  "sparse_get",
  "lfs_status",
  "lfs_progress",
  "hooks_environment",
  "hooks_list",
  "hooks_runs",
  "hooks_cancel",
  "tools_list",
  "tools_diff",
  "tools_open",
  "plugins_list",
  "structure_differs",
  "structure_diff",
  "hosts_list",
  "hosts_detect",
  // Wave 4: reads, plans and dry runs; AI calls change nothing (`ai_cancel` only stops a call).
  "gitcmd_parse",
  "gitcmd_plan",
  "gitcmd_command_for",
  "maintenance_branches",
  "maintenance_large_files",
  "maintenance_health",
  "maintenance_cleanup_plan",
  "practice_lessons",
  "practice_progress",
  "team_rules",
  "team_check_commit",
  "ai_settings",
  "ai_has_key",
  "ai_has_profile_key",
  "ai_policy",
  "ai_preview",
  "ai_run",
  "ai_cancel",
  // Wave 5: the feature switch only answers.
  "features_enabled",
  // Wave 7: the terminal is the user's own shell and RepoTailor writes nothing through it (its
  // input, size and end are not repository operations, and its settings are read here and written
  // as `Inverse`); the group list, link parsing, the
  // pending-link queue and the lockfile plans only answer. The group writes, `tabs_groups_*`, and
  // `lockfile_regenerate` are in `WRITE_COMMANDS` (rpt-app, undo.rs).
  "terminal_settings",
  "terminal_spawn",
  "terminal_list",
  "terminal_write",
  "terminal_resize",
  "terminal_close",
  "tabs_groups_list",
  "open_parse_link",
  "open_take_pending",
  "lockfile_conflicted",
  "lockfile_plan",
  // Wave 8: the previous branch only answers; `git_switch_back` is in `WRITE_COMMANDS` (rpt-app).
  "git_previous_branch",
  // Wave 8: the overviews and statistics read refs, the reflog and the log, nothing else.
  "branches_list",
  "sync_overview",
  "stats_activity",
  "stats_authors",
  "stats_churn",
  "stats_tab_activity",
  "stats_cancel",
]);

export type Command = (typeof COMMANDS)[number];
/** Calls one command; rejects with a `BackendError`. */
export type Call = <T>(cmd: Command, args?: Record<string, unknown>) => Promise<T>;
export type Invoke = (cmd: Command, args?: Record<string, unknown>) => Promise<unknown>;

/** The `GitApi` methods that change a repository: refused until their wave brings the plan, the
 *  backup point and the undo every such action needs (product principle 3). */
const WRITES: ReadonlySet<string> = new Set([
  "commit",
  "checkout",
  "createBranch",
  "push",
  "pull",
  "resolve",
  "init",
  "clone",
  "setIdentity",
  "setCredentials",
  "deleteCredentials",
  "apply",
  "undo",
  "resolveText",
  "stage",
  "unstage",
  "stagePatch",
  "unstagePatch",
  "discardPatch",
  "commitStaged",
  "writeTree",
  "writeCommit",
  "pick",
]);

/** What is not implemented rejects with a clear message; the real app never shows made-up data.
 *  The optional methods stay absent so the views do not offer what is not there. */
function refusing<T extends object>(part: string, implemented: Partial<T>, optional: readonly string[] = []): T {
  return new Proxy(implemented as T, {
    get(target, name, receiver) {
      if (typeof name !== "string" || name === "then" || optional.includes(name)) return undefined;
      if (name in target) return Reflect.get(target, name, receiver);
      const message = WRITES.has(name)
        ? `RepoTailor does not change repositories yet (${part}.${name}): writing comes with plan, backup point and undo in a later wave.`
        : `Not available yet (${part}.${name}).`;
      return () => Promise.reject(new BackendError("shell", message));
    },
  });
}

export class TauriBackend implements Backend {
  readonly kind = "tauri" as const;
  readonly tabs: RepositoryTabsApi;
  readonly ssh: Backend["ssh"];
  readonly profiles: Backend["profiles"];
  readonly signing: Backend["signing"];
  readonly workspace: Backend["workspace"];
  readonly timeMachine: Backend["timeMachine"];
  readonly undo: Backend["undo"];
  readonly dryRun: Backend["dryRun"];
  readonly radar: Backend["radar"];
  readonly parking: Backend["parking"];
  readonly secrets: Backend["secrets"];
  readonly rebase: Backend["rebase"];
  readonly lease: Backend["lease"];
  readonly stacks: Backend["stacks"];
  readonly submodules: Backend["submodules"];
  readonly lfs: Backend["lfs"];
  readonly hooks: Backend["hooks"];
  readonly plugins: Backend["plugins"];
  readonly hosts: Backend["hosts"];
  readonly gitCommand: Backend["gitCommand"];
  readonly maintenance: Backend["maintenance"];
  readonly practice: Backend["practice"];
  readonly team: Backend["team"];
  readonly ai: Backend["ai"];
  readonly features: Backend["features"];
  readonly terminal: Backend["terminal"];
  readonly groups: Backend["groups"];
  readonly open: Backend["open"];
  readonly lockfile: Backend["lockfile"];
  readonly back: Backend["back"];
  readonly branches: Backend["branches"];
  readonly syncOverview: Backend["syncOverview"];
  readonly stats: Backend["stats"];
  readonly git: Backend["git"];
  readonly repositories = refusing<Backend["repositories"]>("repositories", {}, ["openPath"]);
  readonly review: Backend["review"];

  constructor(invoke: Invoke) {
    const call: Call = async <T>(cmd: Command, args?: Record<string, unknown>): Promise<T> => {
      try {
        return (await invoke(cmd, args)) as T;
      } catch (e) {
        throw BackendError.from(e);
      }
    };
    this.ssh = sshApi(call);
    this.profiles = profilesApi(call);
    this.signing = signingApi(call);
    this.workspace = workspaceApi(call);
    this.timeMachine = timeMachineApi(call);
    this.undo = undoApi(call);
    this.dryRun = dryRunApi(call);
    this.radar = radarApi(call);
    this.parking = parkingApi(call);
    this.secrets = secretsApi(call);
    this.rebase = rebaseApi(call);
    this.lease = leaseApi(call);
    this.stacks = stacksApi(call);
    this.submodules = submodulesApi(call);
    this.lfs = lfsApi(call);
    this.hooks = hooksApi(call);
    this.plugins = pluginsApi(call);
    this.hosts = hostsApi(call);
    this.gitCommand = gitCommandApi(call);
    this.maintenance = maintenanceApi(call);
    this.practice = practiceApi(call);
    this.team = teamApi(call);
    this.ai = aiApi(call);
    this.features = featuresApi(call);
    this.terminal = terminalApi(call);
    this.groups = groupsApi(call);
    this.open = openApi(call);
    this.lockfile = lockfileApi(call);
    this.back = backApi(call);
    this.branches = branchesApi(call);
    this.syncOverview = syncOverviewApi(call);
    this.stats = statsApi(call);
    this.tabs = {
      list: () => call("tabs_list"),
      pick: () => call("tabs_pick"),
      open: (path) => call("tabs_open", { path }),
      activate: (id) => call("tabs_activate", { id }),
      close: (id) => call("tabs_close", { id }),
      reorder: (id, to) => call("tabs_reorder", { id, to }),
    };
    const reads: Partial<GitApi> = {
      status: () => call("git_status"),
      diff: (path) => call("git_diff", { path }),
      log: (limit) => call("git_log", { limit }),
      branches: () => call("git_branches"),
      revParse: (rev) => call("git_rev_parse", { rev }),
      show: (rev, path) => call("git_show", { rev, path }),
      fileLog: (path, limit) => call("git_file_log", { path, limit }),
      graph: (query) => call("git_graph", { query }),
      refs: () => call("git_refs"),
      changes: (from, to) => call("git_changes", { from, to }),
      fileDiff: (from, to, path) => call("git_file_diff", { from, to, path }),
      remotes: () => call("git_remotes"),
      stashes: () => call("git_stashes"),
      lastAction: () => call("git_last_action"),
      workingCopy: () => call("git_working_copy"),
      fileTree: (rev, dir) => call("git_file_tree", { rev, dir }),
      blob: (rev, path) => call("git_blob", { rev, path }),
      blame: (rev, path) => call("git_blame", { rev, path }),
      searchHistory: (query) => call("git_search_history", { query }),
      reflog: (name, limit) => call("git_reflog", { name, limit }),
      commitInfo: (rev) => call("git_commit_info", { rev }),
    };
    this.git = refusing<Backend["git"]>("git", { ...reads, ...stagingGit(call), ...signingGit(call), ...syncGit(call) }, ["pickRepository"]);
    this.review = refusing<Backend["review"]>("review", syncReview(call));
  }
}
