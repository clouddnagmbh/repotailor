# Switcher checklist (Fork and Tower)

What someone moving from Fork or Tower expects to find in RepoTailor, feature by feature. It is the
acceptance list of wave 3 ("no switcher misses anything", gate point W3-3 in
[`docs/wellen/welle-3.md`](wellen/welle-3.md)): the wave is done when every line is ticked.

Each line names where the feature lives and what decides it: a gate point of an earlier wave
(`welle-0.md` … `welle-2.md`) or of wave 3 (strands A–H). The status is that of the gate points
it names (☑ all of them green, ◐ some, ☐ none), as of 27.11.2026; it is updated with them. W3-3
is green when every line is ☑ and the gate demo W3-9 has shown the wave 3 lines by hand.

Status 28.11.2026 (quer gegen die Gate-Dokumente geprüft, keine falsche Verweisung gefunden): every wave 3 line is ☑ or waits only for a hand demo (A-9, B-6, C-6, F-4…F-6, G-4, H-4, listed under "Vorführungen von Hand" in `welle-3.md`). Update 28.11.2026: the gate documents of waves 1, 2 and 4 were brought up to date against the passing tests; profiles, undo, parking and the secret scan are now ☑ here, while GitHub/GitLab pull requests (F-6) and the dry run (C-5) wait only for a hand demo. W3-3 stays ◐ until the hand demos are done.

| Area | Feature | Where | Decided by | Status |
| --- | --- | --- | --- | --- |
| **Repositories** | Several repositories in tabs, reorder, keyboard switch (⌘/Ctrl+1…9, Ctrl+Tab) | wave 0 | G-10, `tabs.spec.ts` | ◐ |
| | Quick switcher for open and recent repositories (⌘/Ctrl+P) | wave 1, C | C-3 | ☑ |
| | Clone (HTTPS, SSH) and init from the app | wave 1, C | C-5 | ◐ |
| | Status per tab: branch, ahead/behind, number of changes | wave 1, C | C-1 | ☑ |
| | Fetch in the background, quiet errors | wave 1, C | C-4 | ☑ |
| | Worktrees: list | wave 1, C | C-2 | ☑ |
| | Worktrees: create and remove, open as tab | wave 3, D | D-6 | ☑ |
| | Submodules: status, init, update (recursive), add, remove | wave 3, D | D-1, D-2, D-3 | ☑ |
| | Open a submodule in its own tab, commit the new pointer in the parent | wave 3, D | D-4 | ☑ |
| | Sparse checkout (cone patterns) | wave 3, D | D-5 | ☑ |
| | Git LFS: see LFS files, download with progress, track and untrack patterns | wave 3, E | E-4, E-6 | ☑ |
| | Git LFS: works on checkout, commit, push without `git lfs` installed | wave 3, E | E-1, E-4, E-5 | ☑ |
| **Remotes and accounts** | SSH with agent, key generation and import, known hosts | wave 1, A | A-1 … A-8 | ◐ |
| | HTTPS credentials in the keychain | wave 1, F | F-4 | ☑ |
| | Several remotes: add, rename, change URL, remove | kit actions (wave 1, F) | F-7, kit wizard tests | ☑ |
| | Identities per folder or remote (profiles), "commit as" | wave 1, E | E-1 … E-6 | ☑ |
| | Hosts: GitHub, GitLab | wave 1, F | F-6 | ◐(F-6 against GitHub by hand) |
| | Hosts: Bitbucket (Cloud, Data Center), Azure DevOps (Services, Server), Gitea/Forgejo, self-hosted | wave 3, H | H-1 … H-4 | ◐ (H-4 by hand) |
| **Changes and commit** | Changes without staging (default) and with a staging view | wave 1, B | B-2, B-3 | ☑ |
| | Stage and unstage files, hunks and single lines | wave 1, B | B-1 | ☑ |
| | Discard hunks or lines, with a way back | wave 1, B | B-4 | ☑ |
| | Commit templates, Conventional Commits help, amend | wave 1, F | F-2 | ☑ |
| | Sign commits with SSH or GPG, show signature state | wave 1, D | D-1 … D-5 | ◐ |
| | Commit in at most 3 keystrokes from app start | wave 1, F | F-8 | ☑ |
| | Git hooks run (pre-commit, commit-msg, pre-push, post-*) with visible output | wave 3, F | F-1, F-2, F-4 | ☑ |
| | Skip hooks once ("--no-verify") | wave 3, F | F-3 | ☑ |
| | Secret scan before commit and push | wave 1, F; wave 2, F | F-3 (w1), F-1 (w2) | ☑ |
| **Diff** | Line diff, word diff, side by side or inline | kit viewers (wave 0) | G-10, `git-views.spec.ts` | ◐ |
| | Image diff | kit viewers (wave 0) | `ImageDiff`, `git-views.spec.ts` | ◐ |
| | Large files diff smoothly (10 MB) | wave 3, G | G-7 | ☑ |
| | Structure diff: JSON, YAML, XML, CSV, TOML; syntax-aware diff for code; ignore formatting; moved code | wave 3, G | G-4, G-6 | ◐ |
| | External diff tool (`diff.tool`, Kaleidoscope, Beyond Compare, VS Code, …) | wave 3, F | F-6 | ☑ |
| **History** | Commit graph for 100 000+ commits | wave 0 | G-10, `git_graph_large` | ◐ |
| | Search by message, author, path; file history; blame | wave 0 | G-10 | ◐ |
| | Reflog | wave 0 | `git_reflog`, G-11 | ◐ |
| | Commit details with signature badge | wave 1, D | D-5 | ◐ |
| **Branches and tags** | Create, switch, rename, delete branches; track remote branches | kit actions (wave 1, F) | F-7 | ☑ |
| | Create, delete, push tags | kit actions (wave 1, F) | F-7, kit wizard tests | ☑ |
| | Switching branches without stashing (changes parked per branch) | wave 2, E | E-1 … E-5 | ☑ |
| | Stashes: create (also partial), apply, drop | kit actions (wave 1, F) | F-7, kit wizard tests | ☑ |
| | Git-Flow: init, start and finish feature, release, hotfix | wave 3, C | C-5 | ☑ |
| | Stacked branches: stack view, restack after a change below, push the stack, PR chain | wave 3, C | C-1 … C-6 | ◐ |
| **Merge, rebase, rewrite** | Merge with conflict view (3-way, pick a side per file or hunk), abort any time | wave 1, F | F-5 | ☑ |
| | External merge tool (`merge.tool`) | wave 3, F | F-6 | ☑ |
| | Cherry-pick, revert, reset (keep or discard changes) | kit actions (wave 1) | kit wizard tests, C-1 (w2) | ◐ |
| | Interactive rebase: reorder, squash, fixup, reword, edit, drop | wave 3, A | A-2, A-9 | ◐ (A-9 by hand) |
| | Rebase onto a branch, continue, skip, abort (also of a rebase started on the command line) | wave 3, A | A-4 | ☑ |
| | Autosquash of `fixup!`/`squash!` commits | wave 3, A | A-2 | ☑ |
| | Pull with rebase (also from `pull.rebase`) | wave 3, A | A-7 | ☑ |
| | Drag and drop in the graph: commit on branch = cherry-pick, branch on branch = merge or rebase, reorder commits | wave 3, A | A-9 | ◐ (A-9 by hand) |
| | Edit the message of an older commit | wave 3, A | A-2 (reword) | ☑ |
| **Push** | Push, publish a new branch, fast-forward only by default | wave 1, F | F-4 | ☑ |
| | Force push, always with lease (`--force-with-lease`, `--force-if-includes`), with backup | wave 3, B | B-1 … B-3, B-5 | ☑ |
| | Protected branches (`main`, `release/*` by default, configurable) | wave 3, B | B-4, B-6 | ☑ |
| **Pull requests** | Create a pull request after pushing | wave 1, F | F-6 | ◐(F-6 against GitHub by hand) |
| | Pull requests on the new hosts (list, read, comment, review, CI state, create) | wave 3, H | H-2, H-3 | ◐ (H-4 by hand) |
| **Safety net** | Undo of every action (⌘/Ctrl+Z), redo | wave 2, B | B-1 … B-6 | ☑ |
| | Backup before every rewrite; snapshots of uncommitted work; timeline with restore | wave 2, A | A-1 … A-8 | ◐ |
| | Dry run of rewriting actions (graph and diff before accepting) | wave 2, C | C-1 … C-5 | ◐(C-5 demo by hand) |
| | Conflicts shown before they happen (against upstream, main, open PRs) | wave 2, D | D-1 … D-6 | ☑ |
| **Working with the app** | Command palette, everything by keyboard | wave 0 (kit shell) | G-10 | ◐ |
| | Light and dark mode | kit styles (wave 0) | G-10 | ◐ |
| | Open the repository in Terminal, Finder/Explorer or the editor | wave 3, F | F-6 | ☑ |
| | Plugins (WASM): structure diff and mergers, lockfile conflicts resolved by entry; SAP (CDS, UI5, i18n, abapGit) in wave 4 | wave 3, G; wave 4, G | G-1 … G-6 | ◐ |
| | No account, no telemetry, private repositories free | waves 0–2 | G-13, W2-5 | ◐ |

## Wave 4 additions (gate point W4-8)

What wave 4 adds for a switcher, and the lines above it completes. The status is that of the gate
points named in [`docs/wellen/welle-4.md`](wellen/welle-4.md) (A-1 … G-6); the points marked "by hand"
are listed under "Vorführungen von Hand" there.

| Area | Feature | Where | Decided by | Status |
| --- | --- | --- | --- | --- |
| **Learning Git** | Paste a Git command from a tutorial or a colleague: explained in plain words, shown as a plan (a dry run when it rewrites), run as an operation with undo; never in a shell | wave 4, A | A-1 … A-5, A-7 | ☑ (A-7 demo by hand) |
| | Every action shows the equivalent Git command line | wave 4, A | A-5, A-6 | ☑ |
| | Practice ground: six lessons in a local repository with its own remote, no network | wave 4, C | C-1 … C-4 | ☑ (C-5 by hand) |
| **Repository care** | Clean up merged, gone and stale local branches (one operation, undo restores all) | wave 4, B | B-1, B-2, B-5 | ☑ |
| | Large files in the history, repository health with fixes | wave 4, B | B-3, B-4, B-5 | ☑ |
| **Teams** | Team rules in `.repotailor.yml`: protected branches, Conventional Commits, issue key, sign-off, branch names, templates; hooks only after approval | wave 4, D | D-1 … D-7 | ☑ |
| **AI** | Suggest a commit message, explain a commit or diff; your own key in the keychain, the call shown first, secrets masked, off per device, repository or file | wave 4, E | E-1 … E-5, E-7 | ☑ (E-6, E-7 demo with a real key by hand) |
| **Command line and agents** | `repotailor` in the terminal (status, log, run, undo, timeline, rules, maintenance, practice, ai), same results as the app (`--json`) | wave 4, F | F-1 … F-3 | ☑ |
| | MCP server for AI assistants, read-only, secrets masked | wave 4, F | F-4, F-5 | ☑ (F-5 by hand) |
| **SAP** | Structure diff for CDS, UI5 views, i18n and abapGit | wave 4, G | G-1 … G-6 | ☑ (G-6 demo by hand) |
| **Everything** | Undo for every write wave 4 adds, from the app and from the CLI | wave 4 | W4-3 | ☑ |

## Later (decided, not part of waves 3 and 4)

| Feature | Wave | Why later |
| --- | --- | --- |
| Built-in terminal window | later (not in wave 4) | Fork starts the system terminal (line "Open in Terminal" above); a terminal inside the app is new code with its own security questions. |
| Git LFS file locking (`git lfs lock`) | later | Tower offers it; needs the lock API of each host. Open decision 2 in `welle-3.md`. |
| Rebase keeping merges (`--rebase-merges`) | later | Rarely used from a GUI. |
