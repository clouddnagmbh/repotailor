// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `SigningApi` (wave 1, strand D): no `gpg`, no signers. Writes are refused until the
// strand fills this in.

import { BackendError, type SigningApi } from "../backend";

const refuse = (what: string) => (): Promise<never> =>
  Promise.reject(new BackendError("unsupported", `${what} is not available yet (wave 1, strand D)`));

export class MockSigning implements SigningApi {
  capabilities: SigningApi["capabilities"] = async () => ({ allowed_signers_file: "~/.ssh/allowed_signers" });
  gpgKeys: SigningApi["gpgKeys"] = async () => [];
  allowedSigners: SigningApi["allowedSigners"] = async () => [];
  allowSigner: SigningApi["allowSigner"] = refuse("signing_allow_signer");
  removeSigner: SigningApi["removeSigner"] = refuse("signing_remove_signer");
}
