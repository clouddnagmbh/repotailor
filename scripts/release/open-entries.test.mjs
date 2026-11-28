// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// D-2 (wave 7): "Open in RepoTailor" is in the packaging: the macOS Info.plist declares the
// repotailor:// scheme and folders as a document type, the Windows installer registers the URL
// protocol and the folder and folder-background context menu and removes them when uninstalling,
// and the website and README show a "Clone in RepoTailor" link. The hand demonstration on a
// signed build stays with the owner.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

import { ROOT } from "./lib.mjs";

const read = (p) => readFileSync(join(ROOT, p), "utf8");

test("macOS Info.plist: URL scheme repotailor and folders as a document type", () => {
  const plist = read("apps/desktop/src-tauri/Info.plist");
  assert.match(plist, /<key>CFBundleURLTypes<\/key>[\s\S]*<key>CFBundleURLSchemes<\/key>\s*<array>\s*<string>repotailor<\/string>/);
  assert.match(plist, /<key>CFBundleDocumentTypes<\/key>[\s\S]*<string>public\.folder<\/string>/);
});

test("Windows installer hooks: protocol and both context menus on install, all removed on uninstall", () => {
  const hooks = read("packaging/windows/hooks.nsh");
  const [install, uninstall] = hooks.split("NSIS_HOOK_PREUNINSTALL");
  const keys = [
    "Software\\Classes\\repotailor",
    "Software\\Classes\\Directory\\shell\\RepoTailor",
    "Software\\Classes\\Directory\\Background\\shell\\RepoTailor",
  ];
  for (const key of keys) {
    assert.ok(install.includes(`WriteRegStr HKCU "${key}`), `install writes ${key}`);
    assert.ok(uninstall.includes(`DeleteRegKey HKCU "${key}"`), `uninstall removes ${key}`);
  }
  assert.match(install, /"URL Protocol" ""/);
  assert.match(install, /Directory\\shell\\RepoTailor" "" "Open in RepoTailor"/);
  assert.match(install, /Directory\\Background\\shell\\RepoTailor" "" "Open in RepoTailor"/);
  // Folders pass %1, the background passes %V; the user's own hive only, no administrator.
  assert.match(install, /Directory\\shell\\RepoTailor\\command" "" '"\$INSTDIR\\\$\{MAINBINARYNAME\}\.exe" "%1"'/);
  assert.match(install, /Background\\shell\\RepoTailor\\command" "" '"\$INSTDIR\\\$\{MAINBINARYNAME\}\.exe" "%V"'/);
  assert.doesNotMatch(hooks, /HKLM|HKCR/);
});

test("the release configuration uses those hooks and the desktop has no plugin API for the window", () => {
  assert.match(read("apps/desktop/src-tauri/tauri.release.conf.json"), /packaging\/windows\/hooks\.nsh/);
  const caps = JSON.parse(read("apps/desktop/src-tauri/capabilities/default.json"));
  for (const permission of caps.permissions) assert.match(permission, /^allow-[a-z-]+$/, "only the app's own commands");
  assert.ok(caps.permissions.includes("allow-open-take-pending"));
});

test("website and README show a Clone in RepoTailor link", () => {
  assert.match(read("README.md"), /\[Clone in RepoTailor\]\(repotailor:\/\/clone\?url=https%3A%2F%2F/);
  assert.match(read("website/docs/05-cli.md"), /<a href="repotailor:\/\/clone\?url=https%3A%2F%2F[^"]+">Clone in RepoTailor<\/a>/);
});
