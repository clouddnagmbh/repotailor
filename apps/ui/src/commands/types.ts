// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// TypeScript side of the command layer (crates/rpt-app). Every type here has a fixture in
// contract.generated.ts, written from the real Rust serde JSON by the contract test.

import type {
  GitAction,
  GitBlock,
  GitChangedFile,
  GitCommit,
  GitGraphPage,
  GitIdentity,
  GitMergeFile,
  GitPlan,
  GitPullResult,
  GitRefMove,
  SecretFinding,
} from "@tailor-kit/git-ui/types";
import type { AiEvent, AiPolicy, AiPreview, AiProviderKind, AiSettings, AiUsage } from "@tailor-kit/ai-ui/types";

/** The kit's finding of the secret scanner (`tk_scan::Finding`), re-exported for the contract. */
export type { SecretFinding };
/** The kit's AI types (`tk_ai`), re-exported for the contract (wave 4, strand E). `AiPolicy` is
 *  `rpt_app::ai::AiPolicy`, which has the kit's shape. */
export type { AiEvent, AiPolicy, AiPreview, AiProviderKind, AiSettings, AiUsage };

/** One open repository or worktree (`rpt_app::RepoTab`). */
export interface RepoTab {
  /** Canonical path of the working tree; stable on this device. */
  id: string;
  /** Folder name, shown on the tab. */
  name: string;
  /** For display only. */
  location: string;
  /** Linked worktree or submodule checkout. */
  linked: boolean;
}

/** Open tabs in order and the active one (`rpt_app::RepoSet`); `active` is null only when empty. */
export interface RepoSet {
  tabs: RepoTab[];
  active: string | null;
  /** Repository groups (wave 7, strand B); left out of the JSON while there are none. */
  groups?: RepoGroup[];
}

/** A named list of repositories (`rpt_app::groups::RepoGroup`); `repos` are tab ids, open or not. */
export interface RepoGroup {
  id: string;
  name: string;
  repos: string[];
  collapsed?: boolean;
}

/** Error of the command layer (`rpt_app::AppError`). */
export type AppError =
  | { kind: "not-found"; message: string }
  | { kind: "invalid"; message: string }
  | { kind: "io"; message: string }
  /** A Git operation failed or was refused (`GitError`, seam N7). */
  | { kind: "git"; message: string }
  /** A remote needs credentials; `message` is the host. */
  | { kind: "git-auth"; message: string }
  | { kind: "unsupported"; message: string };

// ---- Wave 1 (interface commit). Rust: crates/rpt-app/src/{ssh,profiles,signing,workspace}.rs ----

// Strand A: SSH.

export type SshKeyKind = "ed25519" | "rsa" | "ecdsa";

/** A private key file in `~/.ssh` (`rpt_app::ssh::SshKey`). */
export interface SshKey {
  /** The fingerprint `SHA256:…`, the stable id. */
  id: string;
  name: string;
  path: string;
  kind: SshKeyKind;
  comment: string;
  public_key: string;
  encrypted: boolean;
  in_agent: boolean;
  passphrase_saved: boolean;
}

export interface SshAgentStatus {
  source: "none" | "openssh" | "pageant";
  fingerprints: string[];
}

export interface SshKeyRequest {
  name: string;
  kind: SshKeyKind;
  comment: string;
  passphrase?: string;
  /** Keep the passphrase in the keychain. */
  remember: boolean;
}

export interface KnownHost {
  host: string;
  key_type: string;
  fingerprint: string;
  hashed: boolean;
}

/** `changed` is never trusted automatically and cannot be answered with `trust-always`. */
export interface HostKeyPrompt {
  id: string;
  host: string;
  key_type: string;
  fingerprint: string;
  problem: "unknown" | "changed";
  previous_fingerprint?: string;
}

export type HostKeyDecision = "trust-once" | "trust-always" | "reject";

// Strand E: profiles.

export type SigningFormat = "gpg" | "ssh";

export interface ProfileSigning {
  format: SigningFormat;
  key: string;
  sign_commits: boolean;
}

export type ProfileRule =
  | { kind: "folder"; path: string }
  | { kind: "remote"; host: string; owner?: string };

export interface Profile {
  id: string;
  name: string;
  identity: GitIdentity;
  ssh_key?: string;
  signing?: ProfileSigning;
  rules: ProfileRule[];
  /** Data of add-ons by key: kept as it is, never read or changed here. */
  extensions?: Record<string, unknown>;
}

export interface ProfileList {
  profiles: Profile[];
  default_id?: string;
}

export type ProfileReason = "chosen" | "remote" | "folder" | "default" | "none";

export interface ResolvedProfile {
  profile?: Profile;
  reason: ProfileReason;
}

// Strand D: signing.

export interface GpgInfo {
  program: string;
  version: string;
}

export interface SigningCapabilities {
  /** Absent: no `gpg` found, SSH signing still works. */
  gpg?: GpgInfo;
  allowed_signers_file: string;
}

export interface GpgKey {
  fingerprint: string;
  user_ids: string[];
  /** Unix seconds; absent: does not expire. */
  expires?: number;
}

export interface AllowedSigner {
  principal: string;
  public_key: string;
}

// Strand C: repositories.

export interface WorktreeInfo {
  path: string;
  branch?: string;
  head: string;
  main: boolean;
  locked: boolean;
  missing: boolean;
}

export interface SyncSettings {
  background_fetch: boolean;
  /** At least 60. */
  interval_secs: number;
}

/** A background fetch that failed; a quiet sign at the tab, never a dialog. */
export interface FetchIssue {
  /** Tab id. */
  id: string;
  message: string;
}

export interface CloneRequest {
  url: string;
  parent?: string;
  name?: string;
  branch?: string;
}

// ---- Wave 2 (interface commit). Rust: crates/rpt-app/src/{oplog,timemachine,undo,dryrun,radar,parking,rescue}.rs ----

// Strand A: operation log and time machine.

export type OperationSource = "app" | "cli" | "mcp";

/** One finished operation (`rpt_app::oplog::Operation`, `operation.json` on `refs/repotailor/oplog`).
 *  `action` is a `GitAction` tag or one of RepoTailor's own (`stage`, `restore`, `undo`, `redo`,
 *  `accept-dry-run`, `switch-parked`, `rescue-secret`, …); unknown ones are shown by `summary`. */
export interface Operation {
  id: string;
  action: string;
  summary: string;
  time: number;
  source: OperationSource;
  /** Who exactly started it (for instance `agent:claude-code#3`), when there is more to say. */
  actor?: string;
  /** `main` or `wt-<name>`. */
  worktree: string;
  refs: GitRefMove[];
  files?: string[];
  /** Full ref of the snapshot before it. */
  snapshot?: string;
  kit_undo?: string[];
  /** For `undo` and `redo`: the operation taken back. */
  undoes?: string;
  undoable: boolean;
  interrupted: boolean;
  /** Why an undo would be refused now. */
  stale?: string;
}

export interface OperationResult {
  message: string;
  operation: Operation;
  reload: boolean;
  outcome?: GitPullResult;
}

/** An operation that did not finish (`.git/repotailor/pending.json` was found). */
export interface Recovery {
  id: string;
  action: string;
  summary: string;
  time: number;
  snapshot?: string;
  steps_done: number;
  changed: boolean;
}

export type RecoveryChoice = "back" | "keep";

export type SnapshotReason = "timer" | "before-action" | "manual";

export interface Snapshot {
  /** `<unix>-<n>`. */
  id: string;
  /** `refs/repotailor/snapshots/<worktree>/<id>`. */
  reference: string;
  time: number;
  reason: SnapshotReason;
  worktree: string;
  commit: string;
  head?: string;
  branch?: string;
  files: string[];
  /** Too large, not kept. */
  skipped?: string[];
  operation?: string;
}

export type TimelineEntry = ({ kind: "operation" } & Operation) | ({ kind: "snapshot" } & Snapshot);

export interface TimelineQuery {
  /** Unix seconds; absent: from the newest. */
  before?: number;
  limit: number;
}

export interface TimelinePage {
  entries: TimelineEntry[];
  more: boolean;
}

export type RestorePoint = { kind: "snapshot"; id: string } | { kind: "operation"; id: string; before: boolean };

/** `.git/repotailor/config`, `[timeMachine]`. */
export interface TimeMachineSettings {
  /** Timer snapshots; those before operations are always taken. */
  enabled: boolean;
  /** At least 1. */
  interval_minutes: number;
  keep_days: number;
  max_file_bytes: number;
}

// Strand B: undo for everything.

export interface UndoState {
  undo?: Operation;
  redo?: Operation;
}

// Strand C: dry run (also the preview of a restore and of a secret rescue).

export interface DryRun {
  /** Handle for accept, discard, fileDiff; empty for previews that are not kept. */
  id: string;
  summary: string;
  plan?: GitPlan;
  refs: GitRefMove[];
  /** The graph as it would be, for the kit's graph view. */
  graph: GitGraphPage;
  left_behind?: string[];
  files: GitChangedFile[];
  conflicts?: string[];
  warnings?: string[];
  blocked?: GitBlock;
  /** Accepting reproduces the preview exactly. */
  exact: boolean;
}

// Strand D: conflict radar.

export type ForecastTarget =
  | { kind: "upstream" }
  | { kind: "default-branch" }
  | { kind: "pull-request"; number: number; title: string };

export interface ConflictForecast {
  target: ForecastTarget;
  reference: string;
  ours: string;
  theirs: string;
  base?: string;
  up_to_date: boolean;
  fast_forward: boolean;
  files: GitMergeFile[];
  conflicts: number;
  /** Local changes in files the other side changes too. */
  uncommitted?: string[];
}

export interface ConflictRadar {
  branch?: string;
  forecasts: ConflictForecast[];
  computed: number;
  pending: boolean;
  problems?: string[];
}

// Strand E: switching without a stash.

export interface ParkedChanges {
  branch: string;
  worktree: string;
  /** `refs/repotailor/parked/<worktree>/<branch, escaped>`. */
  reference: string;
  commit: string;
  base: string;
  time: number;
  files: string[];
  orphaned: boolean;
}

/** `.git/repotailor/config`, `[parking]`. */
export interface ParkingSettings {
  enabled: boolean;
}

export interface SwitchOutcome {
  result: OperationResult;
  parked?: ParkedChanges;
  restored?: ParkedChanges;
  conflicts?: string[];
}

// Strand F: secret protection.

export interface CommitFinding extends SecretFinding {
  commit: string;
}

export interface OutgoingScan {
  branch?: string;
  upstream?: string;
  commits: GitCommit[];
  findings: CommitFinding[];
}

export interface RescueRequest {
  findings: CommitFinding[];
  replacement: string;
}

// ---- Wave 3 (interface commit): the professional scope. Rust: crates/rpt-app/src/{rebase,lease,
// stacks,flow,submodules,lfs,hooks,plugins,hosts}.rs.

// Strand A: rebase.

export type RebaseStepKind = "pick" | "reword" | "edit" | "squash" | "fixup" | "drop";

export interface RebaseStep {
  kind: RebaseStepKind;
  commit: string;
  /** reword, squash: the new message. */
  message?: string;
}

/** `git rebase [-i] [--autosquash] [--onto <onto>] <upstream> <branch>`. */
export interface RebaseRequest {
  /** Absent: the current branch. */
  branch?: string;
  onto: string;
  /** Absent: the merge base of branch and onto. */
  upstream?: string;
  /** Absent or empty: pick every commit. */
  steps?: RebaseStep[];
  autosquash?: boolean;
  /** The user confirmed replacing commits that are on a remote. */
  allow_published?: boolean;
}

export interface RebaseTodoItem {
  step: RebaseStep;
  subject: string;
  author: string;
  time: number;
  /** The commit a `fixup!`/`squash!`/`amend!` commit folds into. */
  fixup_of?: string;
  published: boolean;
}

export interface RebaseTodo {
  branch: string;
  onto: string;
  base: string;
  /** Oldest first. */
  items: RebaseTodoItem[];
  /** Why the branch cannot be rewritten. */
  protected?: string;
}

export type RebaseStop = "conflict" | "edit" | "message" | "other";

/** A rebase in progress (`.git/rebase-merge/`, also one `git rebase` started). */
export interface RebaseProgress {
  branch?: string;
  onto: string;
  orig_head: string;
  done: RebaseStep[];
  todo: RebaseStep[];
  stopped_at?: string;
  stop: RebaseStop;
  conflicts?: string[];
  message?: string;
}

export interface RebaseOutcome {
  result: OperationResult;
  stopped?: RebaseProgress;
}

// Strand B: force push with lease, protected branches.

export interface ProtectedBranches {
  /** `*` matches any characters but `/`. */
  patterns: string[];
  source: "default" | "repository";
}

export interface ForcePushRequest {
  /** Absent: the current branch. */
  branch?: string;
  /** The remote tip the user saw in the plan. */
  expect: string;
}

export interface ForcePushPlan {
  branch: string;
  remote: string;
  remote_ref: string;
  /** The lease: send it back as `ForcePushRequest.expect`. */
  expect: string;
  local: string;
  /** Commits the push takes away on the remote (the backup ref keeps them). */
  overwritten: GitCommit[];
  /** `--force-if-includes`: the remote tip was integrated locally. */
  integrated: boolean;
  plan: GitPlan;
}

// Strand C: stacked branches and git-flow.

export interface StackPullRequest {
  number: number;
  url: string;
  state: string;
  base: string;
}

export interface StackBranch {
  name: string;
  /** Absent: the bottom of the stack sits on the trunk. */
  parent?: string;
  base: string;
  tip: string;
  commits: number;
  needs_restack: boolean;
  published: boolean;
  behind_remote: number;
  pull_request?: StackPullRequest;
}

export interface Stack {
  trunk: string;
  /** Bottom first. */
  branches: StackBranch[];
}

export interface StackList {
  stacks: Stack[];
  problems?: string[];
}

export type FlowKind = "feature" | "release" | "hotfix";

/** The keys of git-flow AVH in `.git/config`. */
export interface FlowConfig {
  initialized: boolean;
  master: string;
  develop: string;
  feature: string;
  release: string;
  hotfix: string;
  version_tag: string;
}

export interface FlowRequest {
  kind: FlowKind;
  /** Without the prefix. */
  name: string;
  message?: string;
}

// Strand D: submodules, sparse checkout, worktrees.

export type SubmoduleState = "uninitialized" | "current" | "other-commit" | "modified" | "conflict";

export interface SubmoduleInfo {
  name: string;
  path: string;
  url: string;
  branch?: string;
  /** The commit the parent records. */
  recorded?: string;
  checked_out?: string;
  state: SubmoduleState;
  nested?: SubmoduleInfo[];
}

export interface SubmoduleUpdate {
  /** Absent or empty: all. */
  paths?: string[];
  init?: boolean;
  recursive?: boolean;
}

export interface SubmoduleAdd {
  url: string;
  path: string;
  branch?: string;
}

export interface SparseCheckout {
  enabled: boolean;
  cone: boolean;
  /** Cone: folders, as `git sparse-checkout list`. */
  patterns: string[];
}

export interface WorktreeAdd {
  /** Absolute folder of the new worktree. */
  path: string;
  branch: string;
  new_branch?: string;
}

// Strand E: LFS.

export interface LfsPointer {
  oid: string;
  size: number;
}

export interface LfsFile {
  path: string;
  pointer: LfsPointer;
  downloaded: boolean;
  checked_out: boolean;
}

export interface LfsStatus {
  enabled: boolean;
  patterns: string[];
  files: LfsFile[];
  endpoint?: string;
}

export interface LfsProgress {
  direction: "download" | "upload";
  files_done: number;
  files: number;
  bytes_done: number;
  bytes: number;
  current?: string;
}

// Strand F: hooks and external tools.

export type HookName =
  | "pre-commit"
  | "prepare-commit-msg"
  | "commit-msg"
  | "post-commit"
  | "pre-merge-commit"
  | "post-merge"
  | "post-checkout"
  | "pre-push"
  | "pre-rebase"
  | "post-rewrite";

export interface HookEnvironment {
  hooks_path: string;
  /** The `sh` that runs hook scripts (Windows). */
  shell?: string;
  problem?: string;
}

export interface HookInfo {
  name: HookName;
  path: string;
  runnable: boolean;
}

export interface HookRun {
  id: string;
  name: HookName;
  started: number;
  duration_ms: number;
  exit_code?: number;
  output: string;
  action: string;
  cancelled: boolean;
}

/** One piece of the Tauri event `lockfile://output`: whole lines of the running command, masked. */
export interface LockfileOutput {
  /** Repository-relative path of the lockfile being regenerated. */
  path: string;
  data: string;
}

/** One line of the Tauri event `hooks://output`. */
export interface HookOutput {
  run: string;
  line: string;
  stderr: boolean;
}

export interface ExternalTool {
  kind: "diff" | "merge";
  name: string;
  command: string;
  configured: boolean;
}

export type OpenTarget = "terminal" | "folder" | "editor";

// Strand G: plugins and structure diff.

export interface PluginContribution {
  id: string;
  title: string;
  patterns: string[];
}

export interface PluginContributions {
  differ?: PluginContribution[];
  merger?: PluginContribution[];
}

export interface PluginInfo {
  id: string;
  name: string;
  version: string;
  api: number;
  description: string;
  license: string;
  enabled: boolean;
  bundled: boolean;
  contributes: PluginContributions;
  problem?: string;
}

export interface DifferChoice {
  plugin: string;
  differ: string;
  title: string;
}

export interface StructureDiffRequest {
  /** Absent: the working file. */
  from?: string;
  to?: string;
  path: string;
  differ?: DifferChoice;
}

export type StructureChange = "unchanged" | "added" | "removed" | "changed" | "moved" | "reformatted";

export interface LineRange {
  start: number;
  end: number;
}

export interface StructureNode {
  change: StructureChange;
  label: string;
  address: string;
  old?: LineRange;
  new?: LineRange;
  before?: string;
  after?: string;
  children?: StructureNode[];
  /** Detail hidden until asked for (a notebook's outputs). */
  hidden?: boolean;
}

export interface StructureDiff {
  path: string;
  plugin: string;
  differ: string;
  nodes: StructureNode[];
  /** Why the line diff is shown instead. */
  fallback?: string;
}

// Strand H: more hosts.

export type HostKind = "github" | "gitlab" | "bitbucket" | "azure" | "gitea";

export interface HostConfig {
  host: string;
  kind: HostKind;
  api: string;
}

export interface DetectedHost {
  kind: HostKind;
  host: string;
  api: string;
  project: string;
  has_token: boolean;
}

// ---- Wave 4 (interface commit): the public launch of Free. Field names as in Rust.

// Strand A: paste a Git command (`rpt_app::gitcmd`).

export type CommandKind = "read" | "write" | "unsupported" | "not-git";

export type CommandView =
  | { view: "graph"; rev?: string }
  | { view: "changes" }
  | { view: "commit"; rev: string }
  | { view: "diff"; from: string; to?: string; path?: string }
  | { view: "blame"; path: string; rev?: string }
  | { view: "rebase-editor"; onto: string };

export type CommandStep =
  | { step: "action"; action: GitAction }
  | { step: "stage"; paths: string[] }
  | { step: "unstage"; paths: string[] }
  | { step: "untrack"; paths: string[] }
  | { step: "clone"; request: CloneRequest }
  | { step: "view"; view: CommandView };

export interface FlagNote {
  flag: string;
  meaning: string;
}

export interface ParsedCommand {
  /** The words after shell splitting, starting with `git`. */
  argv: string[];
  kind: CommandKind;
  step?: CommandStep;
  summary: string;
  flags?: FlagNote[];
  /** RepoTailor's result equals `git`'s (refs, index, working files). */
  exact: boolean;
  difference?: string;
  /** Why it is not run. */
  reason?: string;
}

export interface CommandParse {
  input: string;
  commands: ParsedCommand[];
}

export interface CommandPlan {
  plan?: GitPlan;
  dry_run?: DryRun;
}

// Strand B: repository maintenance (`rpt_app::maintenance`).

export type BranchReason =
  | { reason: "merged"; into: string }
  | { reason: "gone"; upstream: string }
  | { reason: "stale"; days: number };

export interface BranchCandidate {
  name: string;
  tip: string;
  time: number;
  reasons: BranchReason[];
  upstream?: string;
  /** Commits on no other branch. */
  unique_commits: number;
}

export type KeptReason = "protected" | "current" | "checked-out";

export interface KeptBranch {
  name: string;
  why: KeptReason;
}

export interface BranchReport {
  default_branch?: string;
  candidates: BranchCandidate[];
  kept?: KeptBranch[];
}

export interface LargeFileQuery {
  min_bytes?: number;
  limit?: number;
}

export interface LargeBlob {
  oid: string;
  path: string;
  size: number;
  commit: string;
  time: number;
  in_head: boolean;
  lfs: boolean;
}

export interface LargeFiles {
  blobs: LargeBlob[];
  scanned_commits: number;
  truncated: boolean;
}

export type HealthSeverity = "info" | "warning" | "problem";

export type HealthFix =
  | { fix: "prune-snapshots" }
  | { fix: "download-lfs" }
  | { fix: "init-submodules" }
  | { fix: "set-upstream"; branch: string }
  | { fix: "finish-operation" }
  | { fix: "switch-branch" };

export interface HealthFinding {
  id: string;
  severity: HealthSeverity;
  title: string;
  detail: string;
  fix?: HealthFix;
}

export interface HealthReport {
  findings: HealthFinding[];
  objects: { loose: number; packs: number; bytes: number };
  own: { snapshots: number; operations: number; bytes: number };
}

export interface CleanupRequest {
  branches: string[];
}

// Strand C: the practice ground (`rpt_app::practice`).

export type LessonLevel = "beginner" | "intermediate" | "advanced";

export interface LessonInfo {
  id: string;
  title: string;
  summary: string;
  level: LessonLevel;
  minutes: number;
  tasks: number;
}

export interface PracticeTask {
  id: string;
  title: string;
  /** Markdown. */
  instructions: string;
  hint?: string;
  /** The Git command line(s) that solve it. */
  command?: string[];
  done: boolean;
}

export interface PracticeSession {
  lesson: string;
  title: string;
  /** A tab id. */
  worktree: string;
  started: number;
  tasks: PracticeTask[];
  finished: boolean;
}

export interface PracticeStarted {
  session: PracticeSession;
  tabs: RepoSet;
}

// Strand D: team rules (`rpt_app::team`, `.repotailor.yml`).

export type RuleLevel = "off" | "warn" | "block";

export interface TeamRules {
  version: number;
  protected: { branches: string[]; direct_commits: RuleLevel };
  commits: {
    convention: "none" | "conventional";
    level: RuleLevel;
    types?: string[];
    scopes?: string[];
    subject_max?: number;
    issue?: string;
    signoff: boolean;
    signed: boolean;
  };
  branches: { pattern?: string; level: RuleLevel };
  templates: { commit?: string; pull_request?: string };
  hooks?: { hook: string; run: string[] }[];
  ai: { enabled: boolean };
  /** The command that regenerates a conflicted lockfile, by kind (wave 7, strand E). */
  lockfiles?: Partial<Record<LockfileKind, string[]>>;
}

export interface RuleProblem {
  line?: number;
  severity: "warning" | "error";
  message: string;
}

export interface TeamRulesState {
  found: boolean;
  rules?: TeamRules;
  problems?: RuleProblem[];
  hooks_hash?: string;
  hooks_trusted: boolean;
}

export interface RuleViolation {
  /** The rule's key in the file (`commits.types`). */
  rule: string;
  level: RuleLevel;
  message: string;
}

// Strand E: the AI basics (`rpt_app::ai`).

export type ExplainTarget =
  | { what: "commit"; rev: string }
  | { what: "diff"; from: string; to?: string; path?: string }
  | { what: "working-copy"; paths?: string[] };

export type AiTask =
  | { task: "commit-message"; paths?: string[]; staged: boolean }
  | { task: "explain"; target: ExplainTarget };

export interface PromptRef {
  id: string;
  version: number;
}

export interface CommitMessageSuggestion {
  subject: string;
  body?: string;
}

export interface AiTaskResult {
  prompt: PromptRef;
  text: string;
  commit_message?: CommitMessageSuggestion;
  usage?: AiUsage;
}

export interface AiTaskEvent {
  id: string;
  event: AiEvent;
}

// ---- Wave 7 (interface commit). Rust: crates/rpt-terminal, crates/rpt-app/src/{groups,open,lockfile}.rs ----

// Strand A: the built-in terminal (`rpt_terminal`).

export interface TerminalSize {
  rows: number;
  cols: number;
}

export interface TerminalSpawn {
  /** Working tree the shell starts in (a tab id). */
  worktree: string;
  /** Overrides the user's shell; absent = `$SHELL` or the platform default. */
  shell?: string;
  size: TerminalSize;
}

/** The terminal page's choices, stored in `<config>/settings.json` (`rpt_app::workspace::TerminalSettings`). */
export interface TerminalSettings {
  enabled: boolean;
  /** Empty: the user's shell. */
  shell: string;
  /** 9 to 28; the core clamps. */
  font_size: number;
}

export interface TerminalSession {
  id: string;
  worktree: string;
  shell: string;
  size: TerminalSize;
  /** Start time, Unix seconds. */
  started: number;
  /** Absent while the shell runs, else its exit code (-1 after a signal). */
  exited?: number;
}

/** The Tauri event `terminal://event`. `data` is base64. */
export type TerminalEvent =
  | { kind: "output"; session: string; data: string }
  | { kind: "exit"; session: string; code: number }
  /** `.git` of the session's working tree changed: reload. */
  | { kind: "changed"; session: string };

// Strand D: "Open in RepoTailor" and `repotailor://` links (`rpt_app::open`).

export type DeepLink = { kind: "open"; path: string } | { kind: "clone"; url: string };

// Strand E: regenerate a conflicted lockfile (`rpt_app::lockfile`).

export type LockfileKind = "npm" | "cargo" | "yarn" | "pnpm" | "poetry" | "composer" | "bundler";

export interface RegeneratePlan {
  /** Repository-relative with a leading `/`. */
  path: string;
  kind: LockfileKind;
  /** Program and arguments; never passed to a shell. */
  command: string[];
  cwd: string;
  /** The command comes from `.repotailor.yml`. */
  overridden?: boolean;
}

/** Where "Back" goes (wave 8; Rust: `rpt_app::back::PreviousBranch`). */
export interface PreviousBranch {
  /** The branch name, or the short commit id when `detached`. */
  name: string;
  detached: boolean;
  /** What the switch goes to: the branch name or the full commit id. */
  target: string;
  /** The branch (or commit) is still there. */
  exists: boolean;
}

// ---- Wave 8 (interface commit). Rust: crates/rpt-app/src/{branches_overview,sync_overview,stats}.rs ----

// Strand B: the rows of the branch switcher (`rpt_app::branches_overview`).

export type BranchKind = "local" | "remote";

export interface LastCommit {
  /** Author time, seconds since the epoch. */
  unix: number;
  author: string;
}

export interface BranchOverview {
  /** Short name; a remote branch without a local counterpart reads `origin/feature/x`. */
  name: string;
  kind: BranchKind;
  upstream?: string;
  /** Commits the branch has that its upstream lacks (0 without upstream). */
  ahead: number;
  behind: number;
  /** Files in the parked changes of this branch; absent: nothing parked. */
  parked?: number;
  /** When `HEAD` was last moved to this branch (seconds); absent: never. */
  last_used?: number;
  last_commit: LastCommit;
  current: boolean;
  /** The branch `git switch -` goes to; at most one row, the first. */
  previous?: boolean;
}

// Strand D: remote versus local (`rpt_app::sync_overview`).

export interface CommitBrief {
  /** Full object id. */
  id: string;
  summary: string;
  author: string;
  unix: number;
}

export interface SyncOverview {
  /** The branch; empty while `HEAD` is detached. */
  branch: string;
  upstream?: string;
  ahead: number;
  behind: number;
  /** Commits only the upstream has, newest first, at most 200 (`SYNC_MAX_COMMITS`). */
  incoming: CommitBrief[];
  /** Commits only the branch has, newest first, at most 200. */
  outgoing: CommitBrief[];
  /** The merge base (full id). */
  base?: string;
  /** Paths (leading `/`) changed on both sides since the base; empty unless diverged. */
  touched_both: string[];
  /** When the upstream was last fetched (seconds); absent: never. */
  fetched_at?: number;
}

/** The most commits `SyncOverview` lists on each side; the rest is `ahead - outgoing.length`. */
export const SYNC_MAX_COMMITS = 200;

// Strand E: local statistics (`rpt_app::stats`).

export interface StatsQuery {
  /** Repository-relative path with a leading `/` (file or folder); absent: everything. */
  path?: string;
  since?: number;
  until?: number;
}

export interface DayCount {
  /** `YYYY-MM-DD` (UTC). */
  day: string;
  commits: number;
}

export interface ActivityStats {
  total: number;
  /** Days with commits, oldest first. */
  days: DayCount[];
  /** Monday first (UTC). */
  weekdays: number[];
  /** Hours 0 to 23 (UTC). */
  hours: number[];
  first?: number;
  last?: number;
}

export interface AuthorCount {
  name: string;
  email: string;
  commits: number;
}

/** Sorted by name, never by count (no ranking). */
export interface AuthorStats {
  total: number;
  authors: AuthorCount[];
}

export interface FileChurn {
  path: string;
  commits: number;
  added: number;
  removed: number;
  last_change: number;
}

/** Sorted by path. */
/** Commits per day of the last 28 days (UTC), oldest first, for the sparkline of a tab (V15). */
export interface TabActivity {
  total: number;
  days: number[];
}

export interface ChurnStats {
  files: FileChurn[];
  /** More commits matched than the core looks at (the newest 20 000); the numbers are of those. */
  truncated?: boolean;
}
