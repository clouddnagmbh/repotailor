// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `SshApi` (wave 1, strand A) with the rules of `rpt-ssh` (crates/rpt-ssh/src/service.rs):
// `~/.ssh` and `known_hosts` in memory, an empty agent, deleting a key moves it to the trash and
// `restoreKey` brings it back, a passphrase is only accepted for an encrypted key and never shown
// again. `ask` puts a host-key question in the queue, as a connection would.

import { BackendError, type SshApi } from "../backend";
import type { HostKeyDecision, HostKeyPrompt, KnownHost, SshKey, SshKeyKind } from "../types";

const HOME = "/Users/demo/.ssh";
const RESERVED = /^(known_hosts.*|authorized_keys.*|config|environment|allowed_signers)$/;

/** A stable fake `SHA256:` fingerprint (43 base64 characters) for `seed`. */
export function mockFingerprint(seed: string): string {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  let h = 2166136261;
  let out = "";
  for (let i = 0; out.length < 43; i++) {
    h ^= seed.charCodeAt(i % Math.max(seed.length, 1)) + i;
    h = Math.imul(h, 16777619) >>> 0;
    out += alphabet[h % 64];
  }
  return `SHA256:${out}`;
}

function checkName(name: string): void {
  const plain = /^[A-Za-z0-9_.@-]{1,128}$/.test(name);
  if (!plain || name.startsWith(".") || name.endsWith(".pub") || RESERVED.test(name)) {
    throw new BackendError(
      "invalid",
      `"${name}" cannot be the name of a key file: use letters, digits, '-', '_' or '.', not starting with '.' and not ending in .pub`,
    );
  }
}

const typeOf: Record<SshKeyKind, string> = { ed25519: "ssh-ed25519", rsa: "ssh-rsa", ecdsa: "ecdsa-sha2-nistp256" };

export class MockSsh implements SshApi {
  #keys: SshKey[] = [];
  #trash = new Map<string, SshKey>();
  #passphrases = new Map<string, string>();
  /** The passphrase each encrypted key was created with (the "file"). */
  #locks = new Map<string, string>();
  #hosts: KnownHost[] = [];
  #pending: { prompt: HostKeyPrompt; answer: (d: HostKeyDecision) => void }[] = [];
  #seq = 0;

  #make(name: string, kind: SshKeyKind, comment: string, encrypted: boolean): SshKey {
    const id = mockFingerprint(`${name}:${kind}:${comment}:${++this.#seq}`);
    const body = id.slice(7).replace(/[+/]/g, "A");
    return {
      id,
      name,
      path: `${HOME}/${name}`,
      kind,
      comment,
      public_key: `${typeOf[kind]} AAAA${body} ${comment}`.trim(),
      encrypted,
      in_agent: false,
      passphrase_saved: false,
    };
  }

  #find(id: string): SshKey {
    const key = this.#keys.find((k) => k.id === id);
    if (!key) throw new BackendError("not-found", `no key with fingerprint ${id} in ${HOME}`);
    return key;
  }

  #view(key: SshKey): SshKey {
    return { ...key, passphrase_saved: key.encrypted && this.#passphrases.has(key.id) };
  }

  #add(key: SshKey): SshKey {
    if (this.#keys.some((k) => k.name === key.name)) {
      throw new BackendError("invalid", `${HOME}/${key.name} already exists: choose another name`);
    }
    this.#keys.push(key);
    this.#keys.sort((a, b) => a.name.localeCompare(b.name));
    return this.#view(key);
  }

  keys: SshApi["keys"] = async () => this.#keys.map((k) => this.#view(k));
  agent: SshApi["agent"] = async () => ({ source: "none", fingerprints: [] });

  generateKey: SshApi["generateKey"] = async (request) => {
    checkName(request.name);
    const passphrase = request.passphrase ?? "";
    const key = this.#make(request.name, request.kind, request.comment, passphrase !== "");
    this.#add(key);
    if (passphrase !== "") {
      this.#locks.set(key.id, passphrase);
      if (request.remember) this.#passphrases.set(key.id, passphrase);
    }
    return this.#view(key);
  };

  /** `path`'s last segment is the key's name; an empty path is the picker choosing
   *  `~/Downloads/id_imported`. A `.pub` file or one called `notes…` is not a private key. */
  importKey: SshApi["importKey"] = async (path) => {
    const chosen = path === "" ? "/Users/demo/Downloads/id_imported" : path;
    const name = chosen.split(/[\\/]/).pop() ?? "";
    if (name === "" || name.endsWith(".pub") || name.startsWith("notes")) {
      throw new BackendError("invalid", `${chosen} is not a private SSH key RepoTailor can use`);
    }
    checkName(name);
    return this.#add(this.#make(name, "ed25519", `imported from ${chosen}`, false));
  };

  deleteKey: SshApi["deleteKey"] = async (id) => {
    const key = this.#find(id);
    this.#keys = this.#keys.filter((k) => k !== key);
    this.#trash.set(id, key);
  };

  restoreKey: SshApi["restoreKey"] = async (id) => {
    const key = this.#trash.get(id);
    if (!key) throw new BackendError("not-found", `the key ${id} is not in the trash`);
    if (this.#keys.some((k) => k.name === key.name)) {
      throw new BackendError("invalid", `${key.path} exists again: move it away before restoring`);
    }
    this.#trash.delete(id);
    return this.#add(key);
  };

  setPassphrase: SshApi["setPassphrase"] = async (id, passphrase) => {
    const key = this.#find(id);
    if (!key.encrypted) throw new BackendError("invalid", `${key.name} has no passphrase`);
    if (this.#locks.get(id) !== passphrase) {
      throw new BackendError("invalid", `this is not the passphrase of ${key.name}`);
    }
    this.#passphrases.set(id, passphrase);
  };

  forgetPassphrase: SshApi["forgetPassphrase"] = async (id) => {
    this.#passphrases.delete(id);
  };

  knownHosts: SshApi["knownHosts"] = async () => this.#hosts.map((h) => ({ ...h }));

  removeKnownHost: SshApi["removeKnownHost"] = async (host) => {
    const before = this.#hosts.length;
    this.#hosts = this.#hosts.filter((h) => h.host !== host);
    if (this.#hosts.length === before) throw new BackendError("not-found", `${host} is not in ${HOME}/known_hosts`);
  };

  pendingHostKeys: SshApi["pendingHostKeys"] = async () => this.#pending.map((p) => ({ ...p.prompt }));

  answerHostKey: SshApi["answerHostKey"] = async (id, decision) => {
    const open = this.#pending.find((p) => p.prompt.id === id);
    if (!open) throw new BackendError("not-found", "this host-key question is no longer open (answered or timed out)");
    this.#pending = this.#pending.filter((p) => p !== open);
    open.answer(decision);
  };

  /** What a connection does on a new or changed host: resolves with the decision that counts.
   *  "trust-always" on a new host adds it to `known_hosts`; on a changed one it is a rejection. */
  ask(prompt: Omit<HostKeyPrompt, "id">): Promise<HostKeyDecision> {
    const full: HostKeyPrompt = { ...prompt, id: `hk-${++this.#seq}` };
    return new Promise((resolve) => {
      this.#pending.push({
        prompt: full,
        answer: (d) => {
          if (d === "trust-always" && full.problem === "unknown") {
            this.#hosts.push({ host: full.host, key_type: full.key_type, fingerprint: full.fingerprint, hashed: false });
          }
          resolve(d === "trust-always" && full.problem === "changed" ? "reject" : d);
        },
      });
    });
  }
}
