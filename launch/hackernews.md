# Hacker News

**Title:** Show HN: RepoTailor, a Git client with undo for everything (macOS, Windows, Apache 2.0)

**Link:** https://github.com/clouddnagmbh/repotailor

**First comment (post right after submitting):**

Hi HN. RepoTailor is a desktop Git client I wanted for myself: Rust core on gitoxide (no libgit2, and no git binary needed), Tauri for the shell. It is Apache 2.0, has no account and no telemetry, and the free build is the complete one.

The idea is that nothing gets lost. Every action that changes refs or files is an operation with a snapshot before it, so Cmd+Z restores branches and working files byte for byte, including after a rebase or a force push (always with lease, with a backup ref). A "time machine" snapshots uncommitted work in the background. Rewrites have a dry run that shows the graph and the diff before anything happens, and a conflict radar forecasts a merge against upstream, main and open PRs in memory.

Some design decisions that might interest you:

- The repository is the only state. Snapshots, the operation log and parked changes are refs under `refs/repotailor/` and files under `.git/repotailor/`, so `git` can read them and the app never disagrees with `git status`.
- You can paste a git command (`git rebase -i HEAD~3`) and it gets explained, planned and run as an undoable operation. It parses the command like a shell would but never starts one.
- The CLI (`repotailor`) and a read-only MCP server run on the same core as the app.
- Performance has budgets that gate releases (start, memory, 100k-commit graph, 10 MB diff, 100-commit rebase); the measurements for macOS and Windows are on the website.
- No update checker: it makes no connection except to your Git host and, if you configure it, your AI provider. There is a network-capture test for that.

What it does not do: Linux builds (not yet), merge-preserving rebases, and shells in pasted commands. Happy to hear what is missing for your workflow.

Download and docs: https://repotailor.com
