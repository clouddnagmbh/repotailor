// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// macOS release (wave 4, strand H-1): builds the universal app and `repotailor`, signs them with the
// Developer ID in the keychain (Hardened Runtime, timestamp), notarizes, staples, builds and signs
// the disk image, verifies everything and writes the file under target/release-dist/. Runs locally: RepoTailor has
// no hosted CI (decided 27.11.2026). Nothing is uploaded and nothing is published.
//
// Usage: node scripts/release/macos.mjs [--dry-run] [--identity <name|->] [--no-notarize]
//          [--targets <triple,...>] [--out <dir>] [--version <x.y.z>]
//   --identity -     ad-hoc signature, no timestamp, no notarization: tests the script without a certificate.
//   --targets        default universal-apple-darwin; one triple (aarch64-apple-darwin) builds faster for a test.
//   Environment: RPT_NOTARY_PROFILE (`xcrun notarytool store-credentials <name>`, created once),
//                RPT_APPLE_SIGNING_IDENTITY (optional override of the identity).
// No updater is built or configured; there is no update server (decided 27.11.2026).

import { existsSync, mkdirSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import { ENV, TARGETS, missingEnv } from "./config.mjs";
import {
  ROOT, TARGET_DIR, TAURI_DIR, agreedVersion, codesignArgs, macosIdentity, notarizeArgs, parseArgs, runner, step,
} from "./lib.mjs";

const OPTIONS = { "dry-run": "flag", identity: "value", "no-notarize": "flag", targets: "value", out: "value", version: "value" };

/** The commands of one release run as data, so `--dry-run` and the tests see the same list. */
export function plan({ version, identity, notarize, targets, out, profile }) {
  const adHoc = identity === "-";
  const universal = targets.length === 1 && targets[0] === "universal-apple-darwin";
  const triples = universal ? ["aarch64-apple-darwin", "x86_64-apple-darwin"] : targets;
  const tauriTarget = universal ? "universal-apple-darwin" : targets[0];
  const work = join(out, "work-macos");
  const app = join(work, "RepoTailor.app");
  const cli = join(app, "Contents/MacOS/repotailor");
  // A test build for one architecture names it, so it is never mistaken for the release file.
  const arch = universal ? "universal" : tauriTarget.split("-")[0];
  const dmg = join(out, `RepoTailor_${version}_macos_${arch}.dmg`);
  const built = join(TARGET_DIR, tauriTarget, "release/bundle/macos/RepoTailor.app");
  const cliOut = join(work, "repotailor");
  const zip = join(work, "RepoTailor-app.zip");
  const dmgRoot = join(work, "dmg");
  const steps = [];
  const add = (title, cmd, args, opts = {}) => steps.push({ title, cmd, args, ...opts });

  for (const t of triples) add(`build repotailor (${t})`, "cargo", ["build", "-p", "rpt-cli", "--release", "--locked", "--target", t]);
  add(
    `build the app (${tauriTarget})`, "npm",
    ["run", "tauri", "-w", "apps/desktop", "--", "build", "--ci", "--target", tauriTarget, "--bundles", "app", "--config", join(TAURI_DIR, "tauri.release.conf.json")],
  );
  add("stage the app", "ditto", [built, app]);
  if (universal) {
    add("make repotailor universal", "lipo", ["-create", "-output", cliOut, ...triples.map((t) => join(TARGET_DIR, t, "release/repotailor"))]);
  } else {
    add("stage repotailor", "cp", [join(TARGET_DIR, triples[0], "release/repotailor"), cliOut]);
  }
  add("put repotailor into the app", "cp", [cliOut, cli]);
  add("sign repotailor", "codesign", codesignArgs(identity, cli));
  add("sign the app", "codesign", codesignArgs(identity, app));
  if (notarize) {
    add("zip the app for notarization", "ditto", ["-c", "-k", "--keepParent", app, zip]);
    add("notarize the app", "xcrun", notarizeArgs(profile, zip), { notary: true });
    add("staple the app", "xcrun", ["stapler", "staple", app]);
  }
  add("disk image folder", "mkdir", ["-p", dmgRoot]);
  add("disk image: app", "ditto", [app, join(dmgRoot, "RepoTailor.app")]);
  add("disk image: Applications link", "ln", ["-sfn", "/Applications", join(dmgRoot, "Applications")]);
  add("build the disk image", "hdiutil", ["create", "-volname", "RepoTailor", "-srcfolder", dmgRoot, "-ov", "-format", "UDZO", dmg]);
  add("sign the disk image", "codesign", codesignArgs(identity, dmg).filter((a) => a !== "runtime" && a !== "--options"));
  if (notarize) {
    add("notarize the disk image", "xcrun", notarizeArgs(profile, dmg), { notary: true });
    add("staple the disk image", "xcrun", ["stapler", "staple", dmg]);
  }
  // Verification. An ad-hoc build cannot pass Gatekeeper, so only the signature is checked.
  add("verify the app signature", "codesign", ["--verify", "--deep", "--strict", "--verbose=2", app]);
  add("verify repotailor", "codesign", ["--verify", "--strict", "--verbose=2", cli]);
  add("verify the disk image signature", "codesign", ["--verify", "--strict", "--verbose=2", dmg]);
  if (!adHoc) {
    add("Hardened Runtime on the app", "codesign", ["-d", "--verbose=2", app], { expect: /flags=0x[0-9a-f]+\(.*runtime.*\)/, capture: "stderr" });
  }
  if (notarize) {
    add("Gatekeeper accepts the app", "spctl", ["--assess", "--type", "execute", "-vv", app], { expect: /source=Notarized Developer ID/, capture: "stderr" });
    add("app ticket stapled", "xcrun", ["stapler", "validate", app]);
    add("disk image ticket stapled", "xcrun", ["stapler", "validate", dmg]);
    add("Gatekeeper accepts the disk image", "spctl", ["--assess", "--type", "open", "--context", "context:primary-signature", "-vv", dmg]);
  }
  add("architectures of repotailor", "lipo", ["-archs", cli]);
  return { steps, dmg, work, app };
}

function main() {
  const args = parseArgs(process.argv.slice(2), OPTIONS);
  const dryRun = Boolean(args["dry-run"]);
  if (process.platform !== "darwin" && !dryRun) throw new Error("macos.mjs runs on macOS");
  const version = args.version ?? agreedVersion();
  if (args.version && args.version !== agreedVersion()) throw new Error(`--version ${args.version} differs from Cargo.toml and tauri.conf.json (node scripts/release/bump.mjs)`);
  const identity = args.identity ?? macosIdentity();
  const adHoc = identity === "-";
  const notarize = !args["no-notarize"] && !adHoc;
  const targets = args.targets ? args.targets.split(",") : TARGETS.macos;
  const out = resolve(ROOT, args.out ?? "target/release-dist");
  const profile = process.env[ENV.notaryProfile];

  if (notarize) {
    const missing = missingEnv("macos");
    if (missing.length > 0) {
      throw new Error(`missing environment: ${missing.join(", ")} (xcrun notarytool store-credentials <name>, then export ${ENV.notaryProfile}=<name>; RELEASING.md)`);
    }
  }
  const run = runner({ dryRun });
  if (!adHoc && !dryRun) {
    const found = run("security", ["find-identity", "-v", "-p", "codesigning"], { capture: true, quiet: true, always: true }).stdout;
    if (!found.includes(`"${identity}"`)) throw new Error(`signing identity not in the keychain: ${identity}`);
  }
  console.log(`RepoTailor ${version} for macOS, identity: ${adHoc ? "ad hoc (test build, not distributable)" : identity}, notarize: ${notarize}`);

  const { steps, dmg, work } = plan({ version, identity, notarize, targets, out, profile });
  if (!dryRun) {
    rmSync(work, { recursive: true, force: true });
    mkdirSync(work, { recursive: true });
  }
  for (const s of steps) {
    step(s.title);
    const wantsOutput = s.expect !== undefined || s.notary;
    const r = run(s.cmd, s.args, wantsOutput ? { capture: true, allowFail: Boolean(s.expect) } : {});
    if (dryRun) continue;
    if (s.notary && !/"status"\s*:\s*"Accepted"/.test(r.stdout)) {
      throw new Error(`notarization was not accepted (xcrun notarytool log <submission id> --keychain-profile ${profile} shows why)\n${r.stdout}`);
    }
    if (s.expect) {
      const text = `${r.stdout ?? ""}${r.stderr ?? ""}`;
      if (!s.expect.test(text)) throw new Error(`${s.title}: expected ${s.expect}`);
    }
  }
  if (!dryRun && !existsSync(dmg)) throw new Error(`the disk image was not written: ${dmg}`);
  console.log(`\n${dryRun ? "[dry run] " : ""}macOS release file: ${dmg}\nNext: node scripts/release/sums.mjs ${args.version ?? version} (after the Windows files are in ${out}).`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    main();
  } catch (e) {
    console.error(`macos: ${e.message}`);
    process.exit(1);
  }
}
