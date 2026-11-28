# Undo and the time machine

Nothing gets lost is not a slogan here, it is a rule: every action that changes branches or files has a plan, a backup point and an undo.

## Undo and redo

`Cmd+Z` / `Ctrl+Z` undoes the latest action, `Cmd+Shift+Z` / `Ctrl+Shift+Z` redoes it. This covers commit, checkout, merge, rebase, reset, pull, push, branch and tag changes, stash, discarding lines, conflict resolution and more. After an action a hint shows "Undo" for a few seconds. Undo is itself an action, so you can undo an undo.

Undo restores branches and working files exactly. If something else changed the same branches in the meantime (for example, a colleague pushed, or you committed in a terminal), undo refuses and tells you why instead of overwriting.

**Pushing** can be undone only while the remote branch still points where you pushed it, with a lease. On `main`, `master` and `release/*` this needs `git config repotailor.undoProtectedPush true`; otherwise RepoTailor suggests a revert commit.

## Backups before rewriting

Before any action that rewrites history, RepoTailor creates a backup ref under `refs/repotailor/backup/`. It is an ordinary Git ref, so `git reflog` and `git branch` can show it. A force push is always `--force-with-lease`, and protected branches (`main`, `release/*` by default) are locked until you unlock them.

## The time machine

RepoTailor takes snapshots of your uncommitted work in the background (every five minutes by default, only when something changed) and always before an action. Open *Time machine...* from the repository menu. A slider moves through time; the preview shows branches, commits, files and diffs of that moment. You can restore a single file or the whole state. Restoring is an action too, and can be undone.

Snapshots live in the repository as refs under `refs/repotailor/snapshots/`. Settings: on or off, interval, how many days to keep (14 by default), and the maximum size of a single file (10 MiB). A snapshot never touches your index or working files.

## If the app was interrupted

If RepoTailor or the machine stops in the middle of an action, the next start asks whether to go *back* to before the action or *keep* what was done. Both are safe; the state before is always kept.

## Parked changes: switching without stash

When you switch branches with uncommitted changes, RepoTailor can park them on the branch you leave and bring them back when you return. They are stored as ordinary stash-like commits under `refs/repotailor/parked/`.
