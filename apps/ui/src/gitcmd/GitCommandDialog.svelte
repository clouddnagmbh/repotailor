<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 4, strand A: "Paste Git command". The text is split like `sh` and explained as you type
     (nothing runs, there is no shell): every command with what it does, what each option means
     and where RepoTailor's result differs from Git's. The next command that changes something
     shows its plan (for rewriting ones the dry run) with the Git command line; "Run" makes it one
     operation, and ⌘/Ctrl+Z takes it back. Several commands run one at a time, in order. A
     command RepoTailor does not run says why and offers "Copy" for a terminal. -->
<script lang="ts">
  import type { GitDialogProps, GitViews } from "@tailor-kit/git-ui";
  import { Badge, Button, TextArea } from "@tailor-kit/ui";
  import { onDestroy } from "svelte";

  import { BackendError } from "../commands/backend";
  import type { CommandParse, CommandPlan, ParsedCommand } from "../commands/types";
  import { refLine } from "../dryrun/text";
  import type { AppState } from "../state/app.svelte";
  import { undoController } from "../undo/undo-state.svelte";
  import { indexOnly, kindLabel, line, viewOf, writes } from "./model";

  const dialog: GitDialogProps = $props();
  const cfg = $derived(dialog.props as { app: AppState; views?: GitViews; text?: string });
  const backend = $derived(cfg.app.backend);

  let text = $state("");
  let parsed = $state<CommandParse | null>(null);
  let error = $state<string | null>(null);
  /** Index of the command whose plan is shown and that "Run" runs next. */
  let next = $state(0);
  let plan = $state<CommandPlan | null>(null);
  let planError = $state<string | null>(null);
  let planning = $state(false);
  let busy = $state(false);
  /** Messages of the commands that ran, by index. */
  let done = $state<Record<number, string>>({});
  let ranAny = $state(false);
  let copied = $state<string | null>(null);
  let parseToken = 0;
  let planToken = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** Dry runs kept in the backend; forgotten when they are no longer shown. */
  const kept: string[] = [];

  $effect.pre(() => {
    text = cfg.text ?? "";
  });

  const message = (e: unknown) => BackendError.from(e).message;

  function forget(): void {
    for (const id of kept.splice(0)) void backend.dryRun.discard(id).catch(() => undefined);
  }

  onDestroy(() => {
    clearTimeout(timer);
    forget();
  });

  async function parse(input: string): Promise<void> {
    const token = ++parseToken;
    if (!input.trim()) {
      parsed = null;
      error = null;
      plan = null;
      return;
    }
    try {
      const p = await backend.gitCommand.parse(input);
      if (token !== parseToken) return;
      parsed = p;
      error = null;
      done = {};
      next = firstRunnable(p, 0);
      await planNext();
    } catch (e) {
      if (token !== parseToken) return;
      parsed = null;
      error = message(e);
    }
  }

  $effect(() => {
    const input = text;
    clearTimeout(timer);
    timer = setTimeout(() => void parse(input), 150);
  });

  function firstRunnable(p: CommandParse, from: number): number {
    const i = p.commands.findIndex((c, n) => n >= from && writes(c.step));
    return i < 0 ? p.commands.length : i;
  }

  async function planNext(): Promise<void> {
    const token = ++planToken;
    forget();
    plan = null;
    planError = null;
    const c = parsed?.commands[next];
    if (!c?.step || !writes(c.step) || indexOnly(c.step)) return;
    planning = true;
    try {
      const p = await backend.gitCommand.plan(c.step);
      if (token !== planToken) {
        if (p.dry_run?.id) void backend.dryRun.discard(p.dry_run.id).catch(() => undefined);
        return;
      }
      if (p.dry_run?.id) kept.push(p.dry_run.id);
      plan = p;
    } catch (e) {
      if (token === planToken) planError = message(e);
    } finally {
      if (token === planToken) planning = false;
    }
  }

  const current = $derived(parsed?.commands[next]);
  const blocked = $derived(plan?.dry_run?.blocked ?? plan?.plan?.blocked);

  async function run(): Promise<void> {
    const c = current;
    if (!c?.step || !parsed) return;
    busy = true;
    planError = null;
    try {
      const out = await backend.gitCommand.run(c.step);
      done = { ...done, [next]: out.message };
      ranAny = true;
      forget();
      // The "Undo" hint first, then the views read again (one look at the undo state at a time).
      await undoController(cfg.app).refresh(true);
      await cfg.app.reload();
      next = firstRunnable(parsed, next + 1);
      await planNext();
    } catch (e) {
      planError = message(e);
    } finally {
      busy = false;
    }
  }

  function open(c: ParsedCommand): void {
    if (c.step?.step !== "view" || !cfg.views) return;
    const view = viewOf(c.step.view);
    dialog.close(ranAny);
    cfg.views.open(view);
  }

  async function copy(c: ParsedCommand): Promise<void> {
    const t = line(c.argv);
    try {
      await navigator.clipboard.writeText(t);
      copied = t;
    } catch {
      copied = "";
    }
  }

  async function copyLines(lines: string[]): Promise<void> {
    const t = lines.join("\n");
    try {
      await navigator.clipboard.writeText(t);
      copied = t;
    } catch {
      copied = "";
    }
  }
</script>

<div class="gitcmd" data-testid="gitcmd-dialog">
  <TextArea
    label="Git command"
    hint="Paste one or more lines that start with git. Nothing runs until you choose Run; there is no shell."
    mono
    rows={3}
    spellcheck={false}
    autocomplete="off"
    data-testid="gitcmd-input"
    bind:value={text}
  />
  {#if error}<p class="error" role="alert" data-testid="gitcmd-error">{error}</p>{/if}

  {#if parsed}
    {#if parsed.commands.length === 0}
      <p class="hint" data-testid="gitcmd-empty">No command in the text (only comments or blank lines).</p>
    {/if}
    <ol class="commands">
      {#each parsed.commands as c, i (i)}
        <li class="command" class:current={i === next && !done[i]} data-testid="gitcmd-command">
          <div class="head">
            <code class="line">{line(c.argv)}</code>
            <Badge tone={c.kind === "unsupported" || c.kind === "not-git" ? "warn" : c.exact ? "neutral" : "info"} value={kindLabel(c)} />
          </div>
          <p class="summary" data-testid="gitcmd-summary">{c.summary}</p>
          {#if c.flags?.length}
            <dl class="flags" data-testid="gitcmd-flags">
              {#each c.flags as f (f.flag)}
                <dt><code>{f.flag}</code></dt>
                <dd>{f.meaning}</dd>
              {/each}
            </dl>
          {/if}
          {#if !c.exact && c.difference}
            <p class="difference" data-testid="gitcmd-difference"><strong>Differs from Git:</strong> {c.difference}</p>
          {/if}
          {#if c.reason}
            <p class="reason" data-testid="gitcmd-reason">{c.reason}</p>
            <div class="buttons start">
              <Button size="sm" data-testid="gitcmd-copy" onclick={() => copy(c)}>Copy</Button>
              {#if copied === line(c.argv)}<span class="hint">Copied</span>{:else if copied === ""}<span class="hint">Select the text to copy</span>{/if}
            </div>
          {:else if c.step?.step === "view"}
            <div class="buttons start">
              <Button size="sm" data-testid="gitcmd-open" disabled={!cfg.views} onclick={() => open(c)}>Open</Button>
            </div>
          {:else if c.step?.step === "clone"}
            <p class="hint">Use “Clone repository…” (⌘/Ctrl+P) with this address: {c.step.request.url}</p>
          {/if}

          {#if done[i]}
            <p class="done" data-testid="gitcmd-done">{done[i]}</p>
          {:else if i === next && writes(c.step)}
            <div class="plan" data-testid="gitcmd-plan">
              {#if planning}
                <p class="hint">Planning…</p>
              {:else if plan?.dry_run}
                {@const d = plan.dry_run}
                <p class="label">Dry run (nothing has changed yet)</p>
                <p>{d.summary}</p>
                {#if d.refs.length}
                  <ul class="refs" data-testid="gitcmd-dry-refs">
                    {#each d.refs as r (r.name)}<li><code>{refLine(r)}</code></li>{/each}
                  </ul>
                {/if}
                {#if d.left_behind?.length}<p class="warning">{d.left_behind.length} commit(s) end up on no branch; the backup keeps them.</p>{/if}
                {#if d.files.length}<p class="hint">{d.files.length} file(s) change.</p>{/if}
                {#each d.conflicts ?? [] as f (f)}<p class="warning">Conflict in {f}</p>{/each}
                {#each d.warnings ?? [] as w (w)}<p class="warning">{w}</p>{/each}
              {:else if plan?.plan}
                {#each plan.plan.steps as s (s)}<p>{s}</p>{/each}
                {#each plan.plan.warnings ?? [] as w (w)}<p class="warning">{w}</p>{/each}
              {:else if indexOnly(c.step)}
                <p class="hint">Changes only what is staged; Undo puts it back.</p>
              {/if}
              {#if plan?.plan?.command?.length}
                <div class="command-line">
                  <p class="label">Git command</p>
                  <pre data-testid="gitcmd-plan-command"><code>{plan.plan.command.join("\n")}</code></pre>
                  <Button size="sm" onclick={() => copyLines(plan?.plan?.command ?? [])}>Copy</Button>
                </div>
              {/if}
              {#if blocked}<p class="blocked" role="alert" data-testid="gitcmd-blocked">{blocked.message}</p>{/if}
              {#if planError}<p class="error" role="alert" data-testid="gitcmd-plan-error">{planError}</p>{/if}
            </div>
          {:else if writes(c.step) && i > next}
            <p class="hint">Planned once the command before it has run.</p>
          {/if}
        </li>
      {/each}
    </ol>
  {/if}

  {#if ranAny}<p class="hint" data-testid="gitcmd-undo-hint">Undo (⌘/Ctrl+Z) takes back the last command that ran.</p>{/if}
  <div class="buttons">
    <Button data-testid="gitcmd-close" onclick={() => dialog.close(ranAny)}>{ranAny ? "Close" : "Cancel"}</Button>
    <Button
      variant={plan?.dry_run || plan?.plan?.destructive ? "danger" : "primary"}
      data-testid="gitcmd-run"
      disabled={!current || !writes(current.step) || planning || busy || !!blocked || (!plan && !indexOnly(current.step))}
      loading={busy}
      onclick={run}
    >
      Run
    </Button>
  </div>
</div>

<style>
  .gitcmd {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
  }
  p {
    margin: 0;
  }
  .commands {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
    max-height: 50vh;
    overflow: auto;
  }
  .command {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
    padding: var(--rt-space-3);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-md, 6px);
  }
  .command.current {
    border-color: var(--rt-accent, currentColor);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--rt-space-2);
  }
  .line {
    font-family: var(--rt-font-mono, monospace);
    word-break: break-all;
  }
  .flags {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--rt-space-1) var(--rt-space-3);
    margin: 0;
  }
  dd {
    margin: 0;
  }
  .plan {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-1);
  }
  .label {
    font-weight: 600;
  }
  .refs {
    margin: 0;
    padding-left: var(--rt-space-4);
  }
  pre {
    margin: 0;
    padding: var(--rt-space-2);
    background: var(--rt-bg-subtle, transparent);
    border-radius: var(--rt-radius-sm, 4px);
    white-space: pre-wrap;
    word-break: break-all;
  }
  .command-line {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--rt-space-1);
  }
  .hint {
    color: var(--rt-fg-muted);
    font-size: var(--rt-text-small);
  }
  .difference,
  .warning {
    color: var(--rt-warn, #b7791f);
  }
  .reason,
  .blocked,
  .error {
    color: var(--rt-danger, #c0392b);
  }
  .done {
    color: var(--rt-success, #2f855a);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: var(--rt-space-3);
  }
  .buttons.start {
    justify-content: flex-start;
  }
</style>
