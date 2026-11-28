# The gittailor command line

`gittailor` is the same core as the app, as a command. It is installed with the app (see [Installation](installation.md)). Everything it does that changes a repository is an operation with a snapshot before it, so the app's time machine shows it and can undo it.

```
gittailor --help
gittailor status
gittailor log --limit 20
gittailor show HEAD
gittailor branches
gittailor timeline
gittailor snapshot
gittailor undo
gittailor radar
gittailor explain-command "git rebase -i HEAD~3"
gittailor run "git switch -c feature/login"
gittailor maintenance branches
gittailor practice list
gittailor rules check --message "fix: handle empty input"
```

## Reading and writing

| Command | What it does | Changes the repository |
| --- | --- | --- |
| `status`, `log [--limit n]`, `show <rev>`, `branches` | Read the repository | no |
| `timeline`, `radar` | Operations, snapshots and the conflict forecast | no |
| `snapshot`, `restore <point>`, `undo`, `redo` | Time machine and undo | yes |
| `explain-command "<git ...>"` | Explains a pasted Git command and what GitTailor would do | no |
| `run "<git ...>"` | Runs a pasted Git command as a GitTailor operation, without a shell | yes |
| `maintenance [branches\|large-files\|health]` | Report; `maintenance cleanup <branch...>` removes local branches | `cleanup` only |
| `practice [list\|start <lesson>\|progress]` | The practice ground | `start` |
| `rules [show\|check --message <text>]` | Team rules of `.gittailor.yml` | no |
| `ai commit-message`, `ai explain <rev>` | AI help, shows what it sends first | no |
| `mcp [<path>]`, `version`, `help` | MCP server, version, help | no |

A command that writes prints its plan and asks for confirmation. Use `--yes` in scripts. Add `--json` to any command for machine-readable output, with the same structure the app uses.

## Exit codes

0 means done, 1 means the action was refused or a rule was violated, 2 means a wrong call or an unavailable feature.

## Pasted Git commands

`run` and `explain-command` understand `git <subcommand> ...` for the common forms of switch, checkout, branch, merge, pull, push, fetch, remote, stash, revert, cherry-pick, reset, restore, tag, commit, rebase, add, rm --cached, clone, log, status, diff, show and blame. They never start a shell: no pipes, no redirects, no variables. Anything else is explained and declined ("Run this in a terminal"). In the app, paste a line starting with `git` into the command palette, or use *Paste Git command...*.

## As a commit-msg hook

`gittailor rules check --message-file "$1"` works as a `commit-msg` hook and in a CI job.

## Open in GitTailor and links

`gittailor open <folder>` starts GitTailor with the folder as a tab, or tells the running app to open it. The installers add "Open in GitTailor" to the context menu of folders and of the folder background on Windows, and a folder is offered as a document in the Finder's *Open With* on macOS.

Links work from web pages, issues and chats:

- `gittailor://open?path=<absolute folder>` opens the folder as a tab.
- `gittailor://clone?url=<address>` opens the clone dialog with the address filled in. Nothing is cloned until you confirm, and you choose the target folder. Only `https://`, `ssh://` and `git@host:path` addresses are accepted, without credentials in them.

Percent-encode the parameter. A "Clone in GitTailor" link for a repository on GitHub:

```html
<a href="gittailor://clone?url=https%3A%2F%2Fgithub.com%2Facme%2Fapp.git">Clone in GitTailor</a>
```
