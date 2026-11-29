// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Shared helpers of the release scripts (wave 4, strand H): version handling, checksums, the
// command runner with a dry-run mode, and the argument lists of codesign, notarytool and signtool.
// Pure functions where possible, so `lib.test.mjs` covers them without a signing certificate.

import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { artifacts, ENV, MACOS_SIGNING_IDENTITY, WINDOWS_TIMESTAMP_URL } from "./config.mjs";

export const ROOT = fileURLToPath(new URL("../..", import.meta.url));
/** Cargo's target folder (honours CARGO_TARGET_DIR, as cargo and tauri do). */
export const TARGET_DIR = process.env.CARGO_TARGET_DIR ? resolve(ROOT, process.env.CARGO_TARGET_DIR) : join(ROOT, "target");
export const TAURI_DIR = join(ROOT, "apps/desktop/src-tauri");
export const VERSION_RE = /^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/;

/** The `[workspace.package] version` of a Cargo.toml text. */
export function workspaceVersion(cargoToml) {
  let inSection = false;
  for (const line of cargoToml.split("\n")) {
    if (/^\[/.test(line)) inSection = line.trim() === "[workspace.package]";
    else if (inSection) {
      const m = line.match(/^version\s*=\s*"([^"]+)"/);
      if (m) return m[1];
    }
  }
  throw new Error("no [workspace.package] version in Cargo.toml");
}

/** Every place that carries the product version, with the way to read it. */
export const VERSION_FILES = [
  { file: "Cargo.toml", read: workspaceVersion },
  { file: "apps/desktop/src-tauri/tauri.conf.json", read: (t) => JSON.parse(t).version },
  { file: "package.json", read: (t) => JSON.parse(t).version },
  { file: "apps/desktop/package.json", read: (t) => JSON.parse(t).version },
  { file: "apps/ui/package.json", read: (t) => JSON.parse(t).version },
  { file: "apps/dev/package.json", read: (t) => JSON.parse(t).version },
];

/** The files a build reads its version from (the others only have to follow: `bump.mjs --check`). */
export const BUILD_VERSION_FILES = VERSION_FILES.slice(0, 2);

/** Reads the versions of `files` below `root`: [{ file, version }]. */
export function readVersions(root = ROOT, files = VERSION_FILES) {
  return files.map(({ file, read }) => ({ file, version: read(readFileSync(join(root, file), "utf8")) }));
}

/** The one version all `files` agree on; throws naming the files that disagree. */
export function agreedVersion(root = ROOT, files = BUILD_VERSION_FILES) {
  const versions = readVersions(root, files);
  const distinct = [...new Set(versions.map((v) => v.version))];
  if (distinct.length !== 1) {
    throw new Error(`the version differs between files: ${versions.map((v) => `${v.file}=${v.version}`).join(", ")}`);
  }
  if (!VERSION_RE.test(distinct[0])) throw new Error(`not a version: ${distinct[0]}`);
  return distinct[0];
}

/** Text of `file` with its version set to `version` (Cargo.toml: only `[workspace.package]`). */
export function withVersion(file, text, version) {
  if (!VERSION_RE.test(version)) throw new Error(`not a version: ${version}`);
  if (file.endsWith("Cargo.toml")) {
    let inSection = false;
    let done = false;
    const out = text.split("\n").map((line) => {
      if (/^\[/.test(line)) inSection = line.trim() === "[workspace.package]";
      else if (inSection && !done && /^version\s*=/.test(line)) {
        done = true;
        return `version = "${version}"`;
      }
      return line;
    });
    if (!done) throw new Error(`${file}: no [workspace.package] version`);
    return out.join("\n");
  }
  // Workspace members depend on each other by exact version ("@repotailor/ui": "0.0.0"): they follow.
  const replaced = text
    .replace(/^(\s*"version":\s*)"[^"]*"/m, `$1"${version}"`)
    .replace(/^(\s*"@repotailor\/[^"]+":\s*)"[^"]*"/gm, `$1"${version}"`);
  if (replaced === text && JSON.parse(text).version !== version) throw new Error(`${file}: no version field`);
  return replaced;
}

export function sha256(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

/** `SHA256SUMS` text (`<hex>  <name>` per line, as `shasum -a 256` prints) for files in `dir`, in release order. */
export function sumsText(dir, version, { available = false } = {}) {
  let files = artifacts(version).filter((f) => f !== "SHA256SUMS");
  // `available`: a release that ships some platforms first (macOS before Windows) lists only the files present.
  if (available) files = files.filter((f) => existsSync(join(dir, f)));
  if (files.length === 0) throw new Error(`no installer of ${version} in ${dir}`);
  return files.map((f) => `${sha256(join(dir, f))}  ${f}`).join("\n") + "\n";
}

export function writeSums(dir, version, options = {}) {
  const text = sumsText(dir, version, options);
  writeFileSync(join(dir, "SHA256SUMS"), text);
  return text;
}

/** Parses `SHA256SUMS` into { name: hex }. */
export function parseSums(text) {
  const out = {};
  for (const line of text.split("\n")) {
    if (line.trim() === "") continue;
    const m = line.match(/^([0-9a-f]{64}) [ *](.+)$/);
    if (!m) throw new Error(`not a SHA256SUMS line: ${line}`);
    out[m[2]] = m[1];
  }
  return out;
}

/** The arguments to sign one macOS file (`-` as identity = ad hoc: no timestamp, nothing to notarize). */
export function codesignArgs(identity, path, { entitlements } = {}) {
  const adHoc = identity === "-";
  return [
    "--force",
    "--sign", identity,
    "--options", "runtime",
    adHoc ? "--timestamp=none" : "--timestamp",
    ...(entitlements ? ["--entitlements", entitlements] : []),
    path,
  ];
}

export function notarizeArgs(profile, file) {
  return ["notarytool", "submit", file, "--keychain-profile", profile, "--wait", "--output-format", "json"];
}

/** signtool arguments for one file (the thumbprint names a certificate in the Windows store, never a file). */
export function signtoolArgs(thumbprint, file, timestampUrl = WINDOWS_TIMESTAMP_URL) {
  return ["sign", "/sha1", thumbprint, "/fd", "sha256", "/tr", timestampUrl, "/td", "sha256", file];
}

export function macosIdentity(env = process.env) {
  return env[ENV.macosIdentity] || MACOS_SIGNING_IDENTITY;
}

/** Command line argument parser for the release scripts: `--flag`, `--name value`, `--name=value`. */
export function parseArgs(argv, known) {
  const out = {};
  for (let i = 0; i < argv.length; i++) {
    const m = argv[i].match(/^--([a-z0-9-]+)(?:=(.*))?$/);
    if (!m || !(m[1] in known)) throw new Error(`unknown argument: ${argv[i]}`);
    if (known[m[1]] === "flag") out[m[1]] = true;
    else out[m[1]] = m[2] ?? argv[++i];
  }
  return out;
}

/**
 * Runs commands, or only prints them (`dryRun`). Secrets never appear in a command line, so the
 * printed lines are safe to paste into an issue.
 */
export function runner({ dryRun = false, cwd = ROOT, env = process.env } = {}) {
  const run = (cmd, args, opts = {}) => {
    const shown = [cmd, ...args].map((a) => (/[\s"']/.test(a) ? JSON.stringify(a) : a)).join(" ");
    console.log(`${dryRun ? "[dry run] " : "$ "}${shown}`);
    if (dryRun && !opts.always) return { status: 0, stdout: "" };
    const r = spawnSync(cmd, args, {
      cwd: opts.cwd ?? cwd,
      env: { ...env, ...opts.env },
      encoding: "utf8",
      stdio: opts.capture ? ["inherit", "pipe", "pipe"] : "inherit",
      shell: false,
    });
    if (r.error) throw new Error(`${cmd}: ${r.error.message}`);
    if (opts.capture && !opts.quiet) {
      process.stdout.write(r.stdout ?? "");
      process.stderr.write(r.stderr ?? "");
    }
    if (r.status !== 0 && !opts.allowFail) throw new Error(`${shown} exited with ${r.status}`);
    return r;
  };
  return run;
}

export function step(title) {
  console.log(`\n== ${title}`);
}
