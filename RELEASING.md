# Releasing RepoTailor

RepoTailor is built, signed and packaged on the maintainers' own machines with the scripts in
`scripts/release/`; there is no hosted CI and no automatic upload. Nothing here publishes
anything: every step that does is named as a hand step. There is no updater and no update server
(product principle 2): users update through Homebrew, winget or the website.

| Script | What it does |
| --- | --- |
| `scripts/release/bump.mjs <version>` / `--check` | Sets the version in `Cargo.toml`, `tauri.conf.json` and the `package.json` files, or checks that they agree |
| `scripts/release/macos.mjs` | Universal app and `repotailor`, signs (Hardened Runtime, timestamp), notarizes, staples, builds and signs the DMG, verifies |
| `scripts/release/windows.mjs` | NSIS installers for x64 and arm64 with `repotailor.exe`, signs installer, app and CLI with `signtool`, verifies |
| `scripts/release/sums.mjs <version> [--available]` | Writes `SHA256SUMS` for the three installers; `--available` lists only those present (macOS first, Windows later) |
| `scripts/release/packaging.mjs <version>` | Renders the Homebrew cask and the winget manifests from `packaging/` and `SHA256SUMS` |
| `scripts/release/website.mjs` | Builds the static website (`--check` verifies it, `--require-measured` is the release gate) |
| `scripts/release/public-ready.mjs` | The checks before the repository goes public |

All of them take `--dry-run` where they run commands, which prints the commands instead.

## One-time setup (owner)

1. **macOS signing.** The identity `Developer ID Application: CloudDNA GmbH (D8U27Z2A6H)` must be in
   the login keychain of the release Mac (`security find-identity -v -p codesigning`). Override with
   `RPT_APPLE_SIGNING_IDENTITY` for another machine.
2. **Notarization profile.** `xcrun notarytool store-credentials repotailor-notary` once (Apple ID,
   app-specific password, team `D8U27Z2A6H`; the password goes into the keychain, never into a file).
   Then `export RPT_NOTARY_PROFILE=repotailor-notary` for the release run. Any existing profile of the
   same Apple team works; the variable names it.
3. **Windows signing.** Install the code signing certificate in the certificate store of the Windows
   build machine; `export RPT_WINDOWS_CERT_THUMBPRINT=<SHA-1 thumbprint>` (`RPT_WINDOWS_TIMESTAMP_URL`
   optional, default `http://timestamp.digicert.com`). Needs Visual Studio build tools (x64 and ARM64),
   `signtool` and NSIS (Tauri downloads NSIS itself). With an OV certificate, SmartScreen warns at
   first until the certificate has built a reputation.
4. **Homebrew tap.** Create the repository `clouddnagmbh/homebrew-tap`; the cask goes to `Casks/repotailor.rb`.
5. **winget.** A fork of `microsoft/winget-pkgs` under the company account; manifests go to
   `manifests/c/CloudDNA/RepoTailor/<version>/`.
6. **Website.** `repotailor.com` is served by Vercel from the repository `clouddnagmbh/repotailor-website`
   (project `repotailor-website`, live since 29.11.2026; a push to its `main` deploys). `www` redirects to the apex.

## Release checklist

Work on a clean `main`. Replace `1.0.0` by the version.

1. **Gate.** `scripts/check-all.sh` green on macOS. On Windows by hand: `npm run e2e:tauri -w apps/dev`
   after a release build.
2. **Budgets.** On a quiet machine per platform: `node scripts/perf/run.mjs --check`, then
   `node scripts/check-perf-budgets.mjs --require-all --release`. Copy the results to
   `perf/results.macos.json` and `perf/results.windows.json` (the benchmark page reads both; the
   worse value counts). `perf/results*.json` is not committed.
3. **Public check.** `node scripts/release/public-ready.mjs`.
4. **Version commit.** `node scripts/release/bump.mjs 1.0.0`, then `cargo update --workspace`,
   `npm install --package-lock-only --ignore-scripts`, `node scripts/release/bump.mjs --check`,
   `scripts/check-all.sh --fast`. Commit `Release 1.0.0` with sign-off and tag `v1.0.0`.
   The kit pointer must be a released kit tag.
5. **Network and host checks** on the release builds: `node scripts/check-no-vendor-hosts.mjs` and
   `node scripts/check-network.mjs`.
6. **macOS.** On the release Mac: `node scripts/release/macos.mjs` (a dry run first: `--dry-run`).
   It stops with a clear message if `RPT_NOTARY_PROFILE` is not set. Result:
   `target/release-dist/RepoTailor_1.0.0_macos_universal.dmg`. Test the DMG on a second user account.
7. **Windows.** On the Windows build machine: `node scripts/release/windows.mjs`; copy both installers
   to `target/release-dist/` on the Mac. Install and run one of them on a clean Windows VM:
   `repotailor --version` in a new terminal, and uninstall removes the PATH entry.
8. **Checksums and packaging.** `node scripts/release/sums.mjs 1.0.0`, then
   `node scripts/release/packaging.mjs 1.0.0`. Result in `target/release-dist/packaging/`.
9. **Website.** `node scripts/release/website.mjs --require-measured` (benchmark gate). Then, in
   `repotailor-website`, enter the release in `site.config.mjs` (`downloads`, `version`, `releases`, the files
   with size and SHA-256 from `SHA256SUMS`, `github` once the repository is public), run `npm run check` and
   push after step 12 (hand step: the push deploys).
10. **GitHub release (draft).** `gh release create v1.0.0 --draft --title "RepoTailor 1.0.0" --notes-file launch/release-notes.md target/release-dist/RepoTailor_1.0.0_* target/release-dist/SHA256SUMS`
    Review the draft by hand.
11. **Homebrew.** Copy `packaging/homebrew/Casks/repotailor.rb` into the tap and push. On a fresh macOS user:
    `brew audit --cask --strict clouddnagmbh/tap/repotailor` and `brew install --cask clouddnagmbh/tap/repotailor`
    (needs the release to be public first, so do this right after step 12).
12. **Go public (hand steps, in this order).** Make `clouddnagmbh/repotailor` public, publish the draft release,
    push the tap, submit the winget manifests (`winget validate --manifest <dir>`, `winget install --manifest <dir>`, then the pull request).
13. **Launch.** Send the posts in `launch/` as in `launch/checklist.md`.

## Notes

- A failed notarization prints the submission id; `xcrun notarytool log <id> --keychain-profile "$RPT_NOTARY_PROFILE"` shows why.
- No secret is ever written to a file or a log by these scripts: they name the keychain identity, the
  notarytool profile and the certificate thumbprint, nothing else.
- The release scripts never push, upload or publish.
