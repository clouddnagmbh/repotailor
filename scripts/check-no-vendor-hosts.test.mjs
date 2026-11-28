// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

import { scan } from "./check-no-vendor-hosts.mjs";

test("finds a vendor host in text and in binary files, in nested folders", () => {
  const dir = mkdtempSync(join(tmpdir(), "rpt-hosts-"));
  try {
    mkdirSync(join(dir, "assets"));
    writeFileSync(join(dir, "assets", "index.js"), 'fetch("https://license.clouddna.at/v1/activate")');
    writeFileSync(join(dir, "app.bin"), Buffer.concat([Buffer.from([0, 255, 7]), Buffer.from("api.CloudDNA.com"), Buffer.from([0])]));
    writeFileSync(join(dir, "clean.js"), 'fetch("https://api.github.com/")');
    const hits = scan([dir]).map((h) => h.match.toLowerCase());
    assert.ok(hits.includes("license.clouddna"));
    assert.ok(hits.includes("clouddna.com"));
    assert.equal(scan([join(dir, "clean.js")]).length, 0);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
