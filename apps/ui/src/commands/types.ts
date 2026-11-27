// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// TypeScript side of the command layer (crates/gt-app). Every type here has a fixture in
// contract.generated.ts, written from the real Rust serde JSON by the contract test.

import type { GitIdentity } from "@tailor-kit/git-ui/types";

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
