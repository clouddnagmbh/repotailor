// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock's SSH rules repeat the Rust cases of crates/rpt-ssh/tests/{keys,known_hosts}.rs.

import { describe, expect, it } from "vitest";

import { BackendError } from "../commands/backend";
import { MockSsh } from "../commands/mock/ssh";
import type { SshKeyRequest } from "../commands/types";

const request = (name: string, passphrase?: string): SshKeyRequest => ({
  name,
  kind: "ed25519",
  comment: `${name}@test`,
  remember: passphrase !== undefined,
  ...(passphrase !== undefined ? { passphrase } : {}),
});

describe("MockSsh", () => {
  it("generates with a fingerprint and refuses bad or taken names", async () => {
    const ssh = new MockSsh();
    const key = await ssh.generateKey(request("id_work"));
    expect(key.id).toMatch(/^SHA256:[A-Za-z0-9+/]{43}$/);
    expect(key.public_key.startsWith("ssh-ed25519 AAAA")).toBe(true);
    expect(key.encrypted).toBe(false);
    for (const bad of ["", "../escape", "a/b", ".hidden", "x.pub", "known_hosts", "config"]) {
      await expect(ssh.generateKey(request(bad))).rejects.toBeInstanceOf(BackendError);
    }
    await expect(ssh.generateKey(request("id_work"))).rejects.toThrow(/already exists/);
    const locked = await ssh.generateKey(request("id_locked", "words"));
    expect(locked.encrypted && locked.passphrase_saved).toBe(true);
    expect((await ssh.keys()).map((k) => k.name)).toEqual(["id_locked", "id_work"]);
  });

  it("deletes through the trash and restores", async () => {
    const ssh = new MockSsh();
    const key = await ssh.generateKey(request("id_gone"));
    await ssh.deleteKey(key.id);
    expect(await ssh.keys()).toEqual([]);
    await expect(ssh.deleteKey(key.id)).rejects.toThrow();
    await ssh.generateKey(request("id_gone"));
    await expect(ssh.restoreKey(key.id)).rejects.toThrow(/exists again/);
    const other = (await ssh.keys())[0]!;
    await ssh.deleteKey(other.id);
    expect(await ssh.restoreKey(key.id)).toEqual(key);
    await expect(ssh.restoreKey(key.id)).rejects.toThrow();
  });

  it("checks the passphrase before keeping it", async () => {
    const ssh = new MockSsh();
    const key = await ssh.generateKey({ ...request("id_ec", "right"), remember: false });
    expect(key.passphrase_saved).toBe(false);
    await expect(ssh.setPassphrase(key.id, "wrong")).rejects.toThrow(/not the passphrase/);
    await ssh.setPassphrase(key.id, "right");
    expect((await ssh.keys())[0]!.passphrase_saved).toBe(true);
    await ssh.forgetPassphrase(key.id);
    expect((await ssh.keys())[0]!.passphrase_saved).toBe(false);
    const plain = await ssh.generateKey(request("id_plain"));
    await expect(ssh.setPassphrase(plain.id, "x")).rejects.toThrow(/no passphrase/);
  });

  it("imports by path and refuses what is no private key", async () => {
    const ssh = new MockSsh();
    expect((await ssh.importKey("/elsewhere/laptop_key")).name).toBe("laptop_key");
    expect((await ssh.importKey("")).name).toBe("id_imported");
    await expect(ssh.importKey("/elsewhere/laptop_key")).rejects.toThrow(/already exists/);
    await expect(ssh.importKey("/elsewhere/id_rsa.pub")).rejects.toThrow(/not a private SSH key/);
  });

  it("asks about hosts: always adds a new host, a changed key cannot be trusted always", async () => {
    const ssh = new MockSsh();
    const asked = ssh.ask({ host: "forge.example", key_type: "ssh-ed25519", fingerprint: "SHA256:new", problem: "unknown" });
    const [prompt] = await ssh.pendingHostKeys();
    await ssh.answerHostKey(prompt!.id, "trust-always");
    expect(await asked).toBe("trust-always");
    expect((await ssh.knownHosts()).map((h) => h.host)).toEqual(["forge.example"]);
    await expect(ssh.answerHostKey(prompt!.id, "reject")).rejects.toThrow(/no longer open/);

    const changed = ssh.ask({
      host: "forge.example",
      key_type: "ssh-ed25519",
      fingerprint: "SHA256:other",
      problem: "changed",
      previous_fingerprint: "SHA256:new",
    });
    const [second] = await ssh.pendingHostKeys();
    await ssh.answerHostKey(second!.id, "trust-always");
    expect(await changed).toBe("reject");
    expect(await ssh.knownHosts()).toHaveLength(1);
    await ssh.removeKnownHost("forge.example");
    expect(await ssh.knownHosts()).toEqual([]);
    await expect(ssh.removeKnownHost("forge.example")).rejects.toThrow();
  });
});
