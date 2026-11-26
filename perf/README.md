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
| `git_graph_large` | ≤ 1500 ms | graph of 100 000 commits, first rows | wave 0 (from RequestTailor) |
| `git_graph_frame` | ≤ 20 ms | p95 frame interval while scrolling the graph | wave 0 |
| `commit_keystrokes` | ≤ 3 | keystrokes from app start to a commit | wave 1 |
| `repo_switch` | ≤ 150 ms | tab switch until the changes view is interactive | wave 1 |
| `snapshot_write` | ≤ 200 ms | time machine snapshot, 100 changed files | wave 2 |
| `conflict_forecast` | ≤ 500 ms | in-memory merge forecast, 1000 changed files | wave 2 |
| `rebase_100` | ≤ 2000 ms | rebase of 100 commits without conflicts | wave 3 |
| `large_diff_frame` | ≤ 20 ms | p95 frame interval, diff of a 10 MB file | wave 3 |

CI measures on macOS and Windows and takes the worse value. `cold_start` and `idle_memory` are
release gates: CI reports them, and before every release
`node scripts/check-perf-budgets.mjs --require-all --release` runs on a quiet machine.
