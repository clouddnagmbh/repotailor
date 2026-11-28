# Team rules

Put a file named `.repotailor.yml` in the root of a repository to share rules with your team. It is a floor, not a cage: it adds to what each person has set up, and it can never switch protections off.

```yaml
version: 1
protected:
  branches: [main, "release/*"]
  direct_commits: warn          # off | warn | block
commits:
  convention: conventional      # none | conventional
  level: block                  # off | warn | block
  types: [feat, fix, docs, refactor, test, chore]
  subject_max: 72
  issue: "[A-Z]+-[0-9]+"
  signoff: true
  signed: false
branches:
  pattern: "(feature|fix|release)/[a-z0-9._-]+"
  level: warn
templates:
  commit: .github/commit_template.txt
  pull_request: .github/pull_request_template.md
hooks:
  pre-commit: ["npm run lint"]
ai:
  enabled: true
```

- **Levels** are `off`, `warn` (shown, you may go on) and `block` (the action does not start).
- Protected branches of the file are added to those in the repository's own configuration. They cannot be unlocked by the file.
- A newer `version` than the app knows is ignored with a notice. Unknown keys give a warning with the line number.
- **Hooks from the file never run on their own.** You have to approve exactly that section once in *Settings, Team rules*; RepoTailor stores a hash of it, and a changed section needs a new approval. Opening or cloning a repository never runs anything.
- Set `ai.enabled: false` and the AI features are off for the repository.

*Settings, Team rules* shows the rules in force and every violation, and can create a starter file (`repotailor rules` does the same on the command line). It does not overwrite an existing file; edit it in your editor.
