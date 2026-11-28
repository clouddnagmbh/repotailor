// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Release configuration of RepoTailor (wave 4, strand H; interface). No secrets: signing material
// stays in the keychain (macOS) and the certificate store (Windows); this file only names it.
// Built and signed locally (no hosted CI, decided 27.11.2026) by scripts/release/{macos,windows}.mjs.
// There is no updater and no update server (decided 27.11.2026): updates come through Homebrew,
// winget and the website download.

/** The repository whose GitHub releases carry the files (the Git host, not a CloudDNA server). */
export const REPOSITORY = "clouddnagmbh/repotailor";
export const HOMEBREW_TAP = "clouddnagmbh/homebrew-tap";
export const HOMEBREW_CASK = "repotailor";
export const WINGET_ID = "CloudDNA.RepoTailor";
export const WEBSITE_DOMAIN = "repotailor.com";
export const BUNDLE_ID = "com.repotailor.desktop";

/** macOS signing identity (in the keychain of the release Mac; its name is not a secret). */
export const MACOS_SIGNING_IDENTITY = "Developer ID Application: CloudDNA GmbH (D8U27Z2A6H)";

/** Environment variables the release scripts read. Values never go into a file. */
export const ENV = {
  /** `xcrun notarytool store-credentials <name>`, created once by the owner. */
  notaryProfile: "RPT_NOTARY_PROFILE",
  /** Overrides `MACOS_SIGNING_IDENTITY` (another machine, a test certificate). */
  macosIdentity: "RPT_APPLE_SIGNING_IDENTITY",
  /** SHA-1 thumbprint of the code signing certificate in the Windows certificate store. */
  windowsThumbprint: "RPT_WINDOWS_CERT_THUMBPRINT",
  /** RFC 3161 timestamp service for signtool (default `WINDOWS_TIMESTAMP_URL`). */
  windowsTimestamp: "RPT_WINDOWS_TIMESTAMP_URL",
};

export const WINDOWS_TIMESTAMP_URL = "http://timestamp.digicert.com";

/** Targets per platform: macOS one universal app, Windows one installer per architecture. */
export const TARGETS = {
  macos: ["universal-apple-darwin"],
  windows: ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"],
};

/** The files of release `version` (without `v`), in the order `SHA256SUMS` lists them. */
export function artifacts(version) {
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) throw new Error(`not a version: ${version}`);
  return [
    `RepoTailor_${version}_macos_universal.dmg`,
    `RepoTailor_${version}_windows_x64-setup.exe`,
    `RepoTailor_${version}_windows_arm64-setup.exe`,
    "SHA256SUMS",
  ];
}

/** The release URL of a file (the download page and the cask/winget manifests point here). */
export function downloadUrl(version, file) {
  return `https://github.com/${REPOSITORY}/releases/download/v${version}/${file}`;
}

/** The environment variables `platform` needs that are not set (a release script fails early with this list). */
export function missingEnv(platform, env = process.env) {
  const need = platform === "macos" ? [ENV.notaryProfile] : platform === "windows" ? [ENV.windowsThumbprint] : null;
  if (!need) throw new Error(`unknown platform: ${platform}`);
  return need.filter((name) => !env[name]);
}
