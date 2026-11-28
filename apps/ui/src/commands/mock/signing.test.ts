// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Strand D: the mock signing follows the rules of `rpt_sign::Service` (allowed signers) and gives
// every badge state on the demo graph; every state has a badge in plain words (D-5).

import { describe, expect, it } from "vitest";

import { signatureBadge } from "../../extensions/signing-state.svelte";
import { MockBackend } from "../mock";
import { MOCK_SIGNATURE_STATES } from "./signing";

const KEY = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFF3l5NTlUeKI4ovvgHnzfjLDNAB43IEVM+cxni1m2+O";

describe("MockSigning", () => {
  it("adds once, removes what is there, refuses what is not a key", async () => {
    const { signing } = new MockBackend();
    expect(await signing.capabilities()).toEqual({ allowed_signers_file: "~/.ssh/allowed_signers" });
    expect(await signing.allowSigner({ principal: "ada@example.com", public_key: `${KEY} laptop` })).toEqual([
      { principal: "ada@example.com", public_key: KEY },
    ]);
    expect(await signing.allowSigner({ principal: "ada@example.com", public_key: KEY })).toHaveLength(1);
    await expect(signing.allowSigner({ principal: "ada@example.com", public_key: "nope" })).rejects.toMatchObject({ kind: "invalid" });
    await expect(signing.allowSigner({ principal: " ", public_key: KEY })).rejects.toMatchObject({ kind: "invalid" });
    await expect(signing.removeSigner("bob@example.com", KEY)).rejects.toMatchObject({ kind: "not-found" });
    expect(await signing.removeSigner("ada@example.com", KEY)).toEqual([]);
  });

  it("verify gives the demo states in graph order", async () => {
    const backend = new MockBackend();
    const page = await backend.git.graph({ skip: 0, limit: 100 });
    const oids = page.commits.map((c) => c.oid);
    const checks = await backend.git.verify(oids);
    expect(checks.map((c) => c.state)).toEqual(oids.map((_, i) => MOCK_SIGNATURE_STATES[i % MOCK_SIGNATURE_STATES.length]));
    expect(checks[0]).toMatchObject({ state: "good", kind: "ssh", signer: "ada@example.com" });
  });
});

describe("signature badges", () => {
  it("say each state in plain words", () => {
    const label = (state: Parameters<typeof signatureBadge>[0]) => signatureBadge(state).label;
    expect(label(undefined)).toBe("Checking signature…");
    expect(label({ oid: "a", state: "good", signer: "ada@example.com" })).toBe("Valid signature");
    expect(label({ oid: "a", state: "untrusted" })).toBe("Signed, not trusted");
    expect(label({ oid: "a", state: "bad" })).toBe("Invalid signature");
    expect(label({ oid: "a", state: "unknown-key" })).toBe("Unknown key");
    expect(label({ oid: "a", state: "unsigned" })).toBe("Not signed");
    expect(label({ oid: "a", state: "unverified" })).toBe("Signed, not checked");
    expect(label({ oid: "a", state: "expired" })).toBe("Expired key");
    expect(signatureBadge({ oid: "a", state: "good", signer: "ada@example.com" }).explanation).toContain("ada@example.com");
    expect(signatureBadge({ oid: "a", state: "untrusted", kind: "ssh" }).explanation).toContain("allowed signers");
  });
});
