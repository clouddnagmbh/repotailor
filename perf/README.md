# Performance budgets

The budgets are release gates (product principle 5): a build fails when one is exceeded or, with
`--require-all`, not measured. Thresholds live only in [`budgets.toml`](budgets.toml); this file
says what is measured and how. Definitions follow RequestTailor's `perf/README.md`:

- **Cold start**: median from process start to the first interactive frame, release build.
- **Memory**: app plus webview processes in the operating system's own number (macOS footprint,
  Windows private working set), not the RSS sum.
- **"Without jank"**: p95 interval of animation frames at most 20 ms (a dropped frame costs at
  least 33 ms; 16.7 ms would fail smooth runs at random).

| Metric | Budget | Measured by | Since |
| --- | --- | --- | --- |
| `cold_start` | ≤ 500 ms | desktop release build, median of 9 starts (release gate) | wave 0 |
| `idle_memory` | ≤ 150 MB | desktop release build, one repository open (release gate) | wave 0 |
| `git_status_large` | ≤ 300 ms | working copy, 50 000 files, 100 changed, native | wave 0 (from RequestTailor) |
| `git_graph_native` | ≤ 1500 ms | native part of `git_graph_large`: first page (2000 rows) of 100 000 commits | wave 0 |
| `git_graph_large` | ≤ 1500 ms | graph of 100 000 commits, first page native plus first rows visible (`graph-view` part) | wave 0 (from RequestTailor) |
| `git_graph_frame` | ≤ 20 ms | p95 frame interval while scrolling the graph (10 000 commits, Chrome, mock backend) | wave 0 (from RequestTailor) |
| `commit_keystrokes` | ≤ 3 | keystrokes from app start to a commit | wave 1 |
| `repo_switch` | ≤ 150 ms | tab switch until the changes view is interactive | wave 1 |
| `snapshot_write` | ≤ 200 ms | time machine snapshot, 100 changed files | wave 2 |
| `conflict_forecast` | ≤ 500 ms | in-memory merge forecast, 1000 changed files | wave 2 |
| `rebase_100` | ≤ 2000 ms | rebase of 100 commits without conflicts | wave 3 |
| `large_diff_frame` | ≤ 20 ms | p95 frame interval, diff of a 10 MB file | wave 3 |
| `palette_open` | ≤ 50 ms | command palette: key press until the first result (500 commands, median of 9; `node scripts/perf/run.mjs --only palette`) | wave 8 |
| `branch_switcher` | ≤ 16 ms | branch switcher: p95 per key press, 5 000 refs (`--only palette`) | wave 8 |
| `sync_popover` | ≤ 100 ms | sync popover: click until drawn, 1 000 commits capped to 200 (`sync-popover` part) | wave 8 |
| `stats_activity` | ≤ 1500 ms | activity statistics (calendar days, weekdays, hours), 100 000 commits, background, shipped service `rpt_app::stats::Stats` (`examples/perf_stats.rs`, `scripts/perf/stats.mjs`) | wave 8 |
| `viz_branch_map` | ≤ 200 ms | the kit's branch map, 500 branches, from the call until one painted frame in Chrome (`apps/dev/viz-map.html`, `e2e-perf/viz-map.measure.ts`, `scripts/perf/viz-map.mjs`) | wave 8 |

CI measures on macOS and Windows and takes the worse value. `cold_start` and `idle_memory` are
release gates: CI reports them, and before every release
`node scripts/check-perf-budgets.mjs --require-all --release` runs on a quiet machine.

## Git core (`git_status_large`, `git_graph_native`, `git_graph_large`)

Same fixtures, warm-up and median rules as RequestTailor, but measured through RepoTailor's own
read path: `rpt_app::git::read` with RepoTailor's profile, which opens the repository on every
call, so each sample includes opening it (what the app, CLI and MCP do). Fixtures are made by
`scripts/perf/git.mjs` with the real `git` in a temporary folder and deleted afterwards.
`node scripts/perf/run.mjs --only status,graph` (also part of the default run) builds the release
examples `crates/rpt-app/examples/perf_{status,graph}.rs` and writes `perf/results.json`.

- `git_status_large`: 50 000 tracked files in nested folders, 100 changed (40 modified, 30 new,
  30 deleted). One sample is `read::working_copy`; one warm-up run, then the median of nine. The
  example fails if the working copy does not list exactly 100 files.
- `git_graph_native`: 100 000 commits from `git fast-import` (main line, feature branches,
  octopus merges, a second root). One sample is `read::graph` for the first 2000 rows (all
  refs); one warm-up run, then the median of five. It is the native part of `git_graph_large`.
- `git_graph_large` = `git_graph_native` + the view part (`node scripts/perf/run.mjs --only graph,graph-view`,
  `scripts/perf/graph-view.mjs`). The view part is `apps/dev/e2e-perf/graph.measure.ts` (config
  `graph.perf.config.ts`, Vite on `RPT_PERF_GRAPH_PORT`, default 48414; not part of `npm run e2e`):
  installed Chrome, headless, 1440x900, the mock backend with the kit's synthetic history of
  100 000 commits (`?graph=100000`: branches, merges, octopus merges, a second root, tags). One
  sample is the time from the click on the graph tool until at least ten rows are on screen (the
  frame after they were inserted); one warm-up, then the median of five. The list must stay
  virtualised (fewer than 120 rows in the DOM). `graph-view` takes `git_graph_native` from the
  same run or from `perf/results.json`; without it the part fails.
- `git_graph_frame`: same history at 10 000 commits (RequestTailor's method). p95 of the frame
  intervals in three phases of 240 frames: 900 px of scrolling per frame, a jump to a random place
  per frame, PageDown per frame; scrolling loads every page. `RPT_PERF_CPU_THROTTLE=4` slows the
  page 4x for a slower machine (off by default).
- `commit_keystrokes` (`node scripts/perf/run.mjs --only keystrokes`, `scripts/perf/keystrokes.mjs`):
  `apps/dev/e2e/keystrokes.spec.ts` on the mock backend, installed Chrome. App start with the last
  repository's tab open and a name and email configured; the changes are listed without a key.
  Every key the user presses counts, a chord (⌘/Ctrl+Enter) is one; typing the message does not
  count. The path: ⌘/Ctrl+Enter (to the message), the message, ⌘/Ctrl+Enter (commit) = 2. The count
  does not depend on the machine; the same test runs in `npm run e2e` and fails above the budget.

CI runs the default parts on macOS and Windows; each OS checks its own values against the budgets,
so the worse platform decides.

## Repository switch (`repo_switch`)

`node scripts/perf/run.mjs --only switch` adds two measured parts (`scripts/perf/switch.mjs`):

- native: `crates/rpt-app/examples/perf_switch.rs` switches between this repository and a small
  synthetic one (300 files, a remote, a tag, a stash, 12 changes) and reads what a switch needs
  (tab summary, worktrees, refs, remotes, stashes, working copy), each call opening the
  repository as the app does; median of nine, after one warm-up switch to each;
- view: the shell on the mock backend in the installed Chrome (`apps/dev`), nine switches between
  two tabs after two warm-up switches, from the click until the frame in which the sidebar shows
  the new repository (name, worktrees, changes). The mock answers at once, so this is the cost of
  drawing and of the shell's own work.

`repo_switch` is the sum of both medians. The IPC hop between the webview and the core is not in
it; the shell asks for the lists of one switch in parallel, so the sum of the reads is an upper
bound on the native part.

## Conflict radar (`conflict_forecast`)

`node scripts/perf/run.mjs --only forecast` (`scripts/perf/forecast.mjs`) makes a repository with
`git fast-import`: 5000 files of 12 lines; the branch `feature` changes files 0–999, its upstream
`origin/feature` changes files 900–1899 (of the 100 files both change, 50 change the same line).
The release example `crates/rpt-app/examples/perf_forecast.rs` times the radar's shipped path
`rpt_app::radar::compute` (open the repository, read the working copy and the targets, merge each
target in memory: the upstream and the default branch `origin/main`), median of 9 warm runs after
one cold run. It fails unless the upstream's forecast names exactly 50 conflicted and 100 changed
files. First measurement (macOS, loaded machine, 27.11.2026): 134 ms.

## Time machine (`snapshot_write`)

`node scripts/perf/run.mjs --only snapshot` builds a fixture with the Git command line (2 000
tracked files; 90 of them changed, 10 new) and runs the release example
`crates/rpt-app/examples/perf_snapshot.rs`: one warm-up, then 9 snapshots through
`GitTimeMachine::snapshot` (open the repository, capture working files, index, refs and parked
changes, write the record and its ref), the median counts. Before every run the 100 files get
new contents, so each snapshot writes 100 new blobs; the example fails if a snapshot keeps
another number of files. First measurement (macOS, loaded machine, 27.11.2026): 40 ms.

## Large diff (`large_diff_frame`)

`node scripts/perf/run.mjs --only large-diff` (`scripts/perf/large-diff.mjs`, Playwright in
`apps/dev/e2e-perf/large-diff.measure.ts`, config `large-diff.perf.config.ts`, port
`RPT_PERF_DIFF_PORT`, default 48415). The mock backend serves `README.md` as a text of 10 MB with an
edit every 8 lines (`?bigdiff=10`, about 176 000 diff rows); the test opens it in the changes view
and scrolls the kit's virtualised text diff in three phases of 240 frames (900 px per frame, a jump
to a random place per frame, one page per frame). `large_diff_frame` is the p95 frame interval over
all 720 frames; the test also checks that fewer than 200 rows are in the DOM. It measures the view,
not Git (reading a 10 MB blob is the `blob` command, up to the kit's 16 MiB text limit).
`RPT_PERF_CPU_THROTTLE=4` slows the page's CPU for a slower machine.

## Sync popover (`sync_popover`)

`node scripts/perf/run.mjs --only sync-popover` (`scripts/perf/sync-popover.mjs`, Playwright in
`apps/dev/e2e-perf/sync-popover.measure.ts`, config `sync-popover.perf.config.ts`, port
`RPT_PERF_SYNC_PORT`, default 48416). The mock backend serves a branch that is 1 000 commits ahead
of and 1 000 behind its upstream (`?syncbig=1000`; the core caps each list at 200 and keeps the
totals). The test clicks "Resolve ↓1000 ↑1000…" in the page and stops the clock at the second
animation frame after both lists (400 rows), the picture and the three ways are in the DOM, so
style, layout and paint are in the number; median of 9 after one warm-up. It measures the view, not
Git (the read is `crates/rpt-app/tests/sync_overview.rs`).

## Rebase (`rebase_100`)

`node scripts/perf/run.mjs --only rebase` (`scripts/perf/rebase.mjs`) builds a fixture with the
Git command line: 500 files in 10 folders, `main` one commit ahead of the fork point, `feat` (checked
out) with 100 commits, each changing one file of its own, so no step conflicts and every commit is
replayed. The release example `crates/rpt-app/examples/perf_rebase.rs` times the shipped path
`rpt_app::rebase::run` (plan, snapshot before, the kit's replay in the repository, backup ref,
journal, operation log, worktree update), median of 5 after one warm-up; each run is undone
afterwards (not timed). It fails unless every run replays 100 commits onto `main` and a backup ref
holds the old tip. First measurement (macOS, heavily loaded machine, load average about 180,
27.11.2026): 1757 ms; the same machine at a lower load gave 1344 ms. Roughly a quarter of it is the
plan (the replay in memory that checks for blocks and gives the hooks their data), the rest the run.
