// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// Mock of `PluginsApi` (wave 3, strand G): the two bundled plugins, switchable; the structure
// diff of a data file is a fixed tree (an added key, a changed value, moved and reformatted
// nodes), other files answer with the line-diff fallback. `?plugins=broken` makes every diff
// answer with a fallback, as when a plugin fails.

import { BackendError, type PluginsApi } from "../backend";
import type { DifferChoice, PluginInfo, StructureDiff, StructureDiffRequest, StructureNode } from "../types";

const STRUCTURED = /\.(json|ya?ml|xml|csv|toml)$/i;

const BUNDLED: PluginInfo[] = [
  {
    id: "structure",
    name: "Structure diff",
    version: "1.0.0",
    api: 1,
    description: "JSON, YAML, XML, CSV and TOML as a tree of changes; ignores formatting and shows moved code.",
    license: "Apache-2.0",
    enabled: true,
    bundled: true,
    contributes: {
      differ: [{ id: "data", title: "Structure", patterns: ["*.json", "*.yaml", "*.yml", "*.xml", "*.csv", "*.toml"] }],
    },
  },
  {
    id: "lockfile",
    name: "Lock files",
    version: "1.0.0",
    api: 1,
    description: "Merges package-lock.json, yarn.lock, pnpm-lock.yaml and Cargo.lock by entry.",
    license: "Apache-2.0",
    enabled: true,
    bundled: true,
    contributes: {
      merger: [{ id: "lock", title: "Lock files", patterns: ["package-lock.json", "yarn.lock", "pnpm-lock.yaml", "Cargo.lock"] }],
    },
  },
];

const node = (n: StructureNode): StructureNode => n;

const TREE: StructureNode[] = [
  node({
    change: "unchanged",
    label: "paths",
    address: "/paths",
    children: [
      node({ change: "added", label: "/health", address: "/paths/~1health", after: "get: Health check" }),
      node({ change: "changed", label: "/users", address: "/paths/~1users", before: "limit: 20", after: "limit: 50" }),
      node({ change: "moved", label: "/orders", address: "/paths/~1orders", old: { start: 30, end: 36 }, new: { start: 8, end: 14 } }),
      node({ change: "reformatted", label: "/items", address: "/paths/~1items" }),
    ],
  }),
  node({ change: "removed", label: "deprecated", address: "/deprecated", before: "true" }),
];

export class MockPlugins implements PluginsApi {
  #plugins = BUNDLED.map((p) => ({ ...p }));
  readonly #broken: boolean;

  constructor(broken = false) {
    this.#broken = broken;
  }

  async list(): Promise<PluginInfo[]> {
    return this.#plugins.map((p) => ({ ...p }));
  }
  async setEnabled(id: string, enabled: boolean): Promise<PluginInfo[]> {
    const plugin = this.#plugins.find((p) => p.id === id);
    if (!plugin) throw new BackendError("not-found", `plugin ${id} is not installed`);
    plugin.enabled = enabled;
    return this.list();
  }
  install(): Promise<PluginInfo[]> {
    return Promise.reject(new BackendError("unsupported", "installing a plugin needs the desktop app"));
  }
  async remove(id: string): Promise<PluginInfo[]> {
    const plugin = this.#plugins.find((p) => p.id === id);
    if (plugin?.bundled) throw new BackendError("invalid", "a built-in plugin can be switched off, not removed");
    throw new BackendError("not-found", `plugin ${id} is not installed`);
  }
  async differs(path: string): Promise<DifferChoice[]> {
    const plugin = this.#plugins.find((p) => p.id === "structure");
    if (!plugin?.enabled || !STRUCTURED.test(path)) return [];
    return [{ plugin: "structure", differ: "data", title: "Structure" }];
  }
  async diff(request: StructureDiffRequest): Promise<StructureDiff> {
    const choices = await this.differs(request.path);
    const choice = request.differ ?? choices[0];
    if (!choice) {
      throw new BackendError("invalid", `no plugin shows ${request.path}`);
    }
    if (this.#broken) {
      return { path: request.path, plugin: choice.plugin, differ: choice.differ, nodes: [], fallback: "the plugin ran out of fuel" };
    }
    return { path: request.path, plugin: choice.plugin, differ: choice.differ, nodes: structuredClone(TREE) };
  }
}
