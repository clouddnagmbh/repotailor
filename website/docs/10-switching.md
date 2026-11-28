# Switching from Fork or Tower

What people moving from Fork or Tower look for, and where it is in RepoTailor.

| You are used to | In RepoTailor |
| --- | --- |
| Repositories in tabs, quick switcher | Tabs, `Cmd+1` to `Cmd+9`, `Cmd+P` quick switcher |
| Clone and init | Clone and init from the start view, over HTTPS and SSH |
| Status per repository, fetch in the background | Branch, ahead and behind, number of changes per tab; background fetch, errors stay quiet |
| Staging of files, hunks and lines | *Stage before committing* mode with hunks and lines; the default is committing without staging |
| Discarding changes | Discard hunks or lines, with a way back |
| Commit templates, amend | Template, Conventional Commits helper, *Change last commit...* |
| Signed commits | SSH and GPG signing, signature badge in the history |
| Hooks | Run like `git` runs them, with output, skip once |
| Diff, word diff, image diff | Side by side and inline, word level, images; 10 MB files stay smooth |
| Structural diff | Plugins for JSON, YAML, XML, CSV, TOML, SAP |
| External diff and merge tools | `diff.tool` and `merge.tool`, Kaleidoscope, Beyond Compare, VS Code and others |
| Graph, search, blame, file history, reflog | All of them; the graph handles 100,000 commits |
| Branches, tags, stash, Git-Flow | All of them; also stacked branches |
| Interactive rebase, drag and drop in the graph | Editor with drag, dry run first; drop a commit on a branch to cherry-pick, a branch on a branch to merge or rebase |
| Force push | Always with lease and a backup; protected branches locked |
| Submodules, sparse checkout, worktrees, LFS | All of them; LFS works without `git lfs` installed |
| Pull requests | GitHub, GitLab, Bitbucket, Azure DevOps, Gitea and Forgejo |
| Undo | Undo for everything, plus time machine, dry run and conflict radar |
| Open in Terminal, Finder or editor | *Open in...* on the repository |
| Account | None. Free for private repositories too |

## Habits that differ

- **No staging by default.** Select the files and commit. Turn staging on in the commit form if you want it.
- **Undo is global.** `Cmd+Z` in the app undoes the last operation, also one the command line made.
- **Your Git configuration stays yours.** RepoTailor does not write it; the commit carries the identity of the active profile.
- **The terminal still works.** `git status` agrees with the app at all times, because the repository is the single source of truth.
