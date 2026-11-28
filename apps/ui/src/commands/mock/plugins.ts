// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `PluginsApi` (wave 3, strand G; `sap` wave 4, strand G): the bundled plugins, switchable; the structure
// diff of a data file is a fixed tree (an added key, a changed value, moved and reformatted
// nodes), other files answer with the line-diff fallback. `?plugins=broken` makes every diff
// answer with a fallback, as when a plugin fails.

import { BackendError, type PluginsApi } from "../backend";
import type { DifferChoice, PluginInfo, StructureDiff, StructureDiffRequest, StructureNode } from "../types";

const STRUCTURED = /\.(json|ya?ml|xml|csv|toml)$/i;

/** The SAP differs of the bundled `sap` plugin, by file name (the manifest's patterns). */
const SAP_DIFFERS: { id: string; title: string; patterns: string[]; test: RegExp }[] = [
  { id: "cds", title: "CDS model", patterns: ["*.cds"], test: /\.cds$/i },
  { id: "ui5-view", title: "UI5 view", patterns: ["*.view.xml", "*.fragment.xml"], test: /\.(view|fragment)\.xml$/i },
  {
    id: "i18n",
    title: "i18n texts",
    patterns: ["i18n*.properties", "**/i18n/*.properties"],
    test: /(^|\/)i18n[^/]*\.properties$|\/i18n\/[^/]+\.properties$/i,
  },
  {
    id: "abapgit",
    title: "abapGit object",
    patterns: ["*.abap", "*.clas.xml", "*.intf.xml", "*.prog.xml", "*.fugr.xml", "*.tabl.xml", ".abapgit.xml"],
    test: /\.abap$|\.(clas|intf|prog|fugr|tabl|dtel|doma|ttyp|msag|ddls|devc)\.xml$|(^|\/)\.abapgit\.xml$/i,
  },
];

const BUNDLED: PluginInfo[] = [
  {
    id: "sap",
    name: "SAP structure diff",
    version: "0.1.0",
    api: 1,
    description:
      "SAP files as a tree of changes: CDS models, UI5 XML views, i18n properties and abapGit objects. Reformatting is not a change.",
    license: "Apache-2.0",
    enabled: true,
    bundled: true,
    contributes: { differ: SAP_DIFFERS.map(({ id, title, patterns }) => ({ id, title, patterns })) },
  },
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

/** A CDS-shaped sample: an entity with a changed element, a new association and a moved element. */
const SAP_TREE: StructureNode[] = [
  node({
    change: "changed",
    label: "entity Books",
    address: "/entity Books",
    children: [
      node({ change: "changed", label: "price", address: "/entity Books/price", before: "Decimal ( 9 , 2 )", after: "Decimal ( 11 , 2 )" }),
      node({ change: "added", label: "association publisher", address: "/entity Books/publisher", after: "Association to Publishers" }),
      node({ change: "moved", label: "genre", address: "/entity Books/genre", old: { start: 12, end: 12 }, new: { start: 8, end: 8 } }),
      node({ change: "reformatted", label: "title", address: "/entity Books/title" }),
    ],
  }),
  node({ change: "removed", label: "type Rating", address: "/type Rating", before: "Integer enum { low = 1; high = 5; }" }),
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
    const on = (id: string) => this.#plugins.find((p) => p.id === id)?.enabled === true;
    const out: DifferChoice[] = [];
    // The specific differ first (`*.view.xml` before `*.xml`): it is the default, the other stays on offer.
    if (on("sap")) {
      for (const d of SAP_DIFFERS) if (d.test.test(path)) out.push({ plugin: "sap", differ: d.id, title: d.title });
    }
    if (on("structure") && STRUCTURED.test(path)) out.push({ plugin: "structure", differ: "data", title: "Structure" });
    return out;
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
    return { path: request.path, plugin: choice.plugin, differ: choice.differ, nodes: structuredClone(choice.plugin === "sap" ? SAP_TREE : TREE) };
  }
}
