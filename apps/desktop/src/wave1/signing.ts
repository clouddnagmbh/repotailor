// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Strand D: `SigningApi` on the Tauri commands `signing_*` (crates/gt-app/src/signing.rs), and the
// kit's `GitApi.verify` on `git_verify`.

import type { GitApi } from "@tailor-kit/git-ui/api";
import type { SigningApi } from "@gittailor/ui/backend";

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

/** The `GitApi` methods of this strand. Interface commit: none wired (`verify` -> `git_verify`
 *  with `{ oids }` comes with the strand, together with its entry in the refusing test). */
export function signingGit(_call: Call): Partial<GitApi> {
  return {};
}
