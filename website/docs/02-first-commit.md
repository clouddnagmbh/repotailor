# Your first commit

1. **Open a repository.** Press `Cmd+O` (macOS) or `Ctrl+O` (Windows) and pick a folder, or drop in a clone with *Clone* in the start view. Each repository gets a tab. `Cmd+1` to `Cmd+9` (`Ctrl+1` to `Ctrl+9`) switch tabs, `Cmd+P` / `Ctrl+P` is the quick switcher for open and recent repositories.
2. **See your changes.** The *Changes* view lists changed files with their diff. There is no staging step by default: what you see is what the commit will contain. If you prefer the index, turn on *Stage before committing* in the commit form and stage files, hunks or single lines.
3. **Write the message.** Select the files (all are selected at first). The commit form offers your commit template and a Conventional Commits helper. `Cmd+Enter` / `Ctrl+Enter` jumps into the message.
4. **Commit.** From a fresh start, a commit takes three keystrokes. RepoTailor scans the change for secrets first and stops with an explanation if it finds a key or token.
5. **Push.** *Push* sends the branch. A push is always fast-forward; a new branch is published. To force, see [Undo and the time machine](undo-and-time-machine.md) and *Force push with lease*.

## Who is the author?

RepoTailor takes the identity from your Git configuration. If you work with several identities (private, work, client), create *profiles* in Settings: a profile has a name, email, SSH key and signing setting, and applies by folder or by remote URL. The commit carries the identity itself; your Git configuration is never rewritten.

## Signing

Commits can be signed with an SSH key or with GPG (if `gpg` is installed). Turn it on per profile. The history shows the signature state of every commit.

## Hooks

Git hooks run the way `git` runs them: `pre-commit`, `commit-msg`, `pre-push` and the others, with visible output. If a hook fails, you see why, and nothing was changed. You can skip hooks once from the commit form.

## The command palette

`Cmd+K` / `Ctrl+K` opens the command palette. Everything the app can do is in it.
