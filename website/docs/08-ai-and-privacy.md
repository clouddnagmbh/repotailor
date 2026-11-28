# AI and privacy

AI is optional and off until you set up a provider. RepoTailor has no AI service of its own and no account; your key goes to your provider and nowhere else.

## Providers

Anthropic, OpenAI, Azure OpenAI, Gemini, Mistral, and any OpenAI-compatible endpoint (Ollama, LM Studio, vLLM, also on your own machine). None is preselected. Add one in *Settings, AI*. The API key is stored in the system keychain, never in a file or a log.

## What it does

Two things, and nothing more:

- **Suggest message**: drafts a commit message from your change.
- **Explain**: explains a commit, a diff or your working copy in plain words.

The result is only text. The message lands in the commit form for you to edit, and the explanation is shown. AI never changes the repository.

## You see what is sent

Before anything leaves your machine, a preview shows exactly what would be sent, after masking: secrets found by the scanner and stored secrets are replaced by `***`, and large diffs are shortened. You can cancel a running request at any time.

## Switching it off

Per device and repository in the settings, or for everybody on a repository with `ai.enabled: false` in `.repotailor.yml` (see [Team rules](team-rules.md)).

## What RepoTailor never does

- No account, no login, no telemetry, no crash reports.
- No update check and no contact with any server of ours.
- Network traffic only to your Git host and, if configured, your AI provider. This is tested by recording the network from a clean start.
- No data of its own next to your repository: what RepoTailor saves lives in the repository, in `refs/repotailor/` and `.git/repotailor/`.

See also the [privacy page](../privacy.html).
