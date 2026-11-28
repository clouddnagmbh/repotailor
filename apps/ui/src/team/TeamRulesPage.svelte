<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Settings "Team rules" (wave 4, strand D): the rules of `.repotailor.yml` in force, its problems
     with their lines, trusting the hooks it names (exactly that section, by its hash), and creating
     the file. The file itself is edited in an editor; nothing here rewrites it. -->
<script lang="ts">
  import { Badge, Banner, Button } from "@tailor-kit/ui";

  import { BackendError, type Backend } from "../commands/backend";
  import type { RuleLevel, TeamRules, TeamRulesState } from "../commands/types";
  import { describe } from "./describe";

  let { backend }: { backend: Backend } = $props();

  let file = $state<TeamRulesState | null>(null);
  let error = $state<string | null>(null);
  let done = $state<string | null>(null);

  // The form of "Create .repotailor.yml…".
  let creating = $state(false);
  let protectedText = $state("main, release/*");
  let direct = $state<RuleLevel>("warn");
  let conventional = $state(true);
  let level = $state<RuleLevel>("warn");
  let signoff = $state(false);
  let subjectMax = $state("72");

  async function load() {
    try {
      file = await backend.team.rules();
      error = null;
    } catch (e) {
      error = BackendError.from(e).message;
    }
  }

  $effect(() => {
    void load();
  });

  async function trust(hash: string) {
    error = null;
    try {
      file = await backend.team.trustHooks(hash);
    } catch (e) {
      error = BackendError.from(e).message;
      await load();
    }
  }

  async function create() {
    error = null;
    const max = Number.parseInt(subjectMax, 10);
    const rules: TeamRules = {
      version: 1,
      protected: {
        branches: protectedText
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        direct_commits: direct,
      },
      commits: {
        convention: conventional ? "conventional" : "none",
        level,
        ...(Number.isFinite(max) && max > 0 ? { subject_max: max } : {}),
        signoff,
        signed: false,
      },
      branches: { level: "warn" },
      templates: {},
      ai: { enabled: true },
    };
    try {
      const r = await backend.team.init(rules);
      done = r.message;
      creating = false;
      await load();
    } catch (e) {
      error = BackendError.from(e).message;
    }
  }

  const errors = $derived((file?.problems ?? []).filter((p) => p.severity === "error"));
  const warnings = $derived((file?.problems ?? []).filter((p) => p.severity === "warning"));
</script>

<section data-testid="settings-team" aria-labelledby="team-title">
  <h2 id="team-title">Team rules</h2>
  {#if error}<Banner tone="danger" title="Something went wrong" data-testid="team-error">{error}</Banner>{/if}
  {#if done}<p role="status" data-testid="team-done">{done}</p>{/if}

  {#if !file}
    <p>Loading…</p>
  {:else if !file.found}
    <p>
      This repository has no <code>.repotailor.yml</code>. With one, everyone who clones the repository gets the same rules:
      protected branches, a commit convention, templates and hooks. The file is a floor: personal settings add to it and
      never lift it. Nothing is sent anywhere.
    </p>
    {#if creating}
      <form
        data-testid="team-create-form"
        onsubmit={(e) => {
          e.preventDefault();
          void create();
        }}
      >
        <label>Protected branches (comma separated)<input data-testid="team-f-protected" bind:value={protectedText} /></label>
        <label>
          Commits directly on them
          <select data-testid="team-f-direct" bind:value={direct}>
            <option value="off">allowed</option>
            <option value="warn">warn</option>
            <option value="block">blocked</option>
          </select>
        </label>
        <label class="check"><input data-testid="team-f-conventional" type="checkbox" bind:checked={conventional} /> Conventional Commits</label>
        <label>
          Commit rules
          <select data-testid="team-f-level" bind:value={level}>
            <option value="off">off</option>
            <option value="warn">warn</option>
            <option value="block">block</option>
          </select>
        </label>
        <label>Longest subject line<input data-testid="team-f-subject" inputmode="numeric" bind:value={subjectMax} /></label>
        <label class="check"><input data-testid="team-f-signoff" type="checkbox" bind:checked={signoff} /> Require a Signed-off-by line</label>
        <div class="row">
          <Button type="submit" data-testid="team-create">Create file</Button>
          <Button variant="ghost" onclick={() => (creating = false)}>Cancel</Button>
        </div>
      </form>
    {:else}
      <div class="row"><Button data-testid="team-init" onclick={() => (creating = true)}>Create .repotailor.yml…</Button></div>
    {/if}
  {:else}
    {#if errors.length > 0}
      <Banner tone="danger" title=".repotailor.yml does not apply" data-testid="team-broken">
        None of its rules are in force until this is fixed in your editor.
      </Banner>
    {/if}
    {#if file.problems && file.problems.length > 0}
      <ul class="problems" data-testid="team-problems">
        {#each file.problems as p, i (i)}
          <li data-severity={p.severity}>
            <Badge value={p.severity === "error" ? "error" : "warning"} tone={p.severity === "error" ? "danger" : "warn"} />
            {#if p.line}<span class="line">line {p.line}</span>{/if}
            {p.message}
          </li>
        {/each}
      </ul>
    {/if}
    {#if file.rules}
      <ul class="rules" data-testid="team-rules">
        {#each describe(file.rules) as r (r.key)}
          <li data-rule={r.key}><strong>{r.title}</strong> <span>{r.text}</span></li>
        {/each}
      </ul>
      <h3>Hooks from the file</h3>
      {#if !file.rules.hooks || file.rules.hooks.length === 0}
        <p>The file names no hooks.</p>
      {:else}
        <p>
          These commands run on your computer, like Git hooks, when you commit or push. They run only after you trust this
          exact list; if the file changes, you are asked again. Opening or cloning a repository never runs anything.
        </p>
        <ul class="hooks" data-testid="team-hooks">
          {#each file.rules.hooks as h (h.hook)}
            <li data-hook={h.hook}>
              <strong>{h.hook}</strong>
              <code>{h.run.join("  ·  ")}</code>
            </li>
          {/each}
        </ul>
        {#if file.hooks_trusted}
          <p>
            <Badge value="trusted" tone="ok" data-testid="team-trusted" />
            <Button variant="ghost" data-testid="team-untrust" onclick={() => trust("")}>Stop trusting</Button>
          </p>
        {:else if file.hooks_hash}
          <p>
            <Badge value="waiting for your trust" tone="warn" data-testid="team-untrusted" />
            <Button data-testid="team-trust" onclick={() => trust(file?.hooks_hash ?? "")}>Trust these hooks</Button>
          </p>
        {/if}
      {/if}
    {/if}
    {#if warnings.length === 0 && errors.length === 0 && file.rules}<p class="hint">No problems found in the file.</p>{/if}
  {/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
    max-width: 640px;
  }
  h2,
  h3 {
    margin: 0;
    font-size: 15px;
  }
  h3 {
    font-size: 13px;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
  }
  .line {
    color: var(--rt-fg-muted);
    margin-inline: var(--rt-space-2);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-1);
  }
  label.check {
    flex-direction: row;
    align-items: center;
    gap: var(--rt-space-3);
  }
  .row {
    display: flex;
    gap: var(--rt-space-3);
  }
  .hint {
    margin: 0;
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
  }
  code {
    word-break: break-word;
  }
</style>
