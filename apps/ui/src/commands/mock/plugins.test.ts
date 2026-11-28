// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { structureExtension } from "../../extensions/structure";
import { MockPlugins } from "./plugins";

describe("MockPlugins: the sap plugin", () => {
  it("is bundled, first, and on", async () => {
    const list = await new MockPlugins().list();
    expect(list.map((p) => [p.id, p.bundled, p.enabled])).toEqual([
      ["sap", true, true],
      ["structure", true, true],
      ["lockfile", true, true],
    ]);
    expect(list[0]?.contributes.differ?.map((d) => d.id)).toEqual(["cds", "ui5-view", "i18n", "abapgit"]);
  });

  it("offers the specific differ first and the general one next to it", async () => {
    const mock = new MockPlugins();
    const first = async (path: string) => (await mock.differs(path)).map((d) => `${d.plugin}/${d.differ}`);
    expect(await first("/webapp/view/Main.view.xml")).toEqual(["sap/ui5-view", "structure/data"]);
    expect(await first("/src/zcl_a.clas.xml")).toEqual(["sap/abapgit", "structure/data"]);
    expect(await first("/db/schema.cds")).toEqual(["sap/cds"]);
    expect(await first("/webapp/i18n/i18n_de.properties")).toEqual(["sap/i18n"]);
    expect(await first("/src/zcl_a.clas.abap")).toEqual(["sap/abapgit"]);
    expect(await first("/pom.xml")).toEqual(["structure/data"]);
    expect(await first("/application.properties")).toEqual([]);
  });

  it("answers a SAP diff from the sap plugin, and nothing once it is switched off", async () => {
    const mock = new MockPlugins();
    const diff = await mock.diff({ path: "/db/schema.cds", from: "a", to: "b" });
    expect(diff.plugin).toBe("sap");
    expect(diff.nodes.some((n) => n.label === "entity Books")).toBe(true);
    await mock.setEnabled("sap", false);
    expect(await mock.differs("/db/schema.cds")).toEqual([]);
    expect((await mock.differs("/webapp/view/Main.view.xml"))[0]?.plugin).toBe("structure");
  });
});

describe("the Structure editor accepts SAP files", () => {
  it("claims CDS, properties and ABAP next to the data formats", () => {
    const ext = structureExtension({ app: { backend: {} } } as never);
    const editor = ext?.fileEditors?.(null as never)[0];
    for (const path of ["/db/schema.cds", "/i18n/i18n.properties", "/src/zcl_a.clas.abap", "/V.view.xml", "/a.json"]) {
      expect(editor?.accepts?.(path), path).toBe(true);
    }
    expect(editor?.accepts?.("/README.md")).toBe(false);
  });
});
