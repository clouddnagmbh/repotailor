<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The view "Practice" (wave 4, strand C): six short lessons in a repository of their own that
     lives in the app's folder next to a remote folder, so nothing can go wrong and nothing leaves
     the computer. The current lesson shows its tasks; a task is ticked as soon as the repository
     is as the task wants it, however you got there (here or on the command line). Every task
     says how to do it on the command line. "Start over" is one operation: ⌘/Ctrl+Z takes it
     back. -->
<script lang="ts">
  import type { ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Badge, Banner, Button, EmptyState, Icon, Spinner } from "@tailor-kit/ui";

  import { currentTask, type PracticeStore } from "./practice-state.svelte";
  import { runs } from "./text";

  let { props }: ExtensionGitViewProps = $props();
  const store = $derived(props.store as PracticeStore | undefined);
  const session = $derived(store?.session(store.app.activeTab?.id) ?? null);
  const open = $derived(currentTask(session));
  const doneCount = $derived(session?.tasks.filter((t) => t.done).length ?? 0);

  $effect(() => {
    void store?.refresh();
    return store?.watch();
  });

  // A new tab closes the open view; the lesson belongs in front of the new repository.
  async function start(id: string) {
    if (await store?.start(id)) (props.show as (() => void) | undefined)?.();
  }

  const level = { beginner: "Beginner", intermediate: "Some experience", advanced: "Advanced" } as const;
  const tone = { beginner: "ok", intermediate: "info", advanced: "warn" } as const;
</script>

{#snippet text(t: string)}
  {#each runs(t) as r, i (i)}{#if r.code}<code>{r.text}</code>{:else}{r.text}{/if}{/each}
{/snippet}

{#if !store}
  <EmptyState icon="play" title="Practice" text="Open this view from the Git panel." />
{:else if !store.loaded}
  <div class="loading"><Spinner /> <span>Reading the lessons…</span></div>
{:else}
  <div class="page">
    {#if store.error}<Banner tone="warn" title="That did not work" data-testid="practice-error">{store.error}</Banner>{/if}
    {#if store.notice}<Banner tone="ok" data-testid="practice-notice">{store.notice}</Banner>{/if}

    {#if session}
      <section class="current" data-testid="practice-session" data-lesson={session.lesson}>
        <header>
          <h2>{session.title}</h2>
          <span class="muted" data-testid="practice-count">{doneCount} of {session.tasks.length} done</span>
          <span class="spacer"></span>
          <Button size="sm" icon="undo" disabled={store.busy} onclick={() => store.reset()} data-testid="practice-reset">Start over</Button>
          <Button size="sm" icon="delete" disabled={store.busy} onclick={() => store.remove()} data-testid="practice-remove">Remove</Button>
        </header>
        <p class="muted">
          This is a practice repository. It lives in RepoTailor's own folder with a remote next to it, so nothing leaves your computer.
          You can use the app or the command line: the tasks only look at the result.
        </p>
        {#if session.finished}
          <Banner tone="ok" title="Lesson finished" data-testid="practice-finished">Well done. Pick another lesson below, or remove this repository.</Banner>
        {/if}
        <ol class="tasks">
          {#each session.tasks as t (t.id)}
            <li data-testid="practice-task" data-task={t.id} data-done={t.done} class:done={t.done} class:open={open?.id === t.id}>
              <div class="title">
                <span class="tick" aria-hidden="true">{#if t.done}<Icon name="success" />{/if}</span>
                <strong>{t.title}</strong>
                <span class="sr">{t.done ? "Done" : "Not done yet"}</span>
              </div>
              <p>{@render text(t.instructions)}</p>
              {#if !t.done}
                {#if t.hint}
                  <details>
                    <summary>Hint</summary>
                    <p data-testid="practice-hint">{@render text(t.hint)}</p>
                  </details>
                {/if}
                {#if t.command?.length}
                  <details>
                    <summary>How to do it on the command line</summary>
                    <pre data-testid="practice-command">{t.command.join("\n")}</pre>
                  </details>
                {/if}
              {/if}
            </li>
          {/each}
        </ol>
      </section>
    {/if}

    <h2>Lessons</h2>
    <div class="lessons">
      {#each store.lessons as l (l.id)}
        <article class="lesson" data-testid="lesson" data-lesson={l.id}>
          <h3>{l.title}</h3>
          <p>{l.summary}</p>
          <div class="meta">
            <Badge value={level[l.level]} tone={tone[l.level]} />
            <span class="muted">About {l.minutes} minutes, {l.tasks} {l.tasks === 1 ? "task" : "tasks"}</span>
            <span class="spacer"></span>
            <Button size="sm" variant="primary" icon="play" disabled={store.busy} onclick={() => start(l.id)} data-testid="lesson-start">
              {session?.lesson === l.id ? "Start again" : "Start"}
            </Button>
          </div>
        </article>
      {/each}
    </div>
  </div>
{/if}

<style>
  .page { padding: 16px; display: flex; flex-direction: column; gap: 12px; overflow: auto; }
  .loading { display: flex; gap: 8px; align-items: center; padding: 16px; }
  h2 { margin: 8px 0 0; font-size: 1.1rem; }
  h3 { margin: 0 0 4px; font-size: 0.95rem; }
  p { margin: 4px 0; }
  .muted { color: var(--rt-text-muted, #777); }
  .spacer { flex: 1; }
  .current { border: 1px solid var(--rt-border, #ccc); border-radius: 8px; padding: 8px 12px; }
  .current header { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .tasks { list-style: none; margin: 8px 0 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  .tasks li { border-left: 3px solid var(--rt-border, #ccc); padding: 4px 0 4px 12px; }
  .tasks li.open { border-left-color: var(--rt-accent, #2563eb); }
  .tasks li.done { opacity: 0.7; border-left-color: var(--rt-ok, #16a34a); }
  .title { display: flex; gap: 8px; align-items: center; }
  .tick { width: 18px; height: 18px; display: inline-flex; color: var(--rt-ok, #16a34a); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  details { margin: 4px 0; }
  summary { cursor: pointer; color: var(--rt-text-muted, #777); }
  pre { margin: 4px 0; padding: 8px; border-radius: 6px; background: var(--rt-surface-sunken, #f3f3f3); font-family: var(--rt-font-mono, monospace); overflow: auto; }
  code { font-family: var(--rt-font-mono, monospace); }
  .lessons { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 12px; }
  .lesson { border: 1px solid var(--rt-border, #ccc); border-radius: 8px; padding: 8px 12px; display: flex; flex-direction: column; }
  .meta { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; margin-top: auto; padding-top: 8px; }
</style>
