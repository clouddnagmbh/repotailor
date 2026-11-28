# Dry run and conflict radar

## Dry run

Actions that rewrite history (rebase, squash, reset, cherry-pick of many commits, cleanup of branches) can be tried first. The plan dialog shows the commands that would run and *Try it* shows the resulting graph and the diff, computed in memory. Your repository is not touched: its `.git` folder is byte-identical afterwards. If you accept, the result is created with exactly the same commit ids you saw (where the result is exact; the dialog says when it is not).

Every plan also shows the equivalent command line, so you can see what RepoTailor is about to do in Git terms.

## Conflict radar

The radar watches your current branch and forecasts a merge against its upstream, against your default branch and against open pull requests. If files would conflict, the repository panel says so ("2 files collide with main"), and the graph shows a hint. *Forecast* lists the files; *Try the merge...* opens a dry run.

The radar works in memory, makes no network requests of its own (it uses what you fetched), and shows only conflicts that your plugins (for example the lockfile merger) would not already resolve.

## Interactive rebase

*Rebase interactively* opens an editor with the oldest commit first: reorder by dragging or with `Alt+Up` / `Alt+Down`, change the action with the menu or the keys `p r e s f d` (pick, reword, edit, squash, fixup, drop). Autosquash picks up `fixup!` and `squash!` commits. A dry run shows the result before you start. If a step stops with a conflict, the *Progress* view lets you continue, skip or abort. A rebase started on the command line shows up there too.

## Stacked branches and Git-Flow

*Stacks* shows branches that build on each other, restacks them after a change below, pushes them from the bottom up and creates a chain of pull requests. Git-Flow (init, start and finish feature, release and hotfix) is built in and writes the same configuration as git-flow AVH.
