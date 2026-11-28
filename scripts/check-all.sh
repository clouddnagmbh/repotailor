#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# Copyright 2026 The RepoTailor Authors
#
# The local gate: every check of .github/workflows/ci.yml that runs on this machine, in order,
# stopping at the first failure. RepoTailor runs no hosted CI (decided 27.11.2026); a commit is
# green when this script passes. Windows-only checks (e2e:tauri) and the release perf run are
# separate (see CLAUDE.md). Usage: scripts/check-all.sh [--fast]  (--fast skips Playwright).
set -euo pipefail
cd "$(dirname "$0")/.."

export RUSTFLAGS="${RUSTFLAGS:--D warnings}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
fast=0
[[ "${1:-}" == "--fast" ]] && fast=1

step() { printf '\n== %s\n' "$*"; }

step "submodule"; git submodule update --init --quiet
step "npm ci"; npm ci --ignore-scripts --no-audit --no-fund >/dev/null
step "licenses (npm)"; npm run check:licenses
step "script tests"; npm run test:scripts
step "license headers"; node scripts/check-license-headers.mjs
step "dco"; base="$(git merge-base HEAD origin/main 2>/dev/null || git rev-list --max-parents=0 HEAD)"; node scripts/check-dco.mjs "$base..HEAD"
step "cargo fmt"; cargo fmt --all --check
step "cargo clippy"; cargo clippy --workspace --all-targets --locked -- -D warnings
step "cargo test"; cargo test --workspace --locked
step "cargo deny"; cargo deny --all-features check
# The WASM plugins are workspaces of their own (wave 3, strand G; `sap`: wave 4, strand G, bundled
# once it is built): native tests, licences, and the checked-in plugins/dist/*.wasm must be what the
# sources build to.
for p in plugins/structure plugins/lockfile plugins/sap; do
  step "$p"; (cd "$p" && cargo test --locked && cargo deny --all-features --config ../../deny.toml check)
done
step "plugins reproducible"; node scripts/build-plugins.mjs --check
for w in apps/ui apps/dev apps/desktop; do step "check $w"; npm run check -w "$w"; done
step "unit apps/ui"; npm test -w apps/ui
step "unit apps/desktop"; npm test -w apps/desktop
if [[ $fast == 0 ]]; then step "playwright (mock)"; npm run e2e -w apps/dev; fi
if command -v gitleaks >/dev/null; then step "secrets"; gitleaks git --no-banner --redact --config .gitleaks.toml --log-opts=HEAD .; fi
# Needs a release build, so not part of the gate: node scripts/check-network.mjs [--with-repo <path>]  (G-13 network capture)
step "canaries"; ci/canary/run.sh
printf '\nALL CHECKS GREEN\n'
