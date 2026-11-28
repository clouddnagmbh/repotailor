# RepoTailor

A fast, open Git client for macOS and Windows in which nothing gets lost.

RepoTailor is free and open source (Apache 2.0): no account, no telemetry, no limits on
repositories, private ones included. It is built on a Rust core ([gitoxide](https://github.com/GitoxideLabs/gitoxide)),
Tauri 2 and Svelte 5, with the command line `repotailor` and a read-only MCP server on the same core.

## What makes it different

- **Undo for everything.** Every action that changes branches or files has a plan, a backup
  and an undo (`Cmd+Z` / `Ctrl+Z`), restoring refs and working files byte for byte.
- **Time machine.** Snapshots of uncommitted work in the background; scrub back and restore.
- **Dry run.** Rebase, squash and reset show the resulting graph and diff before they happen.
- **Conflict radar.** Conflicts with upstream, your default branch or open pull requests appear
  before you merge.
- **The repository is the truth.** No database next to your repository; `git status` in a
  terminal always agrees with the app.
- **Fast, with budgets.** Start, memory, large graphs and large diffs have budgets that gate every
  release: [`perf/budgets.toml`](perf/budgets.toml), results on the website.
- **Everything a daily client needs.** Staging by hunk and line, interactive rebase, stacked
  branches, Git-Flow, submodules, sparse checkout, worktrees, LFS, hooks, SSH and HTTPS, signing,
  pull requests on GitHub, GitLab, Bitbucket, Azure DevOps and Gitea/Forgejo, structural diffs
  (including SAP file types), team rules in `.repotailor.yml`, optional AI help with your own key.

## Install

| | |
| --- | --- |
| macOS 11+ (universal, signed, notarized) | `brew install --cask clouddnagmbh/tap/repotailor` or the `.dmg` from the [releases](https://github.com/clouddnagmbh/repotailor/releases) |
| Windows 10/11 (x64, ARM64, signed) | `winget install CloudDNA.RepoTailor` or the installer from the [releases](https://github.com/clouddnagmbh/repotailor/releases) |

The installers contain the `repotailor` command. Every file is listed with its SHA-256 in
`SHA256SUMS` on the release page. RepoTailor never checks for updates by itself: update with
`brew upgrade --cask repotailor`, `winget upgrade CloudDNA.RepoTailor` or a new download.

Links open the app: [Clone in RepoTailor](repotailor://clone?url=https%3A%2F%2Fgithub.com%2Fclouddnagmbh%2Frepotailor-sample.git)
fills in the clone dialog (nothing is cloned until you confirm), `repotailor://open?path=<folder>` and
`repotailor open <folder>` open a folder as a tab.

Documentation: [`website/docs/`](website/docs/) (also published on the website).

## Principles

1. **The repository is the truth.** RepoTailor keeps no state that `git` cannot read.
2. **No account, ever.** The app talks only to your Git host and, if you choose, your AI provider.
3. **Nothing gets lost.** Every action that changes refs or files has a plan, a backup and an undo.
4. **Secrets stay local.** OS keychain only, never files or logs.
5. **Performance is a feature with a budget.** See [`perf/budgets.toml`](perf/budgets.toml).

## Build from source

You need Rust (the toolchain is pinned in `rust-toolchain.toml`) and Node 24 or later.

```sh
git clone --recurse-submodules https://github.com/clouddnagmbh/repotailor
cd repotailor
npm ci --ignore-scripts
npm run dev -w apps/desktop      # run the app
npm run build -w apps/desktop    # release build without installer
cargo build -p rpt-cli --release  # the repotailor command
```

A build from this repository is the complete Free edition. The local gate that every commit
passes is `scripts/check-all.sh`; releases are built with the scripts in `scripts/release/`
(see [`RELEASING.md`](RELEASING.md)).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Every commit needs a DCO sign-off (`git commit -s`).

## License

Apache License 2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE). The name and logo are not
covered by the license, see [TRADEMARKS.md](TRADEMARKS.md). "Git" is a trademark of the
Software Freedom Conservancy; RepoTailor is not affiliated with the Git project.
