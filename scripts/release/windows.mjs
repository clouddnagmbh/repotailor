// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Windows release (wave 4, strand H-2): builds the NSIS installer for x64 and arm64 and signs the
// installer, the app and `repotailor.exe` with the certificate in the Windows certificate store
// (signtool, SHA-256, RFC 3161 timestamp). The installer puts `repotailor.exe` on the user's PATH
// (packaging/windows/hooks.nsh). Runs on a Windows build machine by hand (the owner's step,
// RELEASING.md); nothing is uploaded.
//
// Usage: node scripts/release/windows.mjs [--dry-run] [--targets <triple,...>] [--out <dir>] [--version <x.y.z>] [--unsigned]
//   Environment: RPT_WINDOWS_CERT_THUMBPRINT (SHA-1 thumbprint of the certificate in the store),
//                RPT_WINDOWS_TIMESTAMP_URL (optional).
//   --unsigned       builds without signing (test build, not distributable).
// No updater is built or configured; there is no update server (decided 27.11.2026).

import { copyFileSync, mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import { ENV, TARGETS, WINDOWS_TIMESTAMP_URL, missingEnv } from "./config.mjs";
import { ROOT, TARGET_DIR, TAURI_DIR, agreedVersion, parseArgs, runner, signtoolArgs, step } from "./lib.mjs";

const OPTIONS = { "dry-run": "flag", targets: "value", out: "value", version: "value", unsigned: "flag" };
const ARCH = { "x86_64-pc-windows-msvc": "x64", "aarch64-pc-windows-msvc": "arm64" };

/** The Tauri configuration of one build: signs through signtool and ships `repotailor.exe` next to the app. */
export function tauriConfig({ thumbprint, timestampUrl, cliPath }) {
  const config = { bundle: { active: true, targets: ["nsis"], resources: { [cliPath]: "repotailor.exe" } } };
  if (thumbprint) {
    // Tauri calls this for the app executable and the installer; %1 is the file.
    config.bundle.windows = { signCommand: { cmd: "signtool", args: signtoolArgs(thumbprint, "%1", timestampUrl) } };
  }
  return config;
}

function main() {
  const args = parseArgs(process.argv.slice(2), OPTIONS);
  const dryRun = Boolean(args["dry-run"]);
  if (process.platform !== "win32" && !dryRun) throw new Error("windows.mjs runs on Windows (signtool, NSIS)");
  const version = args.version ?? agreedVersion();
  if (args.version && args.version !== agreedVersion()) throw new Error(`--version ${args.version} differs from Cargo.toml and tauri.conf.json (node scripts/release/bump.mjs)`);
  const signed = !args.unsigned;
  if (signed) {
    const missing = missingEnv("windows");
    if (missing.length > 0 && !dryRun) {
      throw new Error(`missing environment: ${missing.join(", ")} (SHA-1 thumbprint of the code signing certificate in the certificate store; RELEASING.md)`);
    }
  }
  const thumbprint = signed ? process.env[ENV.windowsThumbprint] || "<thumbprint>" : null;
  const timestampUrl = process.env[ENV.windowsTimestamp] || WINDOWS_TIMESTAMP_URL;
  const targets = args.targets ? args.targets.split(",") : TARGETS.windows;
  const out = resolve(ROOT, args.out ?? "target/release-dist");
  const run = runner({ dryRun });
  if (!dryRun) mkdirSync(out, { recursive: true });
  console.log(`RepoTailor ${version} for Windows (${targets.join(", ")}), signed: ${signed}`);

  for (const target of targets) {
    const arch = ARCH[target];
    if (!arch) throw new Error(`unknown Windows target: ${target}`);
    const work = join(out, `work-windows-${arch}`);
    const cli = join(TARGET_DIR, target, "release/repotailor.exe");
    const staged = join(work, "repotailor.exe");
    const configPath = join(work, "tauri.windows.json");

    step(`repotailor.exe (${arch})`);
    run("cargo", ["build", "-p", "rpt-cli", "--release", "--locked", "--target", target]);
    if (!dryRun) {
      rmSync(work, { recursive: true, force: true });
      mkdirSync(work, { recursive: true });
      copyFileSync(cli, staged);
    }
    if (signed) run("signtool", signtoolArgs(thumbprint, staged, timestampUrl));

    step(`installer (${arch})`);
    const config = tauriConfig({ thumbprint: signed ? thumbprint : null, timestampUrl, cliPath: staged });
    if (!dryRun) writeFileSync(configPath, JSON.stringify(config, null, 2));
    else console.log(`[dry run] write ${configPath}\n${JSON.stringify(config, null, 2)}`);
    // Tauri merges the --config files in order: the release file first, then this one.
    run("npm", [
      "run", "tauri", "-w", "apps/desktop", "--", "build", "--ci", "--target", target, "--bundles", "nsis",
      "--config", join(TAURI_DIR, "tauri.release.conf.json"), "--config", configPath,
    ]);

    const nsisDir = join(TARGET_DIR, target, "release/bundle/nsis");
    const dest = join(out, `RepoTailor_${version}_windows_${arch}-setup.exe`);
    if (!dryRun) {
      const found = readdirSync(nsisDir).filter((f) => f.endsWith("-setup.exe") && f.includes(`_${arch}-`));
      if (found.length !== 1) throw new Error(`expected one ${arch} installer in ${nsisDir}, found: ${found.join(", ") || "none"}`);
      copyFileSync(join(nsisDir, found[0]), dest);
    } else console.log(`[dry run] copy the ${arch} installer from ${nsisDir} to ${dest}`);

    if (signed) {
      step(`verify (${arch})`);
      run("signtool", ["verify", "/pa", "/v", dest]);
      run("signtool", ["verify", "/pa", "/v", staged]);
    }
  }
  console.log(`\n${dryRun ? "[dry run] " : ""}Windows release files are in ${out}\nNext: copy them next to the macOS file, then node scripts/release/sums.mjs ${version}.`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    main();
  } catch (e) {
    console.error(`windows: ${e.message}`);
    process.exit(1);
  }
}
