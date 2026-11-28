<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Statistics (wave 8, strand E; V10): the commit calendar, the weekdays and hours, the weeks and
     the authors of the repository or of one path. Everything is read from the history on this
     machine and nothing is ranked: lists are sorted by name, the numbers stand as they are. -->
<script lang="ts">
  import { BarList, CalendarGrid, ColumnChart, Sparkline, TrendChart, type ExtensionGitViewProps } from "@tailor-kit/git-ui";
  import { Banner, Button, EmptyState, Spinner, TextField } from "@tailor-kit/ui";
  import { onDestroy } from "svelte";

  import { HOURS, WEEKDAYS, authorBars, weeklyTrend } from "./model";
  import type { StatsStore } from "./state.svelte";

  let { props }: ExtensionGitViewProps = $props();
  const store = $derived(props.store as StatsStore | undefined);

  let filter = $state("");
  let day = $state<string | null>(null);

  $effect(() => {
    void store?.app.reloadCount;
    void store?.load();
  });
  onDestroy(() => store?.close());

  const activity = $derived(store?.activity ?? null);
  const trend = $derived(weeklyTrend(activity?.days ?? []));
  /** The last twelve weeks, for the small line beside the summary (the form a tab can show). */
  const recent = $derived(trend.slice(-12).map((p) => p.value));
  const bars = $derived(authorBars(store?.authors?.authors ?? []));
  const dayCount = $derived(day ? (activity?.days.find((d) => d.day === day)?.commits ?? 0) : 0);
  const word = (n: number) => (n === 1 ? "1 commit" : `${n} commits`);
</script>

{#if !store}
  <EmptyState icon="graph" title="Statistics" text="Open this view from the Git panel." />
{:else}
  <div class="page" data-testid="stats-view">
    <header>
      <h2>Statistics</h2>
      <form
        class="filter"
        onsubmit={(e) => {
          e.preventDefault();
          day = null;
          void store.load(filter);
        }}
      >
        <TextField label="Only this file or folder" placeholder="whole repository" bind:value={filter} data-testid="stats-path" />
        <Button type="submit" size="sm" variant="secondary" data-testid="stats-apply">Show</Button>
      </form>
    </header>

    {#if store.error}<Banner tone="warn" title="That did not work" data-testid="stats-error">{store.error}</Banner>{/if}
    {#if store.loading && !activity}
      <div class="loading"><Spinner /> <span>Reading the history…</span></div>
    {:else if activity}
      <p class="muted summary" data-testid="stats-summary">
        <span>{word(activity.total)}{store.path ? ` touching ${store.path.slice(1)}` : ""}, read from the history on this machine. Lists are by name, not ranked.</span>
        {#if recent.length > 0}<Sparkline values={recent} label="Commits per week, last {recent.length} weeks" unit="commits" />{/if}
      </p>
      {#if activity.total === 0}
        <EmptyState icon="history" title="No commits" text="Nothing in the history touches this path." />
      {:else}
        <section aria-label="Commit calendar">
          <CalendarGrid days={activity.days.map((d) => ({ day: d.day, count: d.commits }))} selected={day} onselect={(d) => (day = d)} />
          <p class="muted" data-testid="stats-day" aria-live="polite">{day ? `${day}: ${word(dayCount)}` : "Click a day to see its commits."}</p>
        </section>
        <div class="two">
          <section><ColumnChart title="Commits per weekday (UTC)" values={activity.weekdays} labels={[...WEEKDAYS]} /></section>
          <section><ColumnChart title="Commits per hour of the day (UTC)" values={activity.hours} labels={HOURS} showEvery={3} /></section>
        </div>
        <section aria-label="Activity over time"><TrendChart title="Commits per week" points={trend} /></section>
        <section aria-label="Authors">
          <h3>Authors</h3>
          <BarList items={bars} />
        </section>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .page { padding: var(--rt-space-5); display: flex; flex-direction: column; gap: var(--rt-space-4); overflow: auto; max-width: 64rem; }
  header { display: flex; justify-content: space-between; align-items: flex-end; flex-wrap: wrap; gap: var(--rt-space-3); }
  h2 { font-size: 15px; margin: 0; }
  h3 { font-size: var(--rt-text-small); color: var(--rt-fg-muted); margin: 0 0 var(--rt-space-2); }
  .filter { display: flex; gap: var(--rt-space-2); align-items: flex-end; }
  .muted { color: var(--rt-fg-muted); margin: 0; }
  .summary { display: flex; align-items: center; gap: var(--rt-space-3); flex-wrap: wrap; }
  .loading { display: flex; gap: var(--rt-space-2); align-items: center; }
  .two { display: grid; grid-template-columns: repeat(auto-fit, minmax(280px, 1fr)); gap: var(--rt-space-5); }
  section { padding: var(--rt-space-4); border: 1px solid var(--rt-border); border-radius: var(--rt-radius-lg); background: var(--rt-surface-2); }
</style>
