// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { readFileSync } from "node:fs";

import type { GitAction } from "@tailor-kit/git-ui";
import { describe, expect, it } from "vitest";

import {
  COMMANDS,
  GIT_COMMANDS,
  READ_ONLY,
  TauriBackend,
  WAVE1_COMMANDS,
  WAVE2_COMMANDS,
  WAVE3_COMMANDS,
  WAVE4_COMMANDS,
  WAVE5_COMMANDS,
  WAVE7_COMMANDS,
  WAVE8_COMMANDS,
  type Command,
} from "./backend";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");

describe("TauriBackend", () => {
  it("calls each command with the argument names of the Rust handlers", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return { tabs: [], active: null };
    });
    await backend.tabs.list();
    await backend.tabs.pick();
    await backend.tabs.open("/src/app");
    await backend.tabs.activate("/src/app");
    await backend.tabs.close("/src/app");
    await backend.tabs.reorder("/src/app", 2);
    expect(calls).toEqual([
      ["tabs_list", undefined],
      ["tabs_pick", undefined],
      ["tabs_open", { path: "/src/app" }],
      ["tabs_activate", { id: "/src/app" }],
      ["tabs_close", { id: "/src/app" }],
      ["tabs_reorder", { id: "/src/app", to: 2 }],
    ]);
    expect(new Set(calls.map(([c]) => c))).toEqual(new Set(COMMANDS.filter((c) => c.startsWith("tabs_") && !c.startsWith("tabs_groups_"))));
  });

  it("turns a rejected command into a BackendError with the command layer's kind", async () => {
    const backend = new TauriBackend(async () => {
      throw { kind: "not-found", message: "repository tab /x" };
    });
    await expect(backend.tabs.activate("/x")).rejects.toMatchObject({ name: "BackendError", kind: "not-found" });
  });
});

describe("TauriBackend Git reads (G-11)", () => {
  it("calls each Git command with the argument names of the Rust handlers and returns the answer", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return { answer: cmd };
    });
    const git = backend.git;
    const query = { skip: 0, limit: 5 };
    const history = { limit: 5 };
    await git.status();
    await git.diff("README.md");
    await git.log(10);
    await git.branches();
    await git.revParse("HEAD");
    await git.show("HEAD", "/a.txt");
    await git.fileLog("/a.txt", 5);
    expect(await git.graph(query)).toEqual({ answer: "git_graph" });
    await git.refs();
    await git.changes(null, "HEAD");
    await git.fileDiff("HEAD~1", null, "/a.txt");
    await git.remotes();
    await git.stashes();
    await git.lastAction();
    await git.workingCopy();
    await git.fileTree(null, "/");
    await git.blob("HEAD", "/a.txt");
    await git.blame("HEAD", "/a.txt");
    await git.searchHistory(history);
    await git.reflog("HEAD", 5);
    await git.commitInfo("HEAD");
    expect(calls).toEqual([
      ["git_status", undefined],
      ["git_diff", { path: "README.md" }],
      ["git_log", { limit: 10 }],
      ["git_branches", undefined],
      ["git_rev_parse", { rev: "HEAD" }],
      ["git_show", { rev: "HEAD", path: "/a.txt" }],
      ["git_file_log", { path: "/a.txt", limit: 5 }],
      ["git_graph", { query }],
      ["git_refs", undefined],
      ["git_changes", { from: null, to: "HEAD" }],
      ["git_file_diff", { from: "HEAD~1", to: null, path: "/a.txt" }],
      ["git_remotes", undefined],
      ["git_stashes", undefined],
      ["git_last_action", undefined],
      ["git_working_copy", undefined],
      ["git_file_tree", { rev: null, dir: "/" }],
      ["git_blob", { rev: "HEAD", path: "/a.txt" }],
      ["git_blame", { rev: "HEAD", path: "/a.txt" }],
      ["git_search_history", { query: history }],
      ["git_reflog", { name: "HEAD", limit: 5 }],
      ["git_commit_info", { rev: "HEAD" }],
    ]);
    expect(new Set(calls.map(([c]) => c))).toEqual(new Set(GIT_COMMANDS));
  });

  it("turns a Git error of the command layer into a BackendError of its kind", async () => {
    const backend = new TauriBackend(async () => {
      throw { kind: "git", message: "not a commit: nope" };
    });
    await expect(backend.git.revParse("nope")).rejects.toMatchObject({ name: "BackendError", kind: "git", message: "not a commit: nope" });
  });
});

describe("TauriBackend staging (wave 1, strand B)", () => {
  it("calls the index commands with the argument names of the Rust handlers", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return null;
    });
    const patch = { path: "/a", side: "unstaged" as const, old: "1", new: "2", hunks: [] };
    await backend.git.indexDiff("/a", "staged");
    await backend.git.stage(["/a"]);
    await backend.git.unstage(["/a"]);
    await backend.git.stagePatch!(patch);
    await backend.git.unstagePatch!(patch);
    await backend.git.discardPatch!(patch);
    await (backend.git as unknown as { restoreDiscard(p: string): Promise<void> }).restoreDiscard("/a");
    expect(calls).toEqual([
      ["git_index_diff", { path: "/a", side: "staged" }],
      ["git_stage", { paths: ["/a"] }],
      ["git_unstage", { paths: ["/a"] }],
      ["git_stage_patch", { patch }],
      ["git_unstage_patch", { patch }],
      ["git_discard_patch", { patch }],
      ["git_restore_discard", { path: "/a" }],
    ]);
  });
});

describe("TauriBackend commit and sync (wave 1, strand F)", () => {
  it("calls each command with the argument names of the Rust handlers", async () => {
    const calls: [string, unknown][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return null;
    });
    const { git, review } = backend;
    const action: GitAction = { action: "commit", message: "m", paths: ["/a"] };
    await git.plan(action);
    await git.apply(action);
    await git.undo("7");
    await git.commit("m", ["a"]);
    await git.commitStaged({ message: "m" });
    await git.checkout("main");
    await git.createBranch("x", true);
    await git.push();
    await git.pull();
    await git.conflict("a");
    await git.resolve("a", "ours");
    await git.resolveText("a", "t");
    await git.identity();
    await git.setIdentity({ name: "a", email: "b" });
    await git.hasCredentials("h");
    await git.setCredentials("h", "u", "p");
    await git.deleteCredentials("h");
    await git.scan(["a"]);
    await git.config("commit.template");
    await review.repo();
    await review.hasToken("github.com");
    await review.setToken("github.com", "t");
    await review.deleteToken("github.com");
    const pull = { title: "t", body: "", head: "x", base: "main", draft: false };
    await review.create(pull);
    await review.list();
    await review.open(7);
    await review.comments(7);
    await review.ci(7);
    await review.comment(7, { path: "a.txt", line: 3, body: "Why?" });
    expect(calls).toEqual([
      ["git_plan", { action }],
      ["git_apply", { action }],
      ["git_undo", { id: "7" }],
      ["git_commit", { message: "m", paths: ["a"] }],
      ["git_commit_staged", { commit: { message: "m" } }],
      ["git_checkout", { branch: "main" }],
      ["git_create_branch", { name: "x", checkout: true }],
      ["git_push", undefined],
      ["git_pull", undefined],
      ["git_conflict", { path: "a" }],
      ["git_resolve", { path: "a", resolution: "ours" }],
      ["git_resolve_text", { path: "a", text: "t" }],
      ["git_identity", undefined],
      ["git_set_identity", { identity: { name: "a", email: "b" } }],
      ["git_has_credentials", { host: "h" }],
      ["git_set_credentials", { host: "h", username: "u", password: "p" }],
      ["git_delete_credentials", { host: "h" }],
      ["git_scan", { paths: ["a"] }],
      ["git_config", { key: "commit.template" }],
      ["review_repo", undefined],
      ["review_has_token", { host: "github.com" }],
      ["review_set_token", { host: "github.com", token: "t" }],
      ["review_delete_token", { host: "github.com" }],
      ["review_create", { pull }],
      ["review_list", undefined],
      ["review_open", { number: 7 }],
      ["review_comments", { number: 7 }],
      ["review_ci", { number: 7 }],
      ["review_comment", { number: 7, comment: { path: "a.txt", line: 3, body: "Why?" } }],
    ]);
    for (const [cmd] of calls) expect(COMMANDS).toContain(cmd);
  });
});

describe("TauriBackend refuses everything that is not a read", () => {
  const invoked: string[] = [];
  const backend = new TauriBackend(async (cmd) => {
    invoked.push(cmd);
    return null;
  });

  it("rejects every write with a clear message and never calls the shell", async () => {
    const writes = [
      () => backend.git.init(),
      () => backend.git.clone("https://example.org/x.git"),
      () => backend.git.writeTree({} as never),
      () => backend.git.writeCommit({} as never),
    ];
    for (const write of writes) {
      await expect(write()).rejects.toMatchObject({ name: "BackendError", kind: "shell", message: expect.stringContaining("plan, backup point and undo") });
    }
    expect(invoked).toEqual([]);
  });

  it("rejects what is not connected with a shell error, never with data", async () => {
    await expect(backend.repositories.summary("/x")).rejects.toMatchObject({ kind: "shell" });
    // Submitting a verdict is not connected (it speaks for the user on the host).
    await expect(backend.review.submit(1, { verdict: "approve", body: "" })).rejects.toMatchObject({ kind: "shell" });
    await expect(backend.git.treeAt("HEAD")).rejects.toMatchObject({ kind: "shell", message: expect.stringContaining("Not available yet") });
    expect(invoked).toEqual([]);
  });

  it("offers no optional method and is not a thenable", () => {
    expect(backend.git.pickRepository).toBeUndefined();
    expect(backend.repositories.openPath).toBeUndefined();
    expect((backend.git as unknown as { then?: unknown }).then).toBeUndefined();
  });
});

describe("every command is registered three times, and nothing else is allowed", () => {
  it("capability, build.rs and generate_handler! list exactly COMMANDS", () => {
    const capability = JSON.parse(read("../src-tauri/capabilities/default.json")) as { permissions: string[] };
    const allowed = capability.permissions.map((p) => p.replace(/^allow-/, "").replaceAll("-", "_"));
    expect(allowed.sort()).toEqual([...COMMANDS].sort());

    /** The names in the list that opens with `start` (a pattern ending at its `[`). */
    const listed = (text: string, start: RegExp) => {
      const open = start.exec(text);
      expect(open, String(start)).not.toBeNull();
      const body = text.slice(open!.index + open![0].length);
      const block = body.slice(0, body.indexOf("]")).replace(/\/\/.*$/gm, "");
      return [...block.matchAll(/"?\b([a-z_]+)"?\s*,/g)].map((m) => m[1]!).sort();
    };
    expect(listed(read("../src-tauri/build.rs"), /const COMMANDS: &\[&str\] = &\[/)).toEqual([...COMMANDS].sort());
    expect(listed(read("../src-tauri/src/lib.rs"), /generate_handler!\[/)).toEqual([...COMMANDS].sort());
  });
});

describe("wave 1 interface (strands A, C, D, E)", () => {
  it("calls each command with the argument names of the Rust handlers", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return null;
    });
    await backend.ssh.keys();
    await backend.ssh.agent();
    await backend.ssh.generateKey({ name: "k", kind: "ed25519", comment: "", remember: false });
    await backend.ssh.importKey("/k");
    await backend.ssh.deleteKey("SHA256:a");
    await backend.ssh.restoreKey("SHA256:a");
    await backend.ssh.setPassphrase("SHA256:a", "p");
    await backend.ssh.forgetPassphrase("SHA256:a");
    await backend.ssh.knownHosts();
    await backend.ssh.removeKnownHost("github.com");
    await backend.ssh.pendingHostKeys();
    await backend.ssh.answerHostKey("p1", "reject");
    await backend.workspace.summary("/a");
    await backend.workspace.worktrees("/a");
    await backend.workspace.recent();
    await backend.workspace.fetchIssues();
    await backend.workspace.syncSettings();
    await backend.workspace.setSyncSettings({ background_fetch: true, interval_secs: 60 });
    await backend.workspace.clone({ url: "u" });
    await backend.workspace.init();
    await backend.signing.capabilities();
    await backend.signing.gpgKeys();
    await backend.signing.allowedSigners();
    await backend.signing.allowSigner({ principal: "a@b", public_key: "k" });
    await backend.signing.removeSigner("a@b", "k");
    await backend.profiles.list();
    await backend.profiles.save({ id: "w", name: "W", identity: { name: "n", email: "e" }, rules: [] });
    await backend.profiles.delete("w");
    await backend.profiles.setDefault(null);
    await backend.profiles.assign("w");
    await backend.profiles.resolve();
    expect(calls.map(([c]) => c)).toEqual([
      "ssh_keys", "ssh_agent", "ssh_generate_key", "ssh_import_key", "ssh_delete_key", "ssh_restore_key",
      "ssh_set_passphrase", "ssh_forget_passphrase", "ssh_known_hosts", "ssh_remove_known_host",
      "ssh_pending_host_keys", "ssh_answer_host_key",
      "repos_summary", "repos_worktrees", "repos_recent", "repos_fetch_issues", "repos_sync_settings", "repos_set_sync_settings", "repos_clone", "repos_init",
      "signing_capabilities", "signing_gpg_keys", "signing_allowed_signers", "signing_allow_signer", "signing_remove_signer",
      "profiles_list", "profiles_save", "profiles_delete", "profiles_set_default", "profiles_assign", "profiles_resolve",
    ]);
    expect(calls[2]![1]).toMatchObject({ request: { name: "k" } });
    expect(calls[24]![1]).toEqual({ principal: "a@b", publicKey: "k" });
  });
});

describe("wave 2 interface (strands A to F)", () => {
  it("calls each command with the argument names of the Rust handlers", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return null;
    });
    const point = { kind: "snapshot", id: "1700000000-1" } as const;
    const settings = { enabled: true, interval_minutes: 5, keep_days: 14, max_file_bytes: 10485760 };
    const action = { action: "merge", from: "main" } as const;
    const request = { findings: [], replacement: "REDACTED" };
    await backend.timeMachine.timeline({ limit: 50 });
    await backend.timeMachine.snapshot();
    await backend.timeMachine.restorePlan(point);
    await backend.timeMachine.restore(point);
    await backend.timeMachine.settings();
    await backend.timeMachine.setSettings(settings);
    await backend.timeMachine.recovery();
    await backend.timeMachine.resolveRecovery("back");
    await backend.timeMachine.fileDiff(point, "/a");
    await backend.undo.state();
    await backend.undo.undo("1-1");
    await backend.undo.redo("1-2");
    await backend.dryRun.run(action);
    await backend.dryRun.fileDiff("d1", "/a");
    await backend.dryRun.accept("d1");
    await backend.dryRun.discard("d1");
    await backend.radar.get();
    await backend.radar.refresh();
    await backend.parking.list();
    await backend.parking.switch("main");
    await backend.parking.unpark("feature");
    await backend.parking.drop("feature");
    await backend.parking.settings();
    await backend.parking.setSettings({ enabled: false });
    await backend.secrets.scanOutgoing();
    await backend.secrets.scanHistory();
    await backend.secrets.rescuePlan(request);
    await backend.secrets.rescue(request);
    expect(calls).toEqual([
      ["tm_timeline", { query: { limit: 50 } }],
      ["tm_snapshot", undefined],
      ["tm_restore_plan", { point }],
      ["tm_restore", { point }],
      ["tm_settings", undefined],
      ["tm_set_settings", { settings }],
      ["tm_recovery", undefined],
      ["tm_resolve_recovery", { choice: "back" }],
      ["tm_file_diff", { point, path: "/a" }],
      ["undo_state", undefined],
      ["undo_undo", { id: "1-1" }],
      ["undo_redo", { id: "1-2" }],
      ["dryrun_run", { action }],
      ["dryrun_file_diff", { id: "d1", path: "/a" }],
      ["dryrun_accept", { id: "d1" }],
      ["dryrun_discard", { id: "d1" }],
      ["radar_get", undefined],
      ["radar_refresh", undefined],
      ["parking_list", undefined],
      ["parking_switch", { target: "main" }],
      ["parking_unpark", { branch: "feature" }],
      ["parking_drop", { branch: "feature" }],
      ["parking_settings", undefined],
      ["parking_set_settings", { settings: { enabled: false } }],
      ["secrets_scan_outgoing", undefined],
      ["secrets_scan_history", undefined],
      ["secrets_rescue_plan", { request }],
      ["secrets_rescue", { request }],
    ]);
    expect(new Set(calls.map(([c]) => c))).toEqual(new Set(WAVE2_COMMANDS));
  });
});

describe("wave 3 interface (strands A to H)", () => {
  it("calls each command with the argument names of the Rust handlers", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return null;
    });
    await backend.rebase.todo({"onto": "main"});
    await backend.rebase.preview({"onto": "main"});
    await backend.rebase.progress();
    await backend.rebase.start({"onto": "main"});
    await backend.rebase.continue("Fix parser");
    await backend.rebase.skip();
    await backend.rebase.abort();
    await backend.rebase.pull();
    await backend.lease.protected();
    await backend.lease.setProtected({"patterns": ["main"], "source": "repository"});
    await backend.lease.plan({"expect": "0000000000000000000000000000000000000000"});
    await backend.lease.push({"expect": "0000000000000000000000000000000000000000"});
    await backend.stacks.list();
    await backend.stacks.track("feature/ui", "feature/api");
    await backend.stacks.untrack("feature/ui");
    await backend.stacks.create("feature/ui", "feature/api");
    await backend.stacks.restackPlan("feature/api");
    await backend.stacks.restack("feature/api");
    await backend.stacks.push("feature/ui");
    await backend.stacks.pullRequests("feature/ui");
    await backend.stacks.flowConfig();
    await backend.stacks.flowInit({"initialized": true, "master": "main", "develop": "develop", "feature": "feature/", "release": "release/", "hotfix": "hotfix/", "version_tag": "v"});
    await backend.stacks.flowStart({"kind": "feature", "name": "login"});
    await backend.stacks.flowFinish({"kind": "feature", "name": "login"});
    await backend.submodules.list();
    await backend.submodules.update({"init": true, "recursive": true});
    await backend.submodules.add({"url": "https://example.org/kit.git", "path": "/kit"});
    await backend.submodules.remove("/kit");
    await backend.submodules.commitPointer(["/kit"], "Bump kit");
    await backend.submodules.sparse();
    await backend.submodules.setSparse({"enabled": true, "cone": true, "patterns": ["apps/ui"]});
    await backend.submodules.addWorktree({"path": "/tmp/wt", "branch": "main", "new_branch": "review"});
    await backend.submodules.removeWorktree("review", false);
    await backend.lfs.status();
    await backend.lfs.pull(["/video.mov"]);
    await backend.lfs.track("*.psd");
    await backend.lfs.untrack("*.psd");
    await backend.lfs.progress();
    await backend.hooks.environment();
    await backend.hooks.list();
    await backend.hooks.runs();
    await backend.hooks.cancel("r1");
    await backend.hooks.skipNext(true);
    await backend.hooks.tools();
    await backend.hooks.diff("/a", "HEAD~1", "ksdiff");
    await backend.hooks.merge("/a", "opendiff");
    await backend.hooks.open("terminal", "/src");
    await backend.plugins.list();
    await backend.plugins.setEnabled("structure", false);
    await backend.plugins.install("/tmp/p.wasm");
    await backend.plugins.remove("extra");
    await backend.plugins.differs("/package.json");
    await backend.plugins.diff({"path": "/package.json"});
    await backend.hosts.list();
    await backend.hosts.save({"host": "git.example.com", "kind": "gitea", "api": "https://git.example.com/api/v1"});
    await backend.hosts.remove("git.example.com");
    await backend.hosts.detect();
    expect(calls).toEqual([
      ["rebase_todo", { request: {"onto": "main"} }],
      ["rebase_preview", { request: {"onto": "main"} }],
      ["rebase_progress", undefined],
      ["rebase_start", { request: {"onto": "main"} }],
      ["rebase_continue", { message: "Fix parser" }],
      ["rebase_skip", undefined],
      ["rebase_abort", undefined],
      ["rebase_pull", undefined],
      ["lease_protected", undefined],
      ["lease_set_protected", { branches: {"patterns": ["main"], "source": "repository"} }],
      ["lease_plan", { request: {"expect": "0000000000000000000000000000000000000000"} }],
      ["lease_push", { request: {"expect": "0000000000000000000000000000000000000000"} }],
      ["stacks_list", undefined],
      ["stacks_track", { branch: "feature/ui", parent: "feature/api" }],
      ["stacks_untrack", { branch: "feature/ui" }],
      ["stacks_create", { name: "feature/ui", parent: "feature/api" }],
      ["stacks_restack_plan", { from: "feature/api" }],
      ["stacks_restack", { from: "feature/api" }],
      ["stacks_push", { branch: "feature/ui" }],
      ["stacks_pull_requests", { branch: "feature/ui" }],
      ["flow_config", undefined],
      ["flow_init", { config: {"initialized": true, "master": "main", "develop": "develop", "feature": "feature/", "release": "release/", "hotfix": "hotfix/", "version_tag": "v"} }],
      ["flow_start", { request: {"kind": "feature", "name": "login"} }],
      ["flow_finish", { request: {"kind": "feature", "name": "login"} }],
      ["submodules_list", undefined],
      ["submodules_update", { update: {"init": true, "recursive": true} }],
      ["submodules_add", { add: {"url": "https://example.org/kit.git", "path": "/kit"} }],
      ["submodules_remove", { path: "/kit" }],
      ["submodules_commit", { paths: ["/kit"], message: "Bump kit" }],
      ["sparse_get", undefined],
      ["sparse_set", { sparse: {"enabled": true, "cone": true, "patterns": ["apps/ui"]} }],
      ["worktrees_add", { add: {"path": "/tmp/wt", "branch": "main", "new_branch": "review"} }],
      ["worktrees_remove", { name: "review", force: false }],
      ["lfs_status", undefined],
      ["lfs_pull", { paths: ["/video.mov"] }],
      ["lfs_track", { pattern: "*.psd" }],
      ["lfs_untrack", { pattern: "*.psd" }],
      ["lfs_progress", undefined],
      ["hooks_environment", undefined],
      ["hooks_list", undefined],
      ["hooks_runs", undefined],
      ["hooks_cancel", { run: "r1" }],
      ["hooks_skip_next", { skip: true }],
      ["tools_list", undefined],
      ["tools_diff", { path: "/a", from: "HEAD~1", tool: "ksdiff" }],
      ["tools_merge", { path: "/a", tool: "opendiff" }],
      ["tools_open", { target: "terminal", path: "/src" }],
      ["plugins_list", undefined],
      ["plugins_set_enabled", { id: "structure", enabled: false }],
      ["plugins_install", { path: "/tmp/p.wasm" }],
      ["plugins_remove", { id: "extra" }],
      ["structure_differs", { path: "/package.json" }],
      ["structure_diff", { request: {"path": "/package.json"} }],
      ["hosts_list", undefined],
      ["hosts_save", { host: {"host": "git.example.com", "kind": "gitea", "api": "https://git.example.com/api/v1"} }],
      ["hosts_remove", { host: "git.example.com" }],
      ["hosts_detect", undefined],
    ]);
    expect(new Set(calls.map(([c]) => c))).toEqual(new Set(WAVE3_COMMANDS));
  });

  it("wave 5 call wires the feature switch", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return false;
    });
    expect(await backend.features.enabled("some-feature")).toBe(false);
    expect(calls).toEqual([["features_enabled", { feature: "some-feature" }]]);
    expect(new Set(calls.map(([c]) => c))).toEqual(new Set(WAVE5_COMMANDS));
  });

  it("wave 7 calls name the arguments of the Rust handlers", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return null;
    });
    const size = { rows: 24, cols: 80 };
    await backend.terminal.settings();
    await backend.terminal.setSettings({ enabled: true, shell: "", font_size: 13 });
    await backend.terminal.spawn(size);
    await backend.terminal.list();
    await backend.terminal.write("t-1", "bHMK");
    await backend.terminal.resize("t-1", size);
    await backend.terminal.close("t-1");
    await backend.groups.list();
    await backend.groups.create("Client work", ["/r/a"]);
    await backend.groups.rename("g-1", "Clients");
    await backend.groups.assign("/r/a", "g-1");
    await backend.groups.collapse("g-1", true);
    await backend.groups.remove("g-1");
    await backend.groups.open("g-1");
    await backend.groups.close("g-1");
    await backend.open.parseLink("repotailor://open?path=/r/a");
    await backend.open.takePending();
    const plan = { path: "/Cargo.lock", kind: "cargo" as const, command: ["cargo", "generate-lockfile"], cwd: "/r/a" };
    await backend.lockfile.conflicted();
    await backend.lockfile.plan("/Cargo.lock");
    await backend.lockfile.regenerate(plan);
    expect(calls).toEqual([
      ["terminal_settings", undefined],
      ["terminal_set_settings", { settings: { enabled: true, shell: "", font_size: 13 } }],
      ["terminal_spawn", { shell: null, size }],
      ["terminal_list", { worktree: null }],
      ["terminal_write", { session: "t-1", data: "bHMK" }],
      ["terminal_resize", { session: "t-1", size }],
      ["terminal_close", { session: "t-1" }],
      ["tabs_groups_list", undefined],
      ["tabs_groups_create", { name: "Client work", repos: ["/r/a"] }],
      ["tabs_groups_rename", { id: "g-1", name: "Clients" }],
      ["tabs_groups_assign", { repo: "/r/a", group: "g-1", to: null }],
      ["tabs_groups_collapse", { id: "g-1", collapsed: true }],
      ["tabs_groups_remove", { id: "g-1" }],
      ["tabs_groups_open", { id: "g-1" }],
      ["tabs_groups_close", { id: "g-1" }],
      ["open_parse_link", { link: "repotailor://open?path=/r/a" }],
      ["open_take_pending", undefined],
      ["lockfile_conflicted", undefined],
      ["lockfile_plan", { path: "/Cargo.lock" }],
      ["lockfile_regenerate", { plan }],
    ]);
    expect(new Set(calls.map(([c]) => c))).toEqual(new Set(WAVE7_COMMANDS));
  });

  it("wave 8 calls name the arguments of the Rust handlers", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return null;
    });
    await backend.branches.list();
    await backend.syncOverview.get();
    await backend.syncOverview.get("feature/x");
    await backend.stats.activity();
    await backend.stats.authors({ path: "/src", since: 1 });
    await backend.stats.churn({});
    await backend.stats.tabActivity("/work/a");
    await backend.stats.cancel();
    await backend.back.previous();
    await backend.back.switchBack();
    expect(calls).toEqual([
      ["branches_list", undefined],
      ["sync_overview", { branch: null, against: null }],
      ["sync_overview", { branch: "feature/x", against: null }],
      ["stats_activity", { query: {} }],
      ["stats_authors", { query: { path: "/src", since: 1 } }],
      ["stats_churn", { query: {} }],
      ["stats_tab_activity", { tab: "/work/a" }],
      ["stats_cancel", undefined],
      ["git_previous_branch", undefined],
      ["git_switch_back", undefined],
    ]);
    expect(new Set(calls.map(([c]) => c))).toEqual(new Set(WAVE8_COMMANDS));
  });

  it("optional arguments travel as null, never missing", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return null;
    });
    await backend.rebase.continue();
    await backend.hooks.diff("/a");
    await backend.plugins.install();
    expect(calls).toEqual([
      ["rebase_continue", { message: null }],
      ["tools_diff", { path: "/a", from: null, tool: null }],
      ["plugins_install", { path: null }],
    ]);
  });
});

describe("wave 4 interface (strands A to E)", () => {
  it("calls each command with the argument names of the Rust handlers", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return null;
    });
    const step = { step: "stage" as const, paths: ["/a"] };
    const rules = { version: 1 } as never;
    const task = { task: "commit-message" as const, staged: true };
    await backend.gitCommand.parse("git switch main");
    await backend.gitCommand.plan(step);
    await backend.gitCommand.run(step);
    await backend.gitCommand.commandFor({ action: "push" });
    await backend.maintenance.branches(30);
    await backend.maintenance.largeFiles({ min_bytes: 1024 });
    await backend.maintenance.health();
    await backend.maintenance.cleanupPlan({ branches: ["old"] });
    await backend.maintenance.cleanup({ branches: ["old"] });
    await backend.practice.lessons();
    await backend.practice.start("first-commit");
    await backend.practice.progress();
    await backend.practice.reset();
    await backend.practice.remove("/p/repository");
    await backend.team.rules();
    await backend.team.checkCommit("feat: x", "main");
    await backend.team.trustHooks("abc");
    await backend.team.init(rules);
    await backend.ai.settings();
    await backend.ai.setSettings(null);
    await backend.ai.hasKey("anthropic");
    await backend.ai.deleteKey("anthropic");
    await backend.ai.hasProfileKey("claude");
    await backend.ai.setProfileKey("claude", "k");
    await backend.ai.deleteProfileKey("claude");
    await backend.ai.policy();
    await backend.ai.setDeviceOptOut(true);
    await backend.ai.preview(task);
    await backend.ai.confirmPreview("claude");
    await backend.ai.run("ai-1", task);
    await backend.ai.cancel("ai-1");
    expect(calls).toEqual([
      ["gitcmd_parse", { text: "git switch main" }],
      ["gitcmd_plan", { step }],
      ["gitcmd_run", { step }],
      ["gitcmd_command_for", { action: { action: "push" } }],
      ["maintenance_branches", { staleDays: 30 }],
      ["maintenance_large_files", { query: { min_bytes: 1024 } }],
      ["maintenance_health", undefined],
      ["maintenance_cleanup_plan", { request: { branches: ["old"] } }],
      ["maintenance_cleanup", { request: { branches: ["old"] } }],
      ["practice_lessons", undefined],
      ["practice_start", { lesson: "first-commit" }],
      ["practice_progress", undefined],
      ["practice_reset", undefined],
      ["practice_remove", { id: "/p/repository" }],
      ["team_rules", undefined],
      ["team_check_commit", { message: "feat: x", branch: "main" }],
      ["team_trust_hooks", { hash: "abc" }],
      ["team_init", { rules }],
      ["ai_settings", undefined],
      ["ai_set_settings", { settings: null }],
      ["ai_has_key", { provider: "anthropic" }],
      ["ai_delete_key", { provider: "anthropic" }],
      ["ai_has_profile_key", { profile: "claude" }],
      ["ai_set_profile_key", { profile: "claude", key: "k" }],
      ["ai_delete_profile_key", { profile: "claude" }],
      ["ai_policy", undefined],
      ["ai_set_device_opt_out", { off: true }],
      ["ai_preview", { task }],
      ["ai_confirm_preview", { profile: "claude" }],
      ["ai_run", { id: "ai-1", task }],
      ["ai_cancel", { id: "ai-1" }],
    ]);
    expect(new Set(calls.map(([c]) => c))).toEqual(new Set(WAVE4_COMMANDS));
  });

  it("optional arguments travel as null, never missing", async () => {
    const calls: [Command, Record<string, unknown> | undefined][] = [];
    const backend = new TauriBackend(async (cmd, args) => {
      calls.push([cmd, args]);
      return null;
    });
    await backend.maintenance.branches();
    await backend.team.checkCommit("fix: y");
    expect(calls).toEqual([
      ["maintenance_branches", { staleDays: null }],
      ["team_check_commit", { message: "fix: y", branch: null }],
    ]);
  });
});

describe("undo contract (product principle 3)", () => {
  it("every command is read-only or has an undo class in rpt_app::undo::WRITE_COMMANDS, never both", () => {
    const table = read("../../../crates/rpt-app/src/undo.rs");
    const classes = new Map([...table.matchAll(/^\s*\("([a-z_]+)", Undo::(\w+)\),/gm)].map((m) => [m[1]!, m[2]!]));
    const writes = [...COMMANDS].filter((c) => !READ_ONLY.has(c));
    expect([...classes.keys()].sort()).toEqual(writes.sort());
    expect([...READ_ONLY].filter((c) => classes.has(c))).toEqual([]);
    expect([...READ_ONLY].filter((c) => !(COMMANDS as readonly string[]).includes(c))).toEqual([]);
    expect(new Set(classes.values())).toEqual(new Set(["Journal", "Inverse", "Trash", "Remote", "Log", "Own"]));
    expect(WAVE1_COMMANDS.length).toBeGreaterThan(0);
    expect(WAVE2_COMMANDS.length).toBeGreaterThan(0);
    expect(WAVE3_COMMANDS.length).toBeGreaterThan(0);
    expect(WAVE4_COMMANDS.length).toBeGreaterThan(0);
    expect(WAVE5_COMMANDS.length).toBeGreaterThan(0);
    expect(WAVE7_COMMANDS.length).toBeGreaterThan(0);
    expect(WAVE8_COMMANDS.length).toBeGreaterThan(0);
  });
});
