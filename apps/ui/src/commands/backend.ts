// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The one boundary between the UI and the core. Two implementations: Tauri (apps/desktop) and
// the mock (./mock.ts, used by apps/dev and the unit tests). There is no web
// backend (decided 2026-11-25). The Git part is the `GitHostBackend` of `@tailor-kit/git-ui`
// (seam N6): `git`, `repositories` and `review`. The AI part joins later.

import type { GitHostBackend } from "@tailor-kit/git-ui/api";

import type { GitAction, GitDiff, GitRepoSummary } from "@tailor-kit/git-ui/types";

import type {
  AllowedSigner,
  AppError,
  CloneRequest,
  CommitFinding,
  ConflictRadar,
  DryRun,
  FetchIssue,
  GpgKey,
  HostKeyDecision,
  HostKeyPrompt,
  KnownHost,
  OperationResult,
  OutgoingScan,
  ParkedChanges,
  ParkingSettings,
  Profile,
  ProfileList,
  RepoSet,
  RepoTab,
  Recovery,
  RecoveryChoice,
  RescueRequest,
  ResolvedProfile,
  RestorePoint,
  SigningCapabilities,
  Snapshot,
  SshAgentStatus,
  SshKey,
  SshKeyRequest,
  SwitchOutcome,
  SyncSettings,
  TimeMachineSettings,
  TimelinePage,
  TimelineQuery,
  UndoState,
  WorktreeInfo,
} from "./types";

/** The repository tabs (wave 0, strand G2). Every call returns the whole set afterwards. */
export interface RepositoryTabsApi {
  list(): Promise<RepoSet>;
  /** Asks for a folder with the shell's own picker (it runs outside the webview) and opens the
   *  working tree that contains it. Cancelling returns the set unchanged. */
  pick(): Promise<RepoSet>;
  /** Opens the working tree that contains `path` and activates it. */
  open(path: string): Promise<RepoSet>;
  activate(id: string): Promise<RepoSet>;
  close(id: string): Promise<RepoSet>;
  reorder(id: string, to: number): Promise<RepoSet>;
}

/** SSH keys, agent and known hosts (wave 1, strand A; Rust: `gt_app::ssh::SshService`). Keys and
 *  `known_hosts` are the files of `~/.ssh`; passphrases live in the keychain and never cross this
 *  boundary again. Fetch, clone and push over SSH go through `git`; when a host is new or changed
 *  they wait for `answerHostKey` (the UI polls `pendingHostKeys` while a remote action runs). */
export interface SshApi {
  keys(): Promise<SshKey[]>;
  agent(): Promise<SshAgentStatus>;
  generateKey(request: SshKeyRequest): Promise<SshKey>;
  /** Copies the key file at `path` into `~/.ssh`. */
  importKey(path: string): Promise<SshKey>;
  /** Moves the key files to the trash folder; `restoreKey` brings them back. */
  deleteKey(id: string): Promise<void>;
  restoreKey(id: string): Promise<SshKey>;
  setPassphrase(id: string, passphrase: string): Promise<void>;
  forgetPassphrase(id: string): Promise<void>;
  knownHosts(): Promise<KnownHost[]>;
  removeKnownHost(host: string): Promise<void>;
  pendingHostKeys(): Promise<HostKeyPrompt[]>;
  answerHostKey(id: string, decision: HostKeyDecision): Promise<void>;
}

/** Identities with rules (wave 1, strand E; Rust: `gt_app::profiles::ProfilesService`). The
 *  global Git configuration is never written. `resolve` and `assign` act on the active tab. */
export interface ProfilesApi {
  list(): Promise<ProfileList>;
  save(profile: Profile): Promise<ProfileList>;
  delete(id: string): Promise<ProfileList>;
  setDefault(id: string | null): Promise<ProfileList>;
  /** Chooses a profile for the active repository; `null`: back to the rules. With `once`, only
   *  for the next commit (kept in memory, nothing is written; the commit ends it). */
  assign(id: string | null, once?: boolean): Promise<ResolvedProfile>;
  /** The profile that applies to the active repository, and why. */
  resolve(): Promise<ResolvedProfile>;
}

/** Signing capabilities and the trusted signers (wave 1, strand D; Rust:
 *  `gt_app::signing::SigningService`). Checking commits is `git.verify` of the kit. */
export interface SigningApi {
  capabilities(): Promise<SigningCapabilities>;
  gpgKeys(): Promise<GpgKey[]>;
  allowedSigners(): Promise<AllowedSigner[]>;
  allowSigner(signer: AllowedSigner): Promise<AllowedSigner[]>;
  removeSigner(principal: string, publicKey: string): Promise<AllowedSigner[]>;
}

/** What the tab bar and the sidebar show beyond the tabs (wave 1, strand C; Rust:
 *  `gt_app::workspace::WorkspaceService`). `id` is a tab id. */
export interface WorkspaceApi {
  summary(id: string): Promise<GitRepoSummary>;
  worktrees(id: string): Promise<WorktreeInfo[]>;
  /** Repositories opened before, newest first (the quick switcher); folders that are gone are left out. */
  recent(): Promise<RepoTab[]>;
  /** Open repositories whose last background fetch failed. */
  fetchIssues(): Promise<FetchIssue[]>;
  syncSettings(): Promise<SyncSettings>;
  setSyncSettings(settings: SyncSettings): Promise<SyncSettings>;
  /** Clones and opens the result as a tab. */
  clone(request: CloneRequest): Promise<RepoSet>;
  /** Folder picker, `git init`, opened as a tab; cancelling returns the set unchanged. */
  init(): Promise<RepoSet>;
}

// ---- Wave 2 (interface commit): the safety net. Every method acts on the active tab. ----

/** The time machine (wave 2, strand A; Rust: `gt_app::timemachine::TimeMachineService`):
 *  operations and snapshots in one timeline, restoring any point, recovery after a crash. */
export interface TimeMachineApi {
  timeline(query: TimelineQuery): Promise<TimelinePage>;
  /** A snapshot now (reason `manual`). */
  snapshot(): Promise<Snapshot>;
  /** What restoring would change (reads only). */
  restorePlan(point: RestorePoint): Promise<DryRun>;
  /** Restores as an operation (snapshot before, undoable). */
  restore(point: RestorePoint): Promise<OperationResult>;
  settings(): Promise<TimeMachineSettings>;
  setSettings(settings: TimeMachineSettings): Promise<TimeMachineSettings>;
  /** The operation the last run did not finish, if any. */
  recovery(): Promise<Recovery | null>;
  resolveRecovery(choice: RecoveryChoice): Promise<OperationResult | null>;
  /** One working file from now to the point (line diff; reads only). */
  fileDiff(point: RestorePoint, path: string): Promise<GitDiff>;
}

/** Undo and redo of every operation (wave 2, strand B; Rust: `gt_app::undo::UndoService`). */
export interface UndoApi {
  state(): Promise<UndoState>;
  undo(id: string): Promise<OperationResult>;
  redo(id: string): Promise<OperationResult>;
}

/** Dry runs in memory (wave 2, strand C; Rust: `gt_app::dryrun::DryRunService`). Running and
 *  discarding change nothing in the repository; `accept` reproduces the preview exactly. */
export interface DryRunApi {
  run(action: GitAction): Promise<DryRun>;
  fileDiff(id: string, path: string): Promise<GitDiff>;
  accept(id: string): Promise<OperationResult>;
  discard(id: string): Promise<void>;
}

/** The conflict radar (wave 2, strand D; Rust: `gt_app::radar::ConflictRadarService`). Read-only,
 *  in memory, no network of its own. */
export interface ConflictRadarApi {
  get(): Promise<ConflictRadar>;
  refresh(): Promise<ConflictRadar>;
}

/** Switching without a stash (wave 2, strand E; Rust: `gt_app::parking::ParkingService`). */
export interface ParkingApi {
  list(): Promise<ParkedChanges[]>;
  switch(target: string): Promise<SwitchOutcome>;
  unpark(branch: string): Promise<OperationResult>;
  /** Keeps a snapshot of them first. */
  drop(branch: string): Promise<ParkedChanges[]>;
  settings(): Promise<ParkingSettings>;
  setSettings(settings: ParkingSettings): Promise<ParkingSettings>;
}

/** Secret protection (wave 2, strand F; Rust: `gt_app::rescue::SecretProtectionService`). The
 *  secret itself never crosses this boundary. */
export interface SecretProtectionApi {
  scanOutgoing(): Promise<OutgoingScan>;
  scanHistory(): Promise<CommitFinding[]>;
  rescuePlan(request: RescueRequest): Promise<DryRun>;
  rescue(request: RescueRequest): Promise<OperationResult>;
}

/** The repository tabs plus what the Git views call (`git`, `repositories`, `review`, `kind`).
 *  The real Git core arrives with the gate point G-11; until then the Tauri backend rejects
 *  every Git call and only the mock answers. */
export interface Backend extends GitHostBackend {
  /** "tauri" or "mock", for diagnostics only. */
  readonly kind: "tauri" | "mock";
  readonly tabs: RepositoryTabsApi;
  readonly ssh: SshApi;
  readonly profiles: ProfilesApi;
  readonly signing: SigningApi;
  readonly workspace: WorkspaceApi;
  readonly timeMachine: TimeMachineApi;
  readonly undo: UndoApi;
  readonly dryRun: DryRunApi;
  readonly radar: ConflictRadarApi;
  readonly parking: ParkingApi;
  readonly secrets: SecretProtectionApi;
}

const APP_ERROR_KINDS: readonly AppError["kind"][] = ["not-found", "invalid", "io", "git", "git-auth", "unsupported"];

/** A rejected backend call: the command layer's error, or `shell` for anything else (a Tauri
 *  error string, a broken invocation). */
export class BackendError extends Error {
  constructor(
    readonly kind: AppError["kind"] | "shell",
    message: string,
  ) {
    super(message);
    this.name = "BackendError";
  }

  /** Turns whatever a call rejected with into a `BackendError`. */
  static from(e: unknown): BackendError {
    if (e instanceof BackendError) return e;
    if (typeof e === "object" && e !== null && "kind" in e && "message" in e) {
      const { kind, message } = e as { kind: unknown; message: unknown };
      if (typeof message === "string" && typeof kind === "string" && APP_ERROR_KINDS.includes(kind as AppError["kind"])) {
        return new BackendError(kind as AppError["kind"], message);
      }
    }
    return new BackendError("shell", e instanceof Error ? e.message : String(e));
  }
}
