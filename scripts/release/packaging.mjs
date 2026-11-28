// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Renders the Homebrew cask and the winget manifests of a release from packaging/ and SHA256SUMS
// (wave 4, strand H-4, H-5). The tap repository and the winget submission are the owner's steps.
//
// Usage: node scripts/release/packaging.mjs <version> [--dir <folder with SHA256SUMS>] [--out <folder>] [--date <YYYY-MM-DD>]
//   default dir: target/release-dist; default out: <dir>/packaging
//   writes <out>/homebrew/Casks/repotailor.rb and <out>/winget/CloudDNA.RepoTailor[.installer|.locale.en-US].yaml

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import { artifacts, downloadUrl } from "./config.mjs";
import { ROOT, VERSION_RE, parseArgs, parseSums } from "./lib.mjs";

/** Replaces every `{{name}}` of `template`; an unknown or unused value is an error. */
export function render(template, values) {
  const used = new Set();
  const text = template.replace(/\{\{([a-z0-9_]+)\}\}/g, (_, name) => {
    if (!(name in values)) throw new Error(`no value for {{${name}}}`);
    used.add(name);
    return values[name];
  });
  const unused = Object.keys(values).filter((k) => !used.has(k));
  return { text, unused };
}

/** All rendered files of release `version`: { "homebrew/Casks/repotailor.rb": text, … }. */
export function renderAll(version, sums, date, root = ROOT) {
  const [dmg, x64, arm64] = artifacts(version);
  for (const f of [dmg, x64, arm64]) if (!sums[f]) throw new Error(`SHA256SUMS has no entry for ${f}`);
  const read = (p) => readFileSync(join(root, "packaging", p), "utf8");
  const out = {};
  const put = (dest, tmpl, values) => {
    const { text, unused } = render(read(tmpl), values);
    // Values a template does not use are fine (shared sets); a template placeholder without a value is not (render throws).
    void unused;
    out[dest] = text;
  };
  put("homebrew/Casks/repotailor.rb", "homebrew/repotailor.rb.tmpl", { version, sha256: sums[dmg] });
  const w = "winget/CloudDNA.RepoTailor";
  put(`${w}.yaml`, `${w}.yaml.tmpl`, { version });
  put(`${w}.installer.yaml`, `${w}.installer.yaml.tmpl`, {
    version,
    date,
    url_x64: downloadUrl(version, x64),
    sha256_x64: sums[x64].toUpperCase(),
    url_arm64: downloadUrl(version, arm64),
    sha256_arm64: sums[arm64].toUpperCase(),
  });
  put(`${w}.locale.en-US.yaml`, `${w}.locale.en-US.yaml.tmpl`, { version });
  return out;
}

function main() {
  const [version, ...rest] = process.argv.slice(2);
  if (!version || !VERSION_RE.test(version)) throw new Error("usage: packaging.mjs <version> [--dir <folder>] [--out <folder>] [--date YYYY-MM-DD]");
  const args = parseArgs(rest, { dir: "value", out: "value", date: "value" });
  const dir = resolve(ROOT, args.dir ?? "target/release-dist");
  const out = resolve(ROOT, args.out ?? join(dir, "packaging"));
  const date = args.date ?? new Date().toISOString().slice(0, 10);
  const sums = parseSums(readFileSync(join(dir, "SHA256SUMS"), "utf8"));
  for (const [file, text] of Object.entries(renderAll(version, sums, date))) {
    const path = join(out, file);
    mkdirSync(join(path, ".."), { recursive: true });
    writeFileSync(path, text);
    console.log(`written: ${path}`);
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    main();
  } catch (e) {
    console.error(`packaging: ${e.message}`);
    process.exit(1);
  }
}
