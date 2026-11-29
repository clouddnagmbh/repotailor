// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { artifacts, downloadUrl } from "./config.mjs";
import { plan } from "./macos.mjs";
import { renderAll } from "./packaging.mjs";
import { tauriConfig } from "./windows.mjs";
import {
  agreedVersion, codesignArgs, notarizeArgs, parseArgs, parseSums, signtoolArgs, sumsText, withVersion, workspaceVersion,
} from "./lib.mjs";

test("the workspace version is the one of [workspace.package]", () => {
  const toml = '[workspace]\nmembers = []\n[workspace.package]\nversion = "1.2.3"\nedition = "2024"\n[dependencies]\nversion = "9"\n';
  assert.equal(workspaceVersion(toml), "1.2.3");
  assert.match(withVersion("Cargo.toml", toml, "2.0.0"), /\[workspace.package\]\nversion = "2.0.0"/);
  assert.match(withVersion("Cargo.toml", toml, "2.0.0"), /\[dependencies\]\nversion = "9"/);
  assert.throws(() => withVersion("Cargo.toml", toml, "v2"), /not a version/);
});

test("package.json versions follow, including the workspace dependencies", () => {
  const json = '{\n  "name": "@repotailor/desktop",\n  "version": "0.0.0",\n  "dependencies": {\n    "@repotailor/ui": "0.0.0",\n    "svelte": "^5.0.0"\n  }\n}\n';
  const next = JSON.parse(withVersion("package.json", json, "1.0.0"));
  assert.equal(next.version, "1.0.0");
  assert.equal(next.dependencies["@repotailor/ui"], "1.0.0");
  assert.equal(next.dependencies.svelte, "^5.0.0");
  assert.equal(next.name, "@repotailor/desktop");
});

test("the build reads one version from Cargo.toml and tauri.conf.json", () => {
  assert.match(agreedVersion(), /^\d+\.\d+\.\d+/);
});

test("SHA256SUMS lists the installers in release order and parses back", () => {
  const dir = mkdtempSync(join(tmpdir(), "rpt-sums-"));
  for (const f of artifacts("1.0.0").filter((f) => f !== "SHA256SUMS")) writeFileSync(join(dir, f), f);
  const text = sumsText(dir, "1.0.0");
  const lines = text.trim().split("\n");
  assert.equal(lines.length, 3);
  assert.deepEqual(lines.map((l) => l.split("  ")[1]), artifacts("1.0.0").slice(0, 3));
  const parsed = parseSums(text);
  assert.equal(Object.keys(parsed).length, 3);
  assert.match(parsed["RepoTailor_1.0.0_macos_universal.dmg"], /^[0-9a-f]{64}$/);
  assert.throws(() => sumsText(mkdtempSync(join(tmpdir(), "rpt-empty-")), "1.0.0"));
});

test("SHA256SUMS with available: only the installers present, none is an error", () => {
  const dir = mkdtempSync(join(tmpdir(), "rpt-sums-mac-"));
  writeFileSync(join(dir, "RepoTailor_1.0.0_macos_universal.dmg"), "dmg");
  assert.throws(() => sumsText(dir, "1.0.0"));
  const lines = sumsText(dir, "1.0.0", { available: true }).trim().split("\n");
  assert.deepEqual(lines.map((l) => l.split("  ")[1]), ["RepoTailor_1.0.0_macos_universal.dmg"]);
  assert.throws(() => sumsText(mkdtempSync(join(tmpdir(), "rpt-empty-")), "1.0.0", { available: true }));
});

test("macOS signing: Hardened Runtime and a timestamp, ad hoc without a timestamp", () => {
  const real = codesignArgs("Developer ID Application: X (ABCDE12345)", "/a.app");
  assert.deepEqual(real, ["--force", "--sign", "Developer ID Application: X (ABCDE12345)", "--options", "runtime", "--timestamp", "/a.app"]);
  assert.ok(codesignArgs("-", "/a").includes("--timestamp=none"));
  assert.deepEqual(notarizeArgs("p", "f.dmg").slice(0, 5), ["notarytool", "submit", "f.dmg", "--keychain-profile", "p"]);
  assert.ok(notarizeArgs("p", "f.dmg").includes("--wait"));
});

test("the macOS plan signs inside out, notarizes before stapling and verifies at the end", () => {
  const p = plan({ version: "1.0.0", identity: "Developer ID Application: X (ABCDE12345)", notarize: true, targets: ["universal-apple-darwin"], out: "/out", profile: "prof" });
  const titles = p.steps.map((s) => s.title);
  const at = (t) => titles.indexOf(t);
  assert.ok(at("sign repotailor") < at("sign the app"));
  assert.ok(at("sign the app") < at("notarize the app"));
  assert.ok(at("notarize the app") < at("staple the app"));
  assert.ok(at("staple the app") < at("disk image: app"));
  assert.ok(at("sign the disk image") < at("notarize the disk image"));
  assert.ok(at("notarize the disk image") < at("staple the disk image"));
  assert.ok(at("staple the disk image") < at("Gatekeeper accepts the app"));
  assert.ok(titles.includes("make repotailor universal"));
  assert.equal(p.dmg, "/out/RepoTailor_1.0.0_macos_universal.dmg");
  const build = p.steps.find((s) => s.title.startsWith("build the app"));
  assert.ok(build.args.includes("universal-apple-darwin"));
  assert.ok(build.args.join(" ").includes("tauri.release.conf.json"));
  // The commands carry the profile name, never a password.
  assert.ok(!JSON.stringify(p.steps).match(/password|--apple-id/i));
});

test("an ad-hoc plan neither notarizes nor asks Gatekeeper", () => {
  const p = plan({ version: "1.0.0", identity: "-", notarize: false, targets: ["aarch64-apple-darwin"], out: "/out" });
  const titles = p.steps.map((s) => s.title).join("|");
  assert.doesNotMatch(titles, /notarize|staple|Gatekeeper/);
  assert.match(titles, /verify the app signature/);
  // A one-architecture test build is never named like the universal release file.
  assert.ok(p.steps.some((s) => s.args?.some?.((a) => String(a).endsWith("RepoTailor_1.0.0_macos_aarch64.dmg"))));
  assert.ok(!p.steps.some((s) => s.args?.some?.((a) => String(a).includes("macos_universal"))));
});

test("Windows: signtool with SHA-256 and a timestamp, the thumbprint from the store", () => {
  const args = signtoolArgs("AB12", "x.exe", "http://t");
  assert.deepEqual(args, ["sign", "/sha1", "AB12", "/fd", "sha256", "/tr", "http://t", "/td", "sha256", "x.exe"]);
  const config = tauriConfig({ thumbprint: "AB12", timestampUrl: "http://t", cliPath: "C:\\w\\repotailor.exe" });
  assert.deepEqual(config.bundle.targets, ["nsis"]);
  assert.equal(config.bundle.resources["C:\\w\\repotailor.exe"], "repotailor.exe");
  assert.equal(config.bundle.windows.signCommand.args.at(-1), "%1");
  assert.equal(tauriConfig({ thumbprint: null, cliPath: "x" }).bundle.windows, undefined);
});

test("arguments: unknown ones are an error", () => {
  assert.deepEqual(parseArgs(["--dry-run", "--out", "x", "--targets=a,b"], { "dry-run": "flag", out: "value", targets: "value" }), { "dry-run": true, out: "x", targets: "a,b" });
  assert.throws(() => parseArgs(["--nope"], { out: "value" }), /unknown argument/);
});

test("cask and winget manifests are rendered from the release", () => {
  const files = artifacts("1.0.0").slice(0, 3);
  const sums = Object.fromEntries(files.map((f, i) => [f, String(i + 1).repeat(64)]));
  const out = renderAll("1.0.0", sums, "2026-12-01");
  const cask = out["homebrew/Casks/repotailor.rb"];
  assert.match(cask, /version "1\.0\.0"/);
  assert.match(cask, /sha256 "1{64}"/);
  assert.match(cask, /binary "#\{appdir\}\/RepoTailor\.app\/Contents\/MacOS\/repotailor"/);
  const installer = out["winget/CloudDNA.RepoTailor.installer.yaml"];
  assert.ok(installer.includes(downloadUrl("1.0.0", files[1])));
  assert.match(installer, /InstallerSha256: 2{64}/);
  assert.match(installer, /InstallerSha256: 3{64}/);
  assert.match(installer, /ReleaseDate: 2026-12-01/);
  assert.match(out["winget/CloudDNA.RepoTailor.yaml"], /PackageVersion: 1\.0\.0/);
  for (const text of Object.values(out)) assert.doesNotMatch(text, /\{\{/);
  assert.throws(() => renderAll("1.0.0", {}, "2026-12-01"), /no entry/);
});
