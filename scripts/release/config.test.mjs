// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { FORBIDDEN } from "../check-no-vendor-hosts.mjs";
import { artifacts, downloadUrl, ENV, MACOS_SIGNING_IDENTITY, missingEnv, TARGETS } from "./config.mjs";

test("release files are named once, per platform and architecture", () => {
  assert.deepEqual(artifacts("1.0.0"), [
    "RepoTailor_1.0.0_macos_universal.dmg",
    "RepoTailor_1.0.0_windows_x64-setup.exe",
    "RepoTailor_1.0.0_windows_arm64-setup.exe",
    "SHA256SUMS",
  ]);
  assert.throws(() => artifacts("v1.0"));
  assert.equal(
    downloadUrl("1.0.0", "SHA256SUMS"),
    "https://github.com/clouddnagmbh/repotailor/releases/download/v1.0.0/SHA256SUMS",
  );
  assert.deepEqual(TARGETS.windows.length, 2);
});

test("signing material is named by environment variables, never stored", () => {
  assert.deepEqual(missingEnv("macos", {}), [ENV.notaryProfile]);
  assert.deepEqual(missingEnv("windows", { [ENV.windowsThumbprint]: "ab12" }), []);
  assert.match(MACOS_SIGNING_IDENTITY, /^Developer ID Application: .+ \([A-Z0-9]{10}\)$/);
  const text = readFileSync(new URL("./config.mjs", import.meta.url), "utf8");
  assert.doesNotMatch(text, /password|BEGIN (RSA |EC )?PRIVATE KEY|\.p12/i);
});

test("no updater and no CloudDNA host (product principle 2, decided 27.11.2026)", () => {
  const text = readFileSync(new URL("./config.mjs", import.meta.url), "utf8");
  for (const re of FORBIDDEN) assert.doesNotMatch(text, re);
  const conf = readFileSync(new URL("../../apps/desktop/src-tauri/tauri.conf.json", import.meta.url), "utf8");
  assert.doesNotMatch(conf, /updater/i);
  const cargo = readFileSync(new URL("../../apps/desktop/src-tauri/Cargo.toml", import.meta.url), "utf8");
  assert.doesNotMatch(cargo, /tauri-plugin-updater/);
});
