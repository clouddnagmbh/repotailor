// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `SigningApi` (wave 1, strand D), same rules as `rpt_sign::Service`: no `gpg` (GPG off,
// SSH works), allowed signers in memory (one line per principal and key, adding twice changes
// nothing, removing what is not there is `not-found`, a public key must look like one). With a
// mock Git, its `verify` answers demo states so every badge can be seen: the commits of the
// graph, newest first, are good, untrusted, bad, unknown key and not signed, in turn.

import type { MockGit } from "@tailor-kit/git-ui/mock";
import type { GitSignatureCheck, GitSignatureState } from "@tailor-kit/git-ui/types";

import { BackendError, type SigningApi } from "../backend";
import type { AllowedSigner } from "../types";

/** The demo states, in graph order. */
export const MOCK_SIGNATURE_STATES: readonly GitSignatureState[] = ["good", "untrusted", "bad", "unknown-key", "unsigned"];

const KEY = /^(ssh-(ed25519|rsa|dss)|ecdsa-sha2-nistp(256|384|521)|sk-[a-z0-9@.-]+) [A-Za-z0-9+/]+=*$/;

const normalKey = (key: string) => key.trim().split(/\s+/).slice(0, 2).join(" ");

export class MockSigning implements SigningApi {
  #signers: AllowedSigner[] = [];

  constructor(git?: MockGit) {
    if (git) {
      git.verify = async (oids) => {
        const page = await git.graph({ skip: 0, limit: 10_000 });
        const order = page.commits.map((c) => c.oid);
        const out: GitSignatureCheck[] = [];
        for (const rev of oids) {
          const oid = await git.revParse(rev);
          const i = order.indexOf(oid);
          out.push(demo(oid, i < 0 ? "unsigned" : MOCK_SIGNATURE_STATES[i % MOCK_SIGNATURE_STATES.length]!));
        }
        return out;
      };
    }
  }

  capabilities: SigningApi["capabilities"] = async () => ({ allowed_signers_file: "~/.ssh/allowed_signers" });
  gpgKeys: SigningApi["gpgKeys"] = async () => [];
  allowedSigners: SigningApi["allowedSigners"] = async () => this.#signers.map((s) => ({ ...s }));

  allowSigner: SigningApi["allowSigner"] = async (signer) => {
    const principal = signer.principal.trim();
    const key = normalKey(signer.public_key);
    if (!principal || /["\n\r]/.test(principal)) {
      throw new BackendError(
        "invalid",
        "The principal is the email address (or name) whose signatures this key may make; it cannot be empty or contain quotes or line breaks.",
      );
    }
    if (!KEY.test(key)) {
      throw new BackendError("invalid", 'That is not an SSH public key. Paste one line like "ssh-ed25519 AAAA… comment" (the contents of the .pub file).');
    }
    if (!this.#signers.some((s) => s.principal === principal && s.public_key === key)) {
      this.#signers.push({ principal, public_key: key });
    }
    return this.allowedSigners();
  };

  removeSigner: SigningApi["removeSigner"] = async (principal, publicKey) => {
    const key = normalKey(publicKey);
    const before = this.#signers.length;
    this.#signers = this.#signers.filter((s) => !(s.principal === principal.trim() && s.public_key === key));
    if (this.#signers.length === before) {
      throw new BackendError("not-found", `${principal} with that key is not in ~/.ssh/allowed_signers`);
    }
    return this.allowedSigners();
  };
}

function demo(oid: string, state: GitSignatureState): GitSignatureCheck {
  switch (state) {
    case "good":
      return { oid, state, kind: "ssh", signer: "ada@example.com", key: "SHA256:Ada6pX3l0mzVb0p1Yq8m2dU6p5GQ0hC3vX4rT9wZt1E" };
    case "untrusted":
      return { oid, state, kind: "ssh", key: "SHA256:Eve0zQ7kq2Lr9cN1mB4vT6xY8wP3sF5hJ7gD2aK0uIo" };
    case "bad":
      return { oid, state, kind: "ssh", key: "SHA256:Ada6pX3l0mzVb0p1Yq8m2dU6p5GQ0hC3vX4rT9wZt1E" };
    case "unknown-key":
      return { oid, state, kind: "gpg", key: "DEMO0000DEMO0000" };
    default:
      return { oid, state };
  }
}
