// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `ProfilesApi` (wave 1, strand E): same rules as `rpt_app::profiles` (the cases of
// crates/rpt-app/tests/profiles.rs are repeated in mock.test.ts), all in memory. It also makes the
// mock Git's `identity()` what the commit form asks: the profile's identity, else the Git
// configuration's, else nothing (the form then asks, it never guesses).

import type { GitApi } from "@tailor-kit/git-ui/api";

import { BackendError, type ProfilesApi } from "../backend";
import type { Profile, ProfileList, ProfileRule, ResolvedProfile } from "../types";

/** What the mock needs from the rest of the backend. */
export interface ProfilesEnv {
  /** The active working tree, if a repository is open. */
  activeId(): string | null;
  /** The mock Git: its remotes feed the rules, its `identity` is the Git configuration's. */
  git: Pick<GitApi, "remotes" | "identity" | "setIdentity" | "commit" | "commitStaged">;
}

/** Host and owner of a remote URL, lower case; `null` for local paths (`parse_remote`). */
export function parseRemote(url: string): { host: string; owner?: string } | null {
  url = url.trim();
  let authority: string;
  let path: string;
  const scheme = url.indexOf("://");
  if (scheme >= 0) {
    const rest = url.slice(scheme + 3);
    const slash = rest.indexOf("/");
    authority = slash < 0 ? rest : rest.slice(0, slash);
    path = slash < 0 ? "" : rest.slice(slash + 1);
  } else {
    const colon = url.indexOf(":");
    if (colon < 0) return null;
    const left = url.slice(0, colon);
    if (left.includes("/") || left.includes("\\") || left.length === 1) return null;
    authority = left;
    path = url.slice(colon + 1);
  }
  let host = authority.slice(authority.lastIndexOf("@") + 1);
  host = host.startsWith("[") ? host.slice(1, host.indexOf("]")) : host.split(":")[0]!;
  if (!host) return null;
  const segments = path.split("/").filter(Boolean);
  return segments.length >= 2
    ? { host: host.toLowerCase(), owner: segments[0]!.toLowerCase() }
    : { host: host.toLowerCase() };
}

const parts = (path: string) => path.replace(/\\/g, "/").split("/").filter(Boolean);

function expand(path: string, home: string): string {
  path = path.trim();
  if (path === "~") return home;
  return path.startsWith("~/") ? `${home}/${path.slice(2)}` : path;
}

export interface ResolveContext {
  worktree: string;
  home: string;
  remoteUrls: string[];
  chosen?: string;
}

/** `rpt_app::profiles::choose`. */
export function choose(list: ProfileList, ctx: ResolveContext): ResolvedProfile {
  const byId = (id: string | undefined) => list.profiles.find((p) => p.id === id);
  const chosen = byId(ctx.chosen);
  if (chosen) return { profile: chosen, reason: "chosen" };

  const remotes = ctx.remoteUrls.map(parseRemote).filter((r) => r !== null);
  let best: { score: number; profile: Profile } | undefined;
  for (const profile of list.profiles) {
    for (const rule of profile.rules) {
      if (rule.kind !== "remote") continue;
      const host = rule.host.trim().toLowerCase();
      const owner = rule.owner?.trim().toLowerCase();
      const hit = remotes.some((r) => r.host === host && (owner === undefined || r.owner === owner));
      const score = owner === undefined ? 0 : 1;
      if (hit && (!best || score > best.score)) best = { score, profile };
    }
  }
  if (best) return { profile: best.profile, reason: "remote" };

  const tree = parts(ctx.worktree);
  let folder: { length: number; profile: Profile } | undefined;
  for (const profile of list.profiles) {
    for (const rule of profile.rules) {
      if (rule.kind !== "folder") continue;
      const dir = parts(expand(rule.path, ctx.home));
      const hit = dir.length > 0 && dir.every((p, i) => tree[i] === p);
      if (hit && (!folder || dir.length > folder.length)) folder = { length: dir.length, profile };
    }
  }
  if (folder) return { profile: folder.profile, reason: "folder" };

  const def = byId(list.default_id);
  return def ? { profile: def, reason: "default" } : { reason: "none" };
}

function validate(p: Profile): void {
  const bad = (s: string) => !s.trim() || /[<>\r\n]/.test(s);
  if (!p.id.trim()) throw new BackendError("invalid", "a profile needs an id");
  if (!p.name.trim()) throw new BackendError("invalid", "a profile needs a name");
  if (bad(p.identity.name) || bad(p.identity.email)) {
    throw new BackendError("invalid", "name and email are required (without < > or line breaks)");
  }
  if (p.signing && !p.signing.key.trim()) throw new BackendError("invalid", "the signing key is empty");
  for (const key of Object.keys(p.extensions ?? {})) {
    if (!/^[a-z0-9-]{1,64}$/.test(key)) {
      throw new BackendError("invalid", `\`${key}\` is not a valid key for profile data (lowercase letters, digits and \`-\`)`);
    }
  }
  for (const r of p.rules as ProfileRule[]) {
    const empty = r.kind === "folder" ? !r.path.trim() : !r.host.trim() || r.owner?.trim() === "";
    if (empty) throw new BackendError("invalid", "a rule must not be empty");
  }
}

export class MockProfiles implements ProfilesApi {
  #list: ProfileList = { profiles: [] };
  /** Per repository: the choice (kept) and the one for the next commit. */
  #chosen = new Map<string, string>();
  #once = new Map<string, string>();
  readonly #home = "/Users/dev";

  constructor(private readonly env: ProfilesEnv) {
    const config = env.git.identity.bind(env.git);
    // The commit form asks `identity()`: the profile first, then the Git configuration.
    env.git.identity = async () => {
      const resolved = await this.resolve().catch(() => ({ reason: "none" }) as ResolvedProfile);
      return resolved.profile ? { ...resolved.profile.identity } : config();
    };
    // A commit ends "commit as … this once", like `Profiles::finish_commit`.
    for (const name of ["commit", "commitStaged"] as const) {
      const original = env.git[name].bind(env.git) as (...args: unknown[]) => Promise<unknown>;
      (env.git as unknown as Record<string, unknown>)[name] = async (...args: unknown[]) => {
        // The mock Git commits as the identity it holds, so it holds the profile's for the commit
        // (the real core takes the identity from the profile and keeps the configuration alone).
        const who = (await this.resolve()).profile?.identity;
        if (who) await env.git.setIdentity(who);
        const result = await original(...args);
        this.finishCommit();
        return result;
      };
    }
  }

  #copy(): ProfileList {
    return structuredClone(this.#list);
  }

  list: ProfilesApi["list"] = async () => this.#copy();

  save: ProfilesApi["save"] = async (profile) => {
    const next = structuredClone(profile);
    next.id = next.id.trim();
    next.name = next.name.trim();
    next.identity = { name: next.identity.name.trim(), email: next.identity.email.trim() };
    validate(next);
    const i = this.#list.profiles.findIndex((p) => p.id === next.id);
    if (i >= 0) this.#list.profiles[i] = next;
    else this.#list.profiles.push(next);
    return this.#copy();
  };

  delete: ProfilesApi["delete"] = async (id) => {
    const before = this.#list.profiles.length;
    this.#list.profiles = this.#list.profiles.filter((p) => p.id !== id);
    if (this.#list.profiles.length === before) throw new BackendError("not-found", `no profile ${id}`);
    if (this.#list.default_id === id) delete this.#list.default_id;
    return this.#copy();
  };

  setDefault: ProfilesApi["setDefault"] = async (id) => {
    if (id !== null && !this.#list.profiles.some((p) => p.id === id)) {
      throw new BackendError("not-found", `no profile ${id}`);
    }
    if (id === null) delete this.#list.default_id;
    else this.#list.default_id = id;
    return this.#copy();
  };

  assign: ProfilesApi["assign"] = async (id, once = false) => {
    const repo = this.env.activeId();
    if (!repo) throw new BackendError("not-found", "no repository is open");
    if (id !== null && !this.#list.profiles.some((p) => p.id === id)) {
      throw new BackendError("not-found", `no profile ${id}`);
    }
    const store = once ? this.#once : this.#chosen;
    if (id === null) store.delete(repo);
    else store.set(repo, id);
    return this.resolve();
  };

  resolve: ProfilesApi["resolve"] = async () => {
    const repo = this.env.activeId();
    if (!repo) return { reason: "none" };
    const remoteUrls = (await this.env.git.remotes()).flatMap((r) => [r.url, r.push_url ?? ""]).filter(Boolean);
    return choose(this.#list, {
      worktree: repo,
      home: this.#home,
      remoteUrls,
      chosen: this.#once.get(repo) ?? this.#chosen.get(repo),
    });
  };

  /** The commit is made: the "this once" choices end (the mock's `commit` calls this). */
  finishCommit(): void {
    this.#once.clear();
  }
}
