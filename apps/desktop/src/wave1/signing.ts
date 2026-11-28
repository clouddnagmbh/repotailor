// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand D: `SigningApi` on the Tauri commands `signing_*` (crates/rpt-app/src/signing.rs), and the
// kit's `GitApi.verify` on `git_verify`.

import type { GitApi } from "@tailor-kit/git-ui/api";
import type { SigningApi } from "@repotailor/ui/backend";

import type { Call } from "../backend";

export function signingApi(call: Call): SigningApi {
  return {
    capabilities: () => call("signing_capabilities"),
    gpgKeys: () => call("signing_gpg_keys"),
    allowedSigners: () => call("signing_allowed_signers"),
    allowSigner: (signer) => call("signing_allow_signer", { signer }),
    removeSigner: (principal, publicKey) => call("signing_remove_signer", { principal, publicKey }),
  };
}

/** The `GitApi` methods of this strand: `verify` checks commits of the active tab as `git
 *  verify-commit` does (`git_verify`, read-only). */
export function signingGit(call: Call): Partial<GitApi> {
  return {
    verify: (oids) => call("git_verify", { oids }),
  };
}
