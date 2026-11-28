# RepoTailor 1.0.0

The first release of RepoTailor: a fast, open Git client for macOS and Windows in which nothing gets lost. Free, Apache 2.0, no account, no telemetry.

## Highlights

- **Undo for everything.** Every action that changes branches or files is an operation with a snapshot before it. `Cmd+Z` / `Ctrl+Z` restores refs and working files exactly. Force push is always with lease, with a backup, and protected branches are locked.
- **Time machine.** Background snapshots of uncommitted work; scrub back through time and restore a file or the whole state.
- **Dry run.** Rebase, squash, reset and cleanup show the resulting graph and diff before anything happens.
- **Conflict radar.** Conflicts with upstream, your default branch and open pull requests show up before you merge.
- **Paste a Git command.** Paste `git rebase -i HEAD~3` or any common form into the palette: RepoTailor explains it, shows a plan and runs it as an undoable operation, without a shell.
- **Repository care and a practice ground.** Branch cleanup with a dry run, large files, a health check, and six hands-on lessons that run on your machine.
- **Team rules.** A `.repotailor.yml` in the repository: commit conventions, protected branches, templates, hooks (run only after you approve them).
- **AI, if you want it, with your own key.** Suggest a commit message, explain a change. Anthropic, OpenAI, Azure OpenAI, Gemini, Mistral, or a local model. You see what is sent first, secrets are masked, and it never changes the repository.
- **`repotailor` command line and MCP server.** The same core as the app. The MCP server is read-only.
- **SAP file formats.** Structure-aware diffs for CDS, SAPUI5 views, i18n bundles and abapGit.
- **Everything a daily client needs.** Staging by hunk and line, interactive rebase with drag and drop, stacked branches, Git-Flow, submodules, sparse checkout, worktrees, LFS without `git lfs`, hooks, SSH, signed commits, pull requests on GitHub, GitLab, Bitbucket, Azure DevOps and Gitea/Forgejo.

## Fast, and measured

Every performance promise is a budget that gates the release; the numbers for macOS and Windows are on the benchmark page of the website.

## Install

- macOS 11 or later (universal, signed and notarized): `brew install --cask clouddnagmbh/tap/repotailor`, or the DMG below.
- Windows 10 or 11 (x64 and ARM64, signed): `winget install CloudDNA.RepoTailor`, or the installer below.

Check files against `SHA256SUMS`. RepoTailor never checks for updates by itself; update with `brew upgrade --cask repotailor`, `winget upgrade CloudDNA.RepoTailor` or a new download.

## Privacy

No account, no telemetry, no update check. The app talks to your Git host and, if you set one up, your AI provider. Nothing else.

## Known limits

- Rebase: `--rebase-merges` and `exec`/`break`/`label` steps are not supported in the editor; use the command line for those.
- Pasted commands with pipes, redirects or variables are explained and declined.
- Linux builds are not provided.
- Windows: SmartScreen may warn until the signing certificate has a reputation.

Documentation: https://repotailor.com/docs/index.html. Report problems at https://github.com/clouddnagmbh/repotailor/issues.
