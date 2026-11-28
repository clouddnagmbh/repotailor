// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `HostsApi` (wave 3, strand H): the list lives in memory, like `<config>/hosts.json`, and
// is handed to the kit's review mock, so the pull-request flow works with every kind of host.

import type { HostsApi } from "../backend";
import { BackendError } from "../backend";
import type { DetectedHost, HostConfig } from "../types";
import type { ReviewApi } from "@tailor-kit/git-ui/api";

export class MockHosts implements HostsApi {
  #list: HostConfig[] = [];
  readonly #review: ReviewApi;

  constructor(review: ReviewApi) {
    this.#review = review;
  }

  async list(): Promise<HostConfig[]> {
    return this.#list.map((h) => ({ ...h }));
  }

  async save(host: HostConfig): Promise<HostConfig[]> {
    const name = host.host.trim().toLowerCase();
    const api = host.api.trim().replace(/\/+$/, "");
    if (!name || /[\s/]/.test(name)) {
      throw new BackendError("invalid", `${host.host} is not a host name (e.g. git.example.com or git.example.com:8443)`);
    }
    if (!/^https?:\/\/.{3,}/.test(api)) {
      throw new BackendError("invalid", `the API address of ${name} must start with https:// (or http://)`);
    }
    const next = { host: name, kind: host.kind, api };
    const at = this.#list.findIndex((h) => h.host === name);
    if (at >= 0) this.#list[at] = next;
    else this.#list.push(next);
    await this.#review.setHosts(this.#list.map((h) => ({ ...h })));
    return this.list();
  }

  async remove(host: string): Promise<HostConfig[]> {
    this.#list = this.#list.filter((h) => h.host !== host.trim().toLowerCase());
    await this.#review.setHosts(this.#list.map((h) => ({ ...h })));
    return this.list();
  }

  async detect(): Promise<DetectedHost | null> {
    const repo = await this.#review.repo();
    if (!repo) return null;
    return { ...repo, has_token: await this.#review.hasToken(repo.host) };
  }
}
