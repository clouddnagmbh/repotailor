# RepoTailor sample repositories

`make-sample.sh` builds, from scratch and deterministically, the two public
sample repositories that show RepoTailor's features:

- `repotailor-sample-lib`: a tiny library, used as submodule `vendor/lib`
- `repotailor-sample`: a small bookshop (Node.js, SAP CAP, UI5, abapGit, Rust tool)
  with about 75 commits, five fictional authors, git-flow branches, stacked
  branches, a conflicting branch, an autosquash branch, stale and merged
  branches, a 6 MiB blob, structured files and `.repotailor.yml` team rules

```sh
samples/make-sample.sh /path/to/empty-dir   # needs git, perl, python3
```

Every commit uses fictional `@example.org` identities and fixed dates; the
script ignores the global and system git configuration, so no local identity
can leak. Running it twice gives identical commit ids. The results are pushed
to `github.com/clouddnagmbh/repotailor-sample` and `-lib` by hand (all branches
and tags).

States that cannot be pushed (stash, linked worktree, ahead and gone branches,
staged hunks, untracked files, a stopped merge) are created by
`scripts/local-states.sh` inside a clone of the sample.

Git LFS is not used: the sample builds without `git-lfs` installed.
