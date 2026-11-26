# GitTailor

A fast, open Git client for macOS and Windows in which nothing gets lost.

GitTailor is free and open source (Apache 2.0): no account, no telemetry, no limits on
repositories, private ones included. It is built on a Rust core (gitoxide), Tauri 2 and
Svelte 5, and shares its Git core with RequestTailor
through the `tailor-kit` repository.

> **Status:** early development (wave 0, foundation). Nothing is released yet.

## Principles

1. **The repository is the truth.** GitTailor keeps no state that `git` cannot read.
2. **No account, ever.** The app talks only to your Git host and, if you choose, your AI provider.
3. **Nothing gets lost.** Every action that changes refs or files has a plan, a backup and an undo.
4. **Secrets stay local.** OS keychain only, never files or logs.
5. **Performance is a feature with a budget.** See [`perf/budgets.toml`](perf/budgets.toml).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Every commit needs a DCO sign-off (`git commit -s`).

## License

Apache License 2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE). The name and logo are not
covered by the license, see [TRADEMARKS.md](TRADEMARKS.md).
