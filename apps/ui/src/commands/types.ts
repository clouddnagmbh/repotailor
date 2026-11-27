// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// TypeScript side of the command layer (crates/gt-app). Every type here has a fixture in
// contract.generated.ts, written from the real Rust serde JSON by the contract test.

import type {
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

/** The kit's finding of the secret scanner (`tk_scan::Finding`), re-exported for the contract. */
export type { SecretFinding };

/** One open repository or worktree (`gt_app::RepoTab`). */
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

/** Open tabs in order and the active one (`gt_app::RepoSet`); `active` is null only when empty. */
export interface RepoSet {
  tabs: RepoTab[];
  active: string | null;
}

/** Error of the command layer (`gt_app::AppError`). */
export type AppError =
  | { kind: "not-found"; message: string }
  | { kind: "invalid"; message: string }
  | { kind: "io"; message: string }
  /** A Git operation failed or was refused (`GitError`, seam N7). */
  | { kind: "git"; message: string }
  /** A remote needs credentials; `message` is the host. */
  | { kind: "git-auth"; message: string }
  | { kind: "unsupported"; message: string };

// ---- Wave 1 (interface commit). Rust: crates/gt-app/src/{ssh,profiles,signing,workspace}.rs ----

// Strand A: SSH.

export type SshKeyKind = "ed25519" | "rsa" | "ecdsa";

/** A private key file in `~/.ssh` (`gt_app::ssh::SshKey`). */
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

// ---- Wave 2 (interface commit). Rust: crates/gt-app/src/{oplog,timemachine,undo,dryrun,radar,parking,rescue}.rs ----

// Strand A: operation log and time machine.

export type OperationSource = "app" | "cli" | "mcp";

/** One finished operation (`gt_app::oplog::Operation`, `operation.json` on `refs/gittailor/oplog`).
 *  `action` is a `GitAction` tag or one of GitTailor's own (`stage`, `restore`, `undo`, `redo`,
 *  `accept-dry-run`, `switch-parked`, `rescue-secret`, …); unknown ones are shown by `summary`. */
export interface Operation {
  id: string;
  action: string;
  summary: string;
  time: number;
  source: OperationSource;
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

/** An operation that did not finish (`.git/gittailor/pending.json` was found). */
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
  /** `refs/gittailor/snapshots/<worktree>/<id>`. */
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

/** `.git/gittailor/config`, `[timeMachine]`. */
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
  /** `refs/gittailor/parked/<worktree>/<branch, escaped>`. */
  reference: string;
  commit: string;
  base: string;
  time: number;
  files: string[];
  orphaned: boolean;
}

/** `.git/gittailor/config`, `[parking]`. */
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
